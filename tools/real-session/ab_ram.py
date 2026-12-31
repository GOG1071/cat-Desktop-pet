#!/usr/bin/env python3
"""RAM sampler for ab.sh: every 5 s for TOTAL seconds, the PSS (kB) of the app's process tree summed per executable name.
Prints one JSON line per sample: {"t": s, "groups": {exe: pss_kb}}.   ab_ram.py ROOT_PID TOTAL_SECONDS"""
import collections, json, os, sys, time

def table():
    out = {}
    for d in os.listdir('/proc'):
        if d.isdigit():
            try:
                s = open(f'/proc/{d}/stat').read()
                out[int(d)] = int(s[s.rindex(')') + 2:].split()[1])
            except Exception:
                pass
    return out

def tree(t, root):
    kids = collections.defaultdict(list)
    for pid, ppid in t.items():
        kids[ppid].append(pid)
    seen, st = [], [root]
    while st:
        p = st.pop()
        if p in t and p not in seen:
            seen.append(p); st.extend(kids[p])
    return seen

def exe(pid):
    try:
        cmd = open(f'/proc/{pid}/cmdline').read().split('\0')
        return os.path.basename(cmd[0]) if cmd and cmd[0] else open(f'/proc/{pid}/comm').read().strip()
    except Exception:
        return '?'

def pss(pid):
    try:
        for l in open(f'/proc/{pid}/smaps_rollup'):
            if l.startswith('Pss:'):
                return int(l.split()[1])
    except Exception:
        pass
    return 0

root, total = int(sys.argv[1]), float(sys.argv[2])
t0 = time.time()
while time.time() - t0 < total:
    g = collections.defaultdict(int)
    for p in tree(table(), root):
        g[exe(p)] += pss(p)
    print(json.dumps({'t': round(time.time() - t0, 1), 'groups': g}), flush=True)
    time.sleep(5)
