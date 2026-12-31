// Renders the golden images from the CURRENT JS (contract C4.1): cats, yarn, ripples, and the whole-frame images for the
// phase-6 frozen-clock check.   bun render-goldens.mjs [--out DIR] [--coats a,b,c] [--bench]
//   --coats   limit the cat goldens to these coats (default: all 22)
//   --bench   only measure the JS draw time per cat (writes js-draw-time.json next to the manifest)
// Pixel format: PNG straight RGBA from @napi-rs/canvas (Skia). manifest.json lists every file with its sha256 and the
// parameters the Rust side needs to re-render it; contract_test.rs checks the hashes (a hand edit turns it red).
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { createRequire } from 'node:module';
import { createCanvas } from '@napi-rs/canvas';
import { createHost, boot, runScenario, REPO, RUST_DEFAULT_CONFIG } from './trace-behaviour.mjs';

const require = createRequire(import.meta.url);
const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const OUT = arg('--out', path.join(REPO, 'rust/cat-engine/tests/golden'));
const Rig = require(path.join(REPO, 'www/engine/rig.js'));
const Clips = require(path.join(REPO, 'www/engine/clips.js'));
const PoseJs = require(path.join(REPO, 'www/engine/pose.js'));
const HERO = -Math.PI / 4;
const PXS = [1, 2, 3.2];
// A cat is drawn at (0,0) with scale 1; the canvas covers this CSS box around it.
const CAT_VIEW = { x0: -150, y0: -210, x1: 150, y1: 110 };
const sha = (b) => crypto.createHash('sha256').update(b).digest('hex');
const entries = [];
const poseData = {}; // pose name -> pose (same for every coat)

function save(rel, canvas, meta) {
  const buf = canvas.toBuffer('image/png');
  const p = path.join(OUT, rel);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, buf);
  entries.push({ file: rel, bytes: buf.length, sha256: sha(buf), width: canvas.width, height: canvas.height, ...meta });
}

const POSES = {
  stand: () => Clips.clips.idle.pose(0),
  walk: () => Clips.clips.walk.pose(0.18),
  sit1: () => Clips.SITS[0](1.0), sit2: () => Clips.SITS[1](1.0), sit3: () => Clips.SITS[2](1.0),
  sit4: () => Clips.SITS[3](1.0), sit5: () => Clips.SITS[4](1.0),
  lieDown: () => Clips.clips.lieDown.pose(2.1),
  sleep: () => Clips.clips.sleep.pose(1.0),
  stretch: () => Clips.clips.stretch.pose(1.4),
  roll: () => Clips.clips.roll.pose(0.2),
  pawBoth: () => Clips.clips.pawBoth.pose(0.26),
};

function drawCat(coat, pose, px, on) {
  const w = Math.ceil((CAT_VIEW.x1 - CAT_VIEW.x0) * px), h = Math.ceil((CAT_VIEW.y1 - CAT_VIEW.y0) * px);
  const cv = createCanvas(w, h);
  const ctx = cv.getContext('2d');
  ctx.setTransform(px, 0, 0, px, -CAT_VIEW.x0 * px, -CAT_VIEW.y0 * px);
  Rig.draw(ctx, pose, { x: 0, y: 0, scale: 1, coat, outline: on, shadow: on, view: [CAT_VIEW.x0, CAT_VIEW.y0, CAT_VIEW.x1, CAT_VIEW.y1] });
  return cv;
}

function catGoldens() {
  poseData['@rest'] = PoseJs.rest(); // contract_test compares Pose::rest() with it
  const only = arg('--coats', '');
  const coats = Object.keys(Rig.COATS).filter((c) => !only || only.split(',').includes(c));
  for (const coat of coats) {
    for (const [pn, mk] of Object.entries(POSES)) {
      const pose = mk(); pose.root.yaw = HERO; poseData[pn] = pose;
      for (const px of PXS) for (const on of [false, true]) {
        save(`cat/${coat}_${pn}_px${px}_${on ? 'on' : 'off'}.png`, drawCat(coat, pose, px, on),
          { kind: 'cat', coat, pose: pn, px, outline: on, shadow: on, scale: 1, yaw: HERO, view: CAT_VIEW });
      }
    }
  }
  // other points of view, so a yaw bug cannot hide behind the hero angle
  for (const [pn, yaw] of [['stand', 0], ['stand', Math.PI / 2], ['stand', Math.PI], ['stand', -Math.PI / 2], ['walk', 0], ['walk', Math.PI / 2], ['walk', Math.PI], ['walk', -Math.PI / 2]]) {
    const pose = POSES[pn](); pose.root.yaw = yaw;
    const tag = `yaw${Math.round(yaw * 180 / Math.PI)}`;
    poseData[`${pn}@${tag}`] = pose;
    save(`cat/kitsune_${pn}_${tag}_px2_off.png`, drawCat('kitsune', pose, 2, false), { kind: 'cat', coat: 'kitsune', pose: `${pn}@${tag}`, px: 2, outline: false, shadow: false, scale: 1, yaw, view: CAT_VIEW });
  }
}

