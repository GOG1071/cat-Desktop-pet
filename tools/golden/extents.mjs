// Measures the real bounding box of everything a cat draws (contract C4.5) and derives CAT_BOX.
//   bun extents.mjs [--out FILE] [--quick]
// Renders through the JS rig into a canvas much larger than a cat and records the box of all non-transparent pixels:
//   (a) every clip at its sampled frames, 22 coats, hero angle;  (b) the same at 8 view angles for 4 coats;
//   (c) every pose the controller produced in the six behaviour scenarios (leaps, drag stretch, spin, bubbles...);
//   all with outline, shadow and fx on, at CSS scales 0.5-3 and dpr 1 and 2.
// The numbers are in cat units: pixels from the cat's ground point (x, y), divided by the scale. CAT_BOX = that box + 4,
// never smaller than the JS catBox (-130, -180, 130, 88).
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { createCanvas } from '@napi-rs/canvas';
import { SCENARIOS, runScenario, REPO } from './trace-behaviour.mjs';

const require = createRequire(import.meta.url);
const Rig = require(path.join(REPO, 'www/engine/rig.js'));
const Clips = require(path.join(REPO, 'www/engine/clips.js'));
const arg = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const OUT = arg('--out', path.join(REPO, 'rust/cat-engine/tests/golden/extents.json'));
const quick = process.argv.includes('--quick');
const HERO = -Math.PI / 4;
const JS_CAT_BOX = [-130, -180, 130, 88];
const MARGIN = 4;

// canvas box in cat units around the ground point; far larger than any cat
const BOX = { x0: -380, y0: -480, x1: 380, y1: 200 };
const canvases = new Map();
function surface(scale, dpr) {
  const k = `${scale}@${dpr}`;
  if (!canvases.has(k)) {
    const px = scale * dpr;
    const w = Math.ceil((BOX.x1 - BOX.x0) * scale * dpr), h = Math.ceil((BOX.y1 - BOX.y0) * scale * dpr);
    const cv = createCanvas(w, h);
    canvases.set(k, { cv, ctx: cv.getContext('2d'), w, h, px, dpr });
  }
  return canvases.get(k);
}

const total = { n: 0 };
const per = new Map(); // "scale@dpr" -> { x0,y0,x1,y1, src: {} } in cat units
const touched = [];

async function measure(pose, coat, scale, dpr, source) {
  const S = surface(scale, dpr);
  const { ctx, cv, w, h } = S;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, w, h);
  ctx.setTransform(dpr, 0, 0, dpr, -BOX.x0 * scale * dpr, -BOX.y0 * scale * dpr);
  Rig.draw(ctx, pose, { x: 0, y: 0, scale, coat, outline: true, shadow: true, view: [-1e5, -1e5, 1e5, 1e5] });
  const data = new Uint32Array(ctx.getImageData(0, 0, w, h).data.buffer);
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) {
    const row = y * w;
    let rx0 = -1, rx1 = -1;
    for (let x = 0; x < w; x++) if ((data[row + x] >>> 24) !== 0) { rx0 = x; break; }
    if (rx0 < 0) continue;
    for (let x = w - 1; x >= 0; x--) if ((data[row + x] >>> 24) !== 0) { rx1 = x; break; }
    if (y < y0) y0 = y; y1 = y;
    if (rx0 < x0) x0 = rx0; if (rx1 > x1) x1 = rx1;
  }
  total.n++;
  // Yield so bun can free the getImageData buffers; without this memory grows ~570 MB/s until the OOM killer hits.
  if (total.n % 16 === 0) await new Promise((r) => setImmediate(r));
  if (x1 < 0) return;
  if (x0 === 0 || y0 === 0 || x1 === w - 1 || y1 === h - 1) touched.push({ source, coat, scale, dpr });
  // pixel edges -> cat units (pixel x covers [x, x+1))
  const ux0 = (x0 / (scale * dpr)) + BOX.x0, uy0 = (y0 / (scale * dpr)) + BOX.y0;
  const ux1 = ((x1 + 1) / (scale * dpr)) + BOX.x0, uy1 = ((y1 + 1) / (scale * dpr)) + BOX.y0;
  const k = `${scale}@${dpr}`;
  const e = per.get(k) || { scale, dpr, x0: 1e9, y0: 1e9, x1: -1e9, y1: -1e9, by_source: {} };
  per.set(k, e);
  const s = (e.by_source[source] ||= { x0: 1e9, y0: 1e9, x1: -1e9, y1: -1e9, n: 0 });
  for (const t of [e, s]) { t.x0 = Math.min(t.x0, ux0); t.y0 = Math.min(t.y0, uy0); t.x1 = Math.max(t.x1, ux1); t.y1 = Math.max(t.y1, uy1); }
  s.n++;
}

