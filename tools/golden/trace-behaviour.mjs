// The JS reference host: runs the REAL www/ scripts (pose, rig, clips, controller, sounds, pet-social, pet-app) in a vm
// with a DOM stub, an AudioContext recorder, a seeded Math.random (mulberry32), and a clock this script drives.
//   bun trace-behaviour.mjs [--out DIR] [--seeds N] [--only scenario]   write the behaviour traces (contract C4.4)
// Other scripts import { createHost, runScenario, SCENARIOS } from here.
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { createCanvas } from '@napi-rs/canvas';

const here = path.dirname(fileURLToPath(import.meta.url));
export const REPO = path.resolve(here, '../..');
const WWW = path.join(REPO, 'www');
const FRAME_MS = 1000 / 60;

export function mulberry32(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// rust/src/config.rs Settings::default(), serde camelCase: what the main app sends on `ready`.
export const RUST_DEFAULT_CONFIG = {
  coat: 'kitsune', scale: 0.85, sound: true, soundVolume: 0.75, yarnEnabled: true, mode: 'follow',
  reactClicks: true, reactScroll: true, reactShake: true, clickRipples: false, showOutline: false, showShadow: false,
  showBones: false, maxFps: 30, renderer: '', lastMonitor: [], extraCats: [], visible: true, cursorOffset: 22,
  monitorIndex: 0, hotkeysEnabled: true, hotkeyModifier: 'ctrl', petKind: 'cat', vrmModel: '',
};

const r4 = (v) => (typeof v === 'number' ? Math.round(v * 1e4) / 1e4 : v);

export function createHost(o = {}) {
  const { seed = 1, width = 1920, height = 1080, dpr = 1, startMs = 1000, draw = true, fps = 60 } = o;
  const rand = mulberry32(seed);
  const rec = { inputs: [], transitions: [], events: [], audio: [], toast: [], yarnMsgs: [], samples: [] };
  let nowMs = startMs;
  let frame = 0;
  const frameMs = 1000 / fps;
  const timers = [];
  let timerSeq = 0;
  let rafQueue = [];
  const listeners = {};
  const t = () => Math.round((nowMs - startMs) * 1e3) / 1e3;

  // ---- DOM stub
  const canvas = createCanvas(1, 1);
  const toastEl = {
    _text: '',
    set textContent(v) { this._text = v; },
    get textContent() { return this._text; },
    classList: {
      add: (c) => { if (c === 'show') rec.toast.push({ t: t(), ev: 'show', text: toastEl._text }); },
      remove: (c) => { if (c === 'show') rec.toast.push({ t: t(), ev: 'hide' }); },
    },
  };
  const document = {
    getElementById: (id) => (id === 'pet' ? canvas : id === 'hud-toast' ? toastEl : null),
    createElement: () => ({}),
    head: { appendChild() {} },
    visibilityState: 'visible',
  };

  // ---- AudioContext recorder: always "decoded", always "running" (contract C2 RNG note)
  let nodeId = 0;
  const soundNames = [];
  let decoded = 0;
  const logA = (op, o2) => rec.audio.push({ t: t(), op, ...o2 });
  const lastSet = new Map();
  class Param {
    constructor(owner, name, v) { this.owner = owner; this.name = name; this._v = v; }
    get value() { return this._v; }
    set value(v) {
      this._v = v;
      const key = this.owner.id + '.' + this.name;
      if (lastSet.get(key) === v) return; // the master gain is set every frame: record changes only
      lastSet.set(key, v);
      logA('set', { node: this.owner.id, param: this.name, v: r4(v) });
    }
    setValueAtTime(v, when) { logA('setValueAtTime', { node: this.owner.id, v, when: r4(when) }); }
    linearRampToValueAtTime(v, when) { logA('linearRamp', { node: this.owner.id, v, when: r4(when) }); }
    cancelScheduledValues(when) { logA('cancel', { node: this.owner.id, when: r4(when) }); }
    setTargetAtTime(v, when, tc) { logA('target', { node: this.owner.id, v, when: r4(when), tc: r4(tc) }); }
  }
  class GainNode {
    constructor() { this.id = ++nodeId; this.kind = 'gain'; this.gain = new Param(this, 'gain', 1); }
    connect(n) { logA('connect', { from: this.id, to: n.id }); }
  }
  class SourceNode {
    constructor() {
      this.id = ++nodeId; this.kind = 'src'; this.buffer = null; this.loop = false; this.loopStart = 0; this.loopEnd = 0;
      this.playbackRate = new Param(this, 'rate', 1);
    }
    connect(n) { logA('connect', { from: this.id, to: n.id }); }
    start(when, offset) {
      logA('start', { node: this.id, buf: this.buffer && this.buffer.name, rate: r4(this.playbackRate.value), loop: this.loop,
        loopStart: this.loopStart, loopEnd: this.loopEnd, when: when == null ? null : r4(when), offset: offset == null ? null : r4(offset) });
    }
    stop(when) { logA('stop', { node: this.id, when: when == null ? null : r4(when) }); }
  }
  class AudioContextStub {
    constructor() { this.state = 'running'; this.destination = { id: 0, kind: 'destination' }; }
    get currentTime() { return Math.round((nowMs - startMs) * 1e3) / 1e6; }
    createGain() { return new GainNode(); }
    createBufferSource() { return new SourceNode(); }
    decodeAudioData(bytes, ok) { const name = soundNames[decoded++]; ok({ name, duration: 1 }); }
    resume() { return undefined; }
  }

  // ---- window
  const petAPI = {
    onFastMessage: (f) => { petAPI._fast = f; },
    onConfig: (f) => { petAPI._config = f; },
    onAction: (f) => { petAPI._action = f; },
    sendReady: () => rec.events.push({ t: t(), ev: 'ready' }),
    log: () => {},
    updateYarnHitbox: (x, y, r, balls) => rec.yarnMsgs.push({ t: t(), x: r4(x), y: r4(y), r: r4(r), balls: balls.map((b) => b.map(r4)) }),
  };
  const sandbox = {
    innerWidth: width, innerHeight: height, devicePixelRatio: dpr,
    document, petAPI, AudioContext: AudioContextStub,
    addEventListener: (n, f) => { (listeners[n] ||= []).push(f); },
    performance: { now: () => nowMs },
    setTimeout: (fn, ms) => { const id = ++timerSeq; timers.push({ id, due: nowMs + (+ms || 0), fn }); return id; },
    clearTimeout: (id) => { const i = timers.findIndex((x) => x.id === id); if (i >= 0) timers.splice(i, 1); },
    requestAnimationFrame: (cb) => { rafQueue.push(cb); return rafQueue.length; },
    atob: (s) => Buffer.from(s, 'base64').toString('latin1'),
    console: { log() {}, warn() {}, error: (...a) => process.stderr.write('[page error] ' + a.join(' ') + '\n') },
    __rand: rand,
  };
  sandbox.window = sandbox;
  const ctx = vm.createContext(sandbox);
  vm.runInContext('Math.random = __rand;', ctx);
  for (const f of ['engine/pose.js', 'engine/rig.js', 'engine/clips.js', 'engine/controller.js', 'engine/sounds.js', 'pet-social.js']) {
    vm.runInContext(fs.readFileSync(path.join(WWW, f), 'utf8'), ctx, { filename: f });
  }
  // sounds.js is a top-level const: expose it as the page's globals do
  vm.runInContext('globalThis.CatSounds = CatSounds;', ctx);
  for (const n of Object.keys(sandbox.CatSounds)) if (typeof sandbox.CatSounds[n] === 'string') soundNames.push(n);
  if (!draw) vm.runInContext('CatRig.draw = function () {};', ctx);
  vm.runInContext(fs.readFileSync(path.join(WWW, 'pet-app.js'), 'utf8'), ctx, { filename: 'pet-app.js' });

  const host = {
    rec, canvas, sandbox, seed, width, height, dpr, startMs,
    get frame() { return frame; },
    get now() { return nowMs; },
    get t() { return t(); },
    get pets() { return sandbox.DesktopPet.pets; },
    get cfg() { return sandbox.DesktopPet.cfg; },
    se: Math.sin(vm.runInContext('CatRig.ELEVATION', ctx)),
    ce: Math.cos(vm.runInContext('CatRig.ELEVATION', ctx)),
    fast(s) { rec.inputs.push({ f: frame, t: t(), k: 'fast', s }); petAPI._fast(s); },
    config(cfg, silent = true) { rec.inputs.push({ f: frame, t: t(), k: 'config', silent, config: cfg }); petAPI._config({ silent, config: cfg }); },
    action(action, payload = null) { rec.inputs.push({ f: frame, t: t(), k: 'action', action, payload }); petAPI._action({ action, payload }); },
    resize(w, h, d = dpr) {
      rec.inputs.push({ f: frame, t: t(), k: 'resize', w, h, dpr: d });
      sandbox.innerWidth = w; sandbox.innerHeight = h; sandbox.devicePixelRatio = d;
      for (const f of listeners.resize || []) f({});
    },
    /** One display frame: timers that are due, then the animation-frame callbacks, at the new time. */
    step() {
      frame++;
      nowMs = startMs + frame * frameMs;
      for (;;) {
        const due = timers.filter((x) => x.due <= nowMs).sort((a, b) => a.due - b.due || a.id - b.id)[0];
        if (!due) break;
        timers.splice(timers.indexOf(due), 1);
        due.fn();
      }
      const cbs = rafQueue; rafQueue = [];
      for (const cb of cbs) cb(nowMs);
    },
    // the yarn ball's on-screen centre in surface CSS px (pet-app.js yarn center())
    ballCentre(i = 0) {
      const b = host.pets[i].yarn.b;
      return { x: b.x, y: b.z * host.se - (b.y + b.r) * host.ce };
    },
    hotspot(i = 0) { const c = host.pets[i].frameCat; return c && c.hotspot ? { x: c.hotspot.x, y: c.hotspot.y } : null; },
  };
  return host;
}

// Boots the page the way the main app does: bounds, then the full config (`ready` handshake, rust/src/main.rs:774-797).
export function boot(host, cfg) {
  host.fast(`b:0,0,${host.width * host.dpr},${host.height * host.dpr}`);
  host.config({ ...RUST_DEFAULT_CONFIG, ...cfg }, true);
}

// ---------------------------------------------------------------------------------------------- scenarios (C4.4)
// A scenario turns time into the host messages the main app would send. It may read the page state (ball and cat
// positions); what it sends is recorded in the trace, so the Rust side replays the same messages.
const lissajous = (phase, W, H) => (tt) => ({
  x: Math.round(W * (0.5 + 0.33 * Math.sin(tt * 0.9 + phase))),
  y: Math.round(H * (0.5 + 0.28 * Math.sin(tt * 1.3 + phase * 1.7))),
});

function pointerTo(h, p) { h.fast(`m:${p.x},${p.y}`); }

export const SCENARIOS = {
  follow: {
    cfg: { mode: 'follow', sound: false, clickRipples: true, showOutline: true, showShadow: true },
    gen(h, tt, st) {
      const path = (st.path ||= lissajous(st.phase, h.width, h.height));
      const p = path(tt);
      if (tt >= 6.5 && tt < 8) { // shake the mouse around the cat: dizzy or purr
        const c = h.hotspot() || p;
        pointerTo(h, { x: Math.round(c.x + 90 * Math.sin(tt * 38)), y: Math.round(c.y + 30 * Math.sin(tt * 23)) });
      } else pointerTo(h, p);
      if (st.once(3.0)) h.fast(`d:0,${p.x},${p.y},0`);
      if (st.once(3.15)) h.fast(`u:0,${p.x},${p.y}`);
      if (st.once(5.0)) h.fast(`d:1,${p.x},${p.y},0`);
      if (st.once(5.1)) h.fast(`u:1,${p.x},${p.y}`);
      if (st.once(5.8)) h.fast('w:0,240');
    },
  },
  roam: {
    cfg: { mode: 'roam', sound: false },
    gen(h, tt, st) {
      if (st.once(0.1)) pointerTo(h, { x: Math.round(h.width * 0.5), y: Math.round(h.height * 0.5) });
    },
  },
  social: {
    cfg: { mode: 'roam', sound: false, extraCats: [{ coat: 'mochi', mode: 'roam', scale: 0.85 }, { coat: 'calico', mode: 'roam', scale: 0.85 }] },
    gen(h, tt, st) {
      if (st.once(0.1)) pointerTo(h, { x: Math.round(h.width * 0.5), y: Math.round(h.height * 0.5) });
    },
  },
  yarn: {
    cfg: { mode: 'follow', sound: false, yarnEnabled: true },
    gen(h, tt, st) {
      const path = (st.path ||= lissajous(st.phase, h.width, h.height));
      if (st.once(0.1)) pointerTo(h, path(0));
      if (st.once(0.5)) h.action('tossYarn');
      const b = h.ballCentre();
      if (tt >= 0.6 && tt < 3.0) pointerTo(h, { x: Math.round(b.x), y: Math.round(b.y) });
      if (st.once(3.0)) h.fast(`d:0,${Math.round(b.x)},${Math.round(b.y)},2`); // direct hit: the yarn takes the click
      if (tt >= 3.0 && tt < 6.0) pointerTo(h, path(tt));
      if (st.once(6.0)) { const q = path(6); h.fast(`u:0,${q.x},${q.y}`); }
      if (st.once(8.0)) h.fast(`d:1,${Math.round(b.x)},${Math.round(b.y)},2`); // right click: flick it
      if (st.once(8.1)) h.fast(`u:1,${Math.round(b.x)},${Math.round(b.y)}`);
    },
  },
  drag: {
    cfg: { mode: 'follow', sound: false, yarnEnabled: false },
    gen(h, tt, st) {
      const c = h.hotspot() || { x: h.width / 2, y: h.height / 2 };
      if (tt < 2.0) pointerTo(h, { x: Math.round(h.width * 0.4), y: Math.round(h.height * 0.5) });
      if (st.once(2.0)) { st.at = { x: Math.round(c.x), y: Math.round(c.y) }; h.fast(`d:0,${st.at.x},${st.at.y},0`); }
      if (tt >= 2.0 && tt < 5.5) pointerTo(h, { x: Math.round(st.at.x + 380 * (tt - 2) / 3.5), y: Math.round(st.at.y + 140 * Math.sin((tt - 2) * 1.5)) });
      if (st.once(5.5)) h.fast(`u:0,${st.at.x + 380},${st.at.y}`);
      if (tt >= 5.5 && tt < 7.0) pointerTo(h, { x: Math.round(h.width * 0.7), y: Math.round(h.height * 0.6) });
      if (st.once(7.0)) { const q = h.hotspot() || c; st.at = { x: Math.round(q.x), y: Math.round(q.y) }; h.fast(`d:0,${st.at.x},${st.at.y},0`); }
      if (tt >= 7.0 && tt < 9.0) pointerTo(h, { x: Math.round(st.at.x - 200 * (tt - 7) / 2), y: Math.round(st.at.y - 60 * (tt - 7)) });
      if (st.once(9.0)) h.fast(`u:0,${st.at.x - 200},${st.at.y - 120}`);
    },
  },
  toast_sound: {
    cfg: { mode: 'follow', sound: true, soundVolume: 0.6 },
    gen(h, tt, st) {
      const path = (st.path ||= lissajous(st.phase, h.width, h.height));
      pointerTo(h, path(tt));
      if (st.once(0.2)) h.config({ toast: 'Renderer: Native' }, false);
      if (st.once(0.6)) h.action('meow', { loud: 1 });
      if (st.once(1.5)) h.action('purr');
      if (st.once(3.2)) h.action('roll');
      if (st.once(4.4)) h.action('spinFall');
      if (st.once(6.2)) h.action('stretch');
      if (st.once(7.4)) h.action('sleep');
      if (st.once(8.6)) h.action('loading');
      if (st.once(9.0)) h.action('toast', { text: 'Hello cat' });
      if (st.once(9.3)) h.fast('v:1');
      if (st.once(9.6)) h.config({ soundVolume: 0.3 });
    },
  },
};

/** Runs one scenario for `seconds` at 60 Hz and returns the run record (a trace). */
export function runScenario(name, seed, o = {}) {
  const { seconds = 10, stride = 3, draw = false, onFrame = null, width = 1920, height = 1080, dpr = 1, cfgOverride = {}, genOverride = null } = o;
  const sc = SCENARIOS[name];
  if (!sc) throw new Error(`unknown scenario ${name}`);
  const h = createHost({ seed, width, height, dpr, draw });
  const gr = mulberry32(seed * 7919 + 13); // scenario randomness, apart from the page's own stream
  const st = { phase: gr() * 6.28318, fired: new Set(), once: null };
  st.once = (tSec) => { const k = String(tSec); if (st.fired.has(k) || h.t / 1000 < tSec - 1e-9) return false; st.fired.add(k); return true; };
  const config0 = { ...RUST_DEFAULT_CONFIG, ...sc.cfg, ...cfgOverride };
  boot(h, config0);
  const prevState = new Map();
  const hooked = new Set();
  const hook = () => h.pets.forEach((p, i) => {
    if (hooked.has(p)) return;
    hooked.add(p);
    p.cat.on('hit', (e) => h.rec.events.push({ t: h.t, ev: 'hit', pet: i, side: e.side }));
    p.cat.on('meow', (e) => h.rec.events.push({ t: h.t, ev: 'meow', pet: i, loud: r4(e.loud) }));
  });
  hook();
  const total = Math.round(seconds * 60);
  for (let f = 0; f < total; f++) {
    st.tSecPrev = h.t / 1000;
    (genOverride || sc.gen)(h, h.t / 1000, st);
    h.step();
    hook();
    h.pets.forEach((p, i) => {
      const was = prevState.get(p);
      if (was !== p.state) {
        h.rec.transitions.push({ t: h.t, pet: i, kind: 'state', from: was || null, to: p.state });
        prevState.set(p, p.state);
      }
    });
    if (f % stride === 0) {
      h.rec.samples.push({
        t: h.t,
        pets: h.pets.map((p) => {
          const c = p.frameCat;
          return c ? [r4(c.x), r4(c.y), p.state, r4(c.hotspot ? c.hotspot.x : c.x), r4(c.hotspot ? c.hotspot.y : c.y)] : null;
        }),
        yarn: h.pets.map((p) => [r4(p.yarn.b.x), r4(p.yarn.b.y), r4(p.yarn.b.z)]),
      });
    }
    if (onFrame) onFrame(h, f);
  }
  return {
    seed, config0, frames: total, fps: 60, start_ms: h.startMs, size: [width, height, dpr],
    inputs: h.rec.inputs, transitions: h.rec.transitions, events: h.rec.events, audio: h.rec.audio,
    toast: h.rec.toast, yarn_msgs: h.rec.yarnMsgs, samples: h.rec.samples,
  };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
  const out = arg('--out', path.join(REPO, 'rust/cat-engine/tests/traces'));
  const seeds = +arg('--seeds', 20);
  const only = arg('--only', null);
  fs.mkdirSync(out, { recursive: true });
  const manifest = { version: 1, seconds: 10, fps: 60, seeds, scenarios: {} };
  for (const name of Object.keys(SCENARIOS)) {
    if (only && only !== name) continue;
    const runs = [];
    for (let s = 1; s <= seeds; s++) runs.push(runScenario(name, s));
    const text = JSON.stringify({ version: 1, scenario: name, runs }) + '\n';
    fs.writeFileSync(path.join(out, `${name}.json`), text);
    manifest.scenarios[name] = { file: `${name}.json`, runs: runs.length, sha256: crypto.createHash('sha256').update(text).digest('hex'),
      transitions: runs.reduce((n, r) => n + r.transitions.length, 0), audio_ops: runs.reduce((n, r) => n + r.audio.length, 0) };
    console.log(`${name}: ${runs.length} runs, ${(text.length / 1024).toFixed(0)} KB`);
  }
  if (!only) fs.writeFileSync(path.join(out, 'manifest.json'), JSON.stringify(manifest, null, 1) + '\n');
}
