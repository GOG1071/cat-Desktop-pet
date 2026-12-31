#!/usr/bin/env python3
"""Compares a grim capture with a phase-1 frame golden by the C4.1 rule (contract.md): at most 0.5% of pixels with any
channel delta > 24, and alpha IoU >= 0.98. Headless Sway shows black where nothing is drawn (no swaybg), so the golden is
flattened over black and compared with the capture's RGB (= premultiplied colour); the capture has no alpha channel, so the
coverage mask on both sides is "any channel > 8 over black", with the 1 px slack of rust/cat-engine/tests/render_golden.rs.

  frame_compare.py GOLDEN.png CAPTURE.png   (prints one JSON line; exit 0 = within tolerance, 1 = outside, 2 = error)
"""
import json, subprocess, sys

OVER_MAX, IOU_MIN, MASK_MIN = 0.005, 0.98, 8

def rgb(path, flatten):
    args = ["magick", path] + (["-background", "black", "-flatten"] if flatten else []) + ["-depth", "8", "-colorspace", "sRGB", "rgb:-"]
    dims = subprocess.run(["magick", "identify", "-format", "%w %h", path + "[0]"], capture_output=True, check=True).stdout.split()
    return int(dims[0]), int(dims[1]), subprocess.run(args, capture_output=True, check=True).stdout

def main():
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr); return 2
    gw, gh, g = rgb(sys.argv[1], True)
    cw, ch, c = rgb(sys.argv[2], False)
    if (gw, gh) != (cw, ch):
        print(json.dumps({"ok": False, "error": f"size differs: golden {gw}x{gh}, capture {cw}x{ch}"})); return 2
    n = gw * gh
    over, ga, ca = 0, set(), set()
    for i in range(n):
        j = 3 * i
        r0, g0, b0, r1, g1, b1 = g[j], g[j + 1], g[j + 2], c[j], c[j + 1], c[j + 2]
        if abs(r0 - r1) > 24 or abs(g0 - g1) > 24 or abs(b0 - b1) > 24:
            over += 1
        if r0 > MASK_MIN or g0 > MASK_MIN or b0 > MASK_MIN: ga.add(i)
        if r1 > MASK_MIN or g1 > MASK_MIN or b1 > MASK_MIN: ca.add(i)
    def near(s, i):
        x, y = i % gw, i // gw
        return any(0 <= x + dx < gw and 0 <= y + dy < gh and (i + dy * gw + dx) in s for dy in (-1, 0, 1) for dx in (-1, 0, 1))
    total = len(ga) + len(ca)
    shared = sum(near(ga, i) for i in ca) + sum(near(ca, i) for i in ga)
    iou = 1.0 if total == 0 else shared / total
    ok = over / n <= OVER_MAX and iou >= IOU_MIN and len(ga) > 0
    print(json.dumps({"ok": ok, "pixels_over_24": over, "share_over_24": round(over / n, 6), "alpha_iou": round(iou, 4),
                      "golden_covered": len(ga), "capture_covered": len(ca), "limits": {"share_over_24": OVER_MAX, "alpha_iou": IOU_MIN}}))
    return 0 if ok else 1

sys.exit(main())