const rotY = (a) => [Math.cos(a), 0, Math.sin(a), 0, 1, 0, -Math.sin(a), 0, Math.cos(a)];
const rotX = (a) => [1, 0, 0, 0, Math.cos(a), -Math.sin(a), 0, Math.sin(a), Math.cos(a)];
const mul = (A, B) => { const R = []; for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) R.push(A[i * 3] * B[j] + A[i * 3 + 1] * B[3 + j] + A[i * 3 + 2] * B[6 + j]); return R; };
const SPINS = [rotY(0), mul(rotY(1.1), rotX(0.4)), mul(rotY(2.3), rotX(-0.7)), mul(rotY(4.0), rotX(1.2))];

function yarnGoldens() {
  const h = createHost({ draw: false });
  boot(h, { yarnEnabled: true, sound: false, scale: 1, mode: 'roam' });
  const yarn = h.pets[0].yarn;
  const view = { x0: -50, y0: -60, x1: 130, y1: 40 };
  for (const px of [1, 2]) for (let si = 0; si < SPINS.length; si++) for (const tail of [false, true]) for (const on of [false, true]) {
    const b = yarn.b;
    b.x = 0; b.z = 0; b.y = 0; b.r = 18; b.m = SPINS[si].slice();
    b.tail = tail ? Array.from({ length: 15 }, (_, i) => ({ x: b.x + b.r * 0.2 + i * b.r * 0.2, z: b.z + b.r * 0.5 + Math.sin(i * 0.62) * b.r * 0.42 })) : [];
    h.cfg.showOutline = on; h.cfg.showShadow = on;
    const w = Math.ceil((view.x1 - view.x0) * px), hh = Math.ceil((view.y1 - view.y0) * px);
    const cv = createCanvas(w, hh);
    const ctx = cv.getContext('2d');
    ctx.setTransform(px, 0, 0, px, -view.x0 * px, -view.y0 * px);
    yarn.draw(ctx);
    save(`yarn/spin${si}_${tail ? 'tail' : 'notail'}_px${px}_${on ? 'on' : 'off'}.png`, cv,
      { kind: 'yarn', spin: si, tail, px, outline: on, shadow: on, view, ball: { x: b.x, y: b.y, z: b.z, r: b.r, m: b.m, tail: b.tail } });
  }
}

// A ripple only shows after a paw strike (pet-app.js:617-622). Strike once, then capture the frame of the hit and the
// frames 14 and 28 later (t = 1/60, ~0.233 and ~0.467 s of the 0.48 s life); the cat itself is not drawn here.
function rippleGoldens() {
  const W = 1920, H = 1080, wanted = [0, 14, 28];
  for (const dpr of [1, 2]) {
    const h = createHost({ draw: false, width: W, height: H, dpr });
    boot(h, { mode: 'follow', sound: false, yarnEnabled: false, clickRipples: true, scale: 1, showOutline: false, showShadow: false });
    let hit = null;
    h.pets[0].cat.on('hit', (e) => { hit = { x: e.x, y: e.y, side: e.side }; });
    for (let f = 0; f < 90; f++) { h.fast('m:900,500'); h.step(); }
    h.fast('d:0,900,500,0');
    let prev = h.now, acc = 0, k = -1;
    for (let f = 0; f < 120 && k < 28; f++) {
      h.step();
      const dt = (h.now - prev) / 1000; prev = h.now;
      if (!hit && k < 0) continue;
      k++; acc += dt;           // the page adds dt to r.t in the frame of the hit, then draws it
      if (!wanted.includes(k)) continue;
      const cw = 120 * dpr, ch = 60 * dpr, sx = Math.round((hit.x - 60) * dpr), sy = Math.round((hit.y - 30) * dpr);
      const cv = createCanvas(cw, ch);
      cv.getContext('2d').drawImage(h.canvas, sx, sy, cw, ch, 0, 0, cw, ch);
      save(`ripple/ripple_k${k}_px${dpr}.png`, cv, { kind: 'ripple', px: dpr, frame_k: k, t: acc, x: hit.x, y: hit.y, s: 1, side: hit.side,
        crop_css: { x0: hit.x - 60, y0: hit.y - 30, w: 120, h: 60 } });
    }
    if (!hit) throw new Error('no paw strike happened: the ripple golden has nothing to capture');
  }
}