const clone = (o) => JSON.parse(JSON.stringify(o));
const coats = Object.keys(Rig.COATS);
const combos = quick ? [[1, 1]] : [[0.5, 1], [1, 1], [1.6, 1], [3, 2]];

// (a) every clip, every sampled frame, every coat (denser at scale 1, thinner at the others)
for (const [scale, dpr] of combos) {
  const every = scale === 1 && dpr === 1 ? 1 : 4;
  const list = scale === 1 && dpr === 1 ? coats : coats.filter((_, i) => i % 5 === 0);
  for (const coat of list) for (const [name, clip] of Object.entries(Clips.clips)) {
    for (let f = 0; f <= clip.frames; f += every) {
      const pose = clip.pose((f / clip.frames) * clip.duration); pose.root.yaw = HERO;
      await measure(pose, coat, scale, dpr, 'clip:' + name);
    }
  }
}
// (a2) sit variants and stretch kinds are separate pose functions
for (const [scale, dpr] of combos) for (const coat of coats.filter((_, i) => i % 3 === 0)) {
  for (let i = 0; i < Clips.SITS.length; i++) for (let k = 0; k < 16; k++) { const p = Clips.SITS[i](k * 0.4); p.root.yaw = HERO; await measure(p, coat, scale, dpr, 'sit' + i); }
}
// (b) view angles
for (const coat of ['kitsune', 'galaxy', 'ragdoll', 'calico'].filter((c) => Rig.COATS[c])) {
  for (let a = 0; a < 8; a++) for (const [name, clip] of Object.entries(Clips.clips)) {
    for (let f = 0; f <= clip.frames; f += 2) {
      const pose = clip.pose((f / clip.frames) * clip.duration); pose.root.yaw = (a * Math.PI) / 4;
      await measure(pose, coat, 1, 1, 'yaw:' + name);
    }
  }
}
// (c) what the controller really produced
const seeds = quick ? [1] : [1, 2, 3];
for (const name of Object.keys(SCENARIOS)) for (const seed of seeds) {
  const frames = [];
  runScenario(name, seed, { draw: false, onFrame: (h, f) => {
    if (f % 2) return;
    h.pets.forEach((p) => { const c = p.frameCat; if (c) frames.push({ pose: clone(c.pose), scale: c.scale, coat: p.coat }); });
  } });
  for (const fr of frames) await measure(fr.pose, fr.coat, fr.scale, 1, 'scenario:' + name);
}

const entries = [...per.values()];
const all = entries.reduce((a, e) => ({ x0: Math.min(a.x0, e.x0), y0: Math.min(a.y0, e.y0), x1: Math.max(a.x1, e.x1), y1: Math.max(a.y1, e.y1) }), { x0: 1e9, y0: 1e9, x1: -1e9, y1: -1e9 });
const r2 = (v) => Math.round(v * 100) / 100;
const catBox = [Math.min(JS_CAT_BOX[0], Math.floor(all.x0 - MARGIN)), Math.min(JS_CAT_BOX[1], Math.floor(all.y0 - MARGIN)),
  Math.max(JS_CAT_BOX[2], Math.ceil(all.x1 + MARGIN)), Math.max(JS_CAT_BOX[3], Math.ceil(all.y1 + MARGIN))];
const res = {
  version: 1,
  what: 'real bounding box of all non-transparent pixels, in cat units (px from the ground point / scale); outline, shadow, fx on',
  renders: total.n, margin: MARGIN, js_cat_box: JS_CAT_BOX,
  measured: { x0: r2(all.x0), y0: r2(all.y0), x1: r2(all.x1), y1: r2(all.y1) },
  cat_box: catBox,
  per_scale: entries.map((e) => ({ scale: e.scale, dpr: e.dpr, x0: r2(e.x0), y0: r2(e.y0), x1: r2(e.x1), y1: r2(e.y1),
    by_source: Object.fromEntries(Object.entries(e.by_source).map(([k, v]) => [k, { x0: r2(v.x0), y0: r2(v.y0), x1: r2(v.x1), y1: r2(v.y1), n: v.n }])) })),
};
if (touched.length) { console.error('canvas edge reached (the box is larger than measured; widen BOX):', JSON.stringify(touched.slice(0, 5))); process.exit(1); }
fs.mkdirSync(path.dirname(OUT), { recursive: true });
fs.writeFileSync(OUT, JSON.stringify(res, null, 1) + '\n');
console.log(`extents: ${total.n} renders; measured`, JSON.stringify(res.measured), 'CAT_BOX', JSON.stringify(catBox), 'JS', JSON.stringify(JS_CAT_BOX));