// Whole surface after 5 s of a scenario at seed 1 (frozen-clock check of phase 6), 1920x1080 at dpr 1.
function frameGoldens() {
  const names = ['A', 'B', 'C', 'D', 'E', 'F', 'G'];
  const coats = Object.keys(Rig.COATS);
  const specs = [
    { name: 'cats1_follow', scenario: 'follow', cfg: {} },
    { name: 'cats8_roam', scenario: 'roam', cfg: { scale: 1, showOutline: false, showShadow: false,
      extraCats: names.map((_, i) => ({ coat: coats[(i + 3) % coats.length], mode: 'roam', scale: 1 })) } },
  ];
  for (const sp of specs) {
    const total = 300;
    let png = null;
    const run = runScenario(sp.scenario, 1, { seconds: 5, draw: true, cfgOverride: sp.cfg, onFrame: (h, f) => { if (f === total - 1) png = h.canvas; } });
    save(`frame/${sp.name}_seed1_t5000.png`, png, { kind: 'frame', scenario: sp.scenario, seed: 1, t_ms: 5000, frames: run.frames, fps: 60,
      size: run.size, start_ms: run.start_ms, config0: run.config0, inputs: run.inputs,
      final: run.samples[run.samples.length - 1], transitions: run.transitions });
  }
}

if (process.argv.includes('--bench')) {
  // JS draw time per cat at the README scenario: size 160% -> px 1.6, outline and shadow on. Node + @napi-rs/canvas (Skia), NOT WebKit.
  const coats = Object.keys(Rig.COATS).slice(0, 8);
  const times = [];
  const cv = createCanvas(700, 700);
  const ctx = cv.getContext('2d');
  for (const coat of coats) for (const pn of ['stand', 'walk', 'sit1']) {
    const pose = POSES[pn](); pose.root.yaw = HERO;
    for (let i = 0; i < 150; i++) {
      ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.clearRect(0, 0, 700, 700);
      const t0 = performance.now();
      Rig.draw(ctx, pose, { x: 350, y: 450, scale: 1.6, coat, outline: true, shadow: true });
      times.push(performance.now() - t0);
    }
  }
  times.sort((a, b) => a - b);
  const q = (p) => +times[Math.min(times.length - 1, Math.floor(p * times.length))].toFixed(3);
  const res = { what: 'Rig.draw per cat, node + @napi-rs/canvas (Skia CPU), scale 1.6, outline+shadow on, 8 coats x 3 poses x 150', n: times.length, p50_ms: q(0.5), p95_ms: q(0.95), max_ms: q(1) };
  fs.mkdirSync(OUT, { recursive: true });
  fs.writeFileSync(path.join(OUT, 'js-draw-time.json'), JSON.stringify(res, null, 1) + '\n');
  console.log(JSON.stringify(res));
  process.exit(0);
}

catGoldens();
yarnGoldens();
rippleGoldens();
frameGoldens();
fs.writeFileSync(path.join(OUT, 'manifest.json'), JSON.stringify({ version: 1, generator: 'tools/golden/render-goldens.mjs', canvas: '@napi-rs/canvas 0.1.70',
  tolerance: { per_image_pixels_over_24: 0.005, alpha_iou: 0.98 }, count: entries.length, poses: poseData, entries }, null, 1) + '\n');
const total = entries.reduce((n, e) => n + e.bytes, 0);
const kinds = entries.reduce((m, e) => ({ ...m, [e.kind]: (m[e.kind] || 0) + 1 }), {});
console.log(`render-goldens: ${entries.length} images, ${(total / 1048576).toFixed(1)} MB`, JSON.stringify(kinds));
