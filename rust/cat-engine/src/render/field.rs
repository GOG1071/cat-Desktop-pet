//! One flowing outline (`rig.js:708-844`): every part gives a distance field on a grid, the fields are melted together and the
//! outline is traced around the result as one smooth curve. Fields are f32 like the JS `Float32Array`s.

use super::canvas::Cx;
#[path = "melt.rs"]
mod simd;
use super::math::*;
use super::skeleton::Skel;
use super::volumes::*;
use crate::contract::Pose;

const PAD: f64 = 7.0;

/// Bench/test switch: `true` runs the scalar `melt` (what a CPU without AVX2 runs, the phone included) on any CPU.
#[allow(dead_code)]
pub fn force_scalar(on: bool) {
    simd::SCALAR_ONLY.store(on, std::sync::atomic::Ordering::Relaxed);
}
const FAR: f32 = 30.0;

#[derive(Clone, Copy, Default)]
pub struct Dims {
    pub gw: usize,
    pub gh: usize,
    pub gx: f64,
    pub gy: f64,
    pub gs: f64,
}

pub struct Grid {
    pub d: Dims,
    pub field: Vec<Vec<f32>>,
    pub sum: Vec<f32>,
    pub sharp: Vec<f32>,
    pub tmp: Vec<f32>,
    pub link: Vec<i32>,
}

impl Grid {
    pub fn new() -> Grid {
        Grid { d: Dims::default(), field: (0..9).map(|_| Vec::new()).collect(), sum: Vec::new(), sharp: Vec::new(), tmp: Vec::new(), link: Vec::new() }
    }
}

fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = k - (a - b).abs();
    (if a < b { a } else { b }) - if h > 0.0 { h * h / k / 4.0 } else { 0.0 }
}
/// JS `Math.round` (half up).
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

impl Rig {
    fn set_grid(&mut self, px: f64) {
        let (mut x0, mut y0, mut x1, mut y1) = (1e9f64, 1e9f64, -1e9f64, -1e9f64);
        for s in &self.sl {
            let (a, b) = (s.quu.sqrt(), s.qvv.sqrt());
            x0 = x0.min(s.cu - a);
            x1 = x1.max(s.cu + a);
            y0 = y0.min(s.cv - b);
            y1 = y1.max(s.cv + b);
        }
        let gs = if px > 3.0 { 0.55 } else { clamp(3.2 / px, 1.0, 1.25) };
        let gx = ((x0 - PAD) / gs).floor() * gs;
        let gy = ((y0 - PAD) / gs).floor() * gs;
        let gw = ((x1 + PAD - gx) / gs).ceil() as usize + 1;
        let gh = ((y1 + PAD - gy) / gs).ceil() as usize + 1;
        let n = gw * gh;
        let g = &mut self.grid;
        g.d = Dims { gw, gh, gx, gy, gs };
        if g.sum.len() < n {
            let cap = (n as f64 * 1.3).ceil() as usize;
            for f in g.field.iter_mut() {
                f.resize(cap, 0.0);
            }
            g.sum.resize(cap, 0.0);
            g.sharp.resize(cap, 0.0);
            g.tmp.resize(cap, 0.0);
            g.link.resize(cap * 2, -1);
        }
    }

    /// Distance to the hull of slices a and b, melted into `f`: k = 0 plain union, else the width of the melt.
    fn melt(&self, f: &mut [f32], a: usize, b: usize, step: usize, k: f64, inset: f64) {
        let Dims { gw, gh, gx, gy, gs } = self.grid.d;
        let (o1, o2) = (a * NDIR, b * NDIR);
        let nj = NDIR / step;
        let (mut c, mut s, mut h) = ([0.0f64; NDIR], [0.0f64; NDIR], [0.0f64; NDIR]);
        for jj in 0..nj {
            let j = jj * step;
            c[jj] = self.cs[j];
            s[jj] = self.sn[j];
            h[jj] = self.hh[o1 + j].max(self.hh[o2 + j]) - inset;
        }
        let lo = |t: f64| t.max(0.0) as i64;
        let x0 = lo(((-h[nj / 2] - PAD - gx) / gs).floor());
        let x1 = (gw as i64 - 1).min(((h[0] + PAD - gx) / gs).ceil() as i64);
        let y0 = lo(((-h[nj * 3 / 4] - PAD - gy) / gs).floor());
        let y1 = (gh as i64 - 1).min(((h[nj / 4] + PAD - gy) / gs).ceil() as i64);
        let (sa, sb) = (&self.sl[a], &self.sl[b]);
        let (mx, my) = ((sa.cu + sb.cu) / 2.0, (sa.cv + sb.cv) / 2.0);
        let far = (sa.quu.max(sa.qvv) + sa.quv.abs()).sqrt().max((sb.quu.max(sb.qvv) + sb.quv.abs()).sqrt()) + (sa.cu - sb.cu).hypot(sa.cv - sb.cv) / 2.0 - inset;
        if !simd::available() {
            return self.melt_scalar(f, a, b, step, k, inset);
        }
        // no cell farther than `reach` from the hull's circle is ever touched
        let reach = far + PAD;
        if reach < 0.0 {
            return;
        }
        let (mut av, mut c32) = ([0.0f32; NDIR], [0.0f32; NDIR]);
        for jj in 0..nj {
            c32[jj] = c[jj] as f32;
        }
        for y in y0..=y1 {
            let vv = gy + y as f64 * gs;
            let dv = (vv - my) * (vv - my);
            let rest = reach * reach - dv;
            if rest < 0.0 {
                continue;
            }
            let w = rest.sqrt();
            let xa = lo(((mx - w - gx) / gs).floor() - 1.0).max(x0);
            let xb = (((mx + w - gx) / gs).ceil() as i64 + 1).min(x1);
            if xa > xb {
                continue;
            }
            for jj in 0..nj {
                av[jj] = (vv * s[jj] - h[jj]) as f32;
            }
            let r = simd::Row { c: &c32[..nj], a: &av[..nj], coarse: NDIR / 8 / step, k: k as f32, far: far as f32, mx: mx as f32, dv: dv as f32, pad: PAD as f32, gx: gx as f32, gs: gs as f32 };
            simd::row(&r, &mut f[y as usize * gw..(y as usize + 1) * gw], xa as usize, xb as usize);
        }
    }

    /// The scalar `melt` (hill climb from the best compass direction), used where AVX2 is missing.
    fn melt_scalar(&self, f: &mut [f32], a: usize, b: usize, step: usize, k: f64, inset: f64) {
        let Dims { gw, gh, gx, gy, gs } = self.grid.d;
        let (o1, o2, c8) = (a * NDIR, b * NDIR, NDIR / 8);
        let mut h = [0.0f64; NDIR];
        for j in (0..NDIR).step_by(step) {
            h[j] = self.hh[o1 + j].max(self.hh[o2 + j]) - inset;
        }
        let lo = |t: f64| t.max(0.0) as i64;
        let x0 = lo(((-h[NDIR / 2] - PAD - gx) / gs).floor());
        let x1 = (gw as i64 - 1).min(((h[0] + PAD - gx) / gs).ceil() as i64);
        let y0 = lo(((-h[NDIR * 3 / 4] - PAD - gy) / gs).floor());
        let y1 = (gh as i64 - 1).min(((h[NDIR / 4] + PAD - gy) / gs).ceil() as i64);
        let (h0, h1, h2, h3, h4, h5, h6, h7) = (h[0], h[c8], h[2 * c8], h[3 * c8], h[4 * c8], h[5 * c8], h[6 * c8], h[7 * c8]);
        let (sa, sb) = (&self.sl[a], &self.sl[b]);
        let (mx, my) = ((sa.cu + sb.cu) / 2.0, (sa.cv + sb.cv) / 2.0);
        let far = (sa.quu.max(sa.qvv) + sa.quv.abs()).sqrt().max((sb.quu.max(sb.qvv) + sb.quv.abs()).sqrt()) + (sa.cu - sb.cu).hypot(sa.cv - sb.cv) / 2.0 - inset;
        let (cs, sn) = (&self.cs, &self.sn);
        let r2 = std::f64::consts::SQRT_2 / 2.0;
        let nx = |at: usize| if at + step == NDIR { 0 } else { at + step };
        let pv = |at: usize| if at != 0 { at - step } else { NDIR - step };
        for y in y0..=y1 {
            let vv = gy + y as f64 * gs;
            let dv = (vv - my) * (vv - my);
            for x in x0..=x1 {
                let u = gx + x as f64 * gs;
                let q = y as usize * gw + x as usize;
                let old = f[q] as f64;
                if old < -7.0 {
                    continue;
                }
                let lim = far + if old + k < PAD { old + k } else { PAD };
                if lim < 0.0 || (u - mx) * (u - mx) + dv > lim * lim {
                    continue;
                }
                let (p, m) = ((u + vv) * r2, (vv - u) * r2);
                let (mut best, mut at) = (u - h0, 0usize);
                for (d, i) in [(p - h1, 1), (vv - h2, 2), (m - h3, 3), (-u - h4, 4), (-p - h5, 5), (-vv - h6, 6), (-m - h7, 7)] {
                    if d > best {
                        best = d;
                        at = i * c8;
                    }
                }
                if best > old + k || best > PAD {
                    continue;
                }
                let mut j = nx(at);
                let mut r = u * cs[j] + vv * sn[j] - h[j];
                j = pv(at);
                let mut l = u * cs[j] + vv * sn[j] - h[j];
                if r > best {
                    loop {
                        l = best;
                        best = r;
                        at = nx(at);
                        j = nx(at);
                        r = u * cs[j] + vv * sn[j] - h[j];
                        if r <= best {
                            break;
                        }
                    }
                } else {
                    while l > best {
                        r = best;
                        best = l;
                        at = pv(at);
                        j = pv(at);
                        l = u * cs[j] + vv * sn[j] - h[j];
                    }
                }
                let bend = 2.0 * best - l - r;
                if bend > 1e-6 {
                    best += (r - l) * (r - l) / (8.0 * bend);
                }
                if k != 0.0 {
                    let hh = (k - (best - old).abs()).max(0.0) / k;
                    f[q] = (best.min(old) - hh * hh * k / 4.0) as f32;
                } else if best < old {
                    f[q] = best as f32;
                }
            }
        }
    }

    /// Rounds off what is smaller than a joint (a [1 2 1] blur, `times` rounds, over `bx`).
    fn soften(d: Dims, f: &mut [f32], tmp: &mut [f32], times: i64, bx: Option<[usize; 4]>) {
        let [x0, y0, x1, y1] = bx.unwrap_or([0, 0, d.gw - 1, d.gh - 1]);
        let gw = d.gw;
        for _ in 0..times.max(0) {
            for y in y0..=y1 {
                let (o, e) = (y * gw + x0, y * gw + x1);
                tmp[o] = f[o];
                tmp[e] = f[e];
                for q in o + 1..e {
                    tmp[q] = (f[q - 1] + 2.0 * f[q] + f[q + 1]) * 0.25;
                }
            }
            for y in y0 + 1..y1 {
                let (o, e) = (y * gw + x0, y * gw + x1);
                for q in o..=e {
                    f[q] = (tmp[q - gw] + 2.0 * tmp[q] + tmp[q + gw]) * 0.25;
                }
            }
        }
    }

    /// Closed curves around `f < iso`, each as flat `[x, y, x, y, ...]`, smoothed `passes` times.
    pub fn trace(&mut self, which: Which, iso: f64, passes: usize, bx: Option<[usize; 4]>) -> Vec<Vec<f64>> {
        let d = self.grid.d;
        let (gw, gh, gx, gy, gs) = (d.gw, d.gh, d.gx, d.gy, d.gs);
        let n = gw * gh;
        let g = &mut self.grid;
        let f: &[f32] = match which {
            Which::Sum => &g.sum,
            Which::Part(p) => &g.field[p as usize],
        };
        let link = &mut g.link;
        link[..n * 2].fill(-1);
        let [x0, y0, x1, y1] = bx.unwrap_or([0, 0, gw - 1, gh - 1]);
        let iso32 = iso as f32;
        for y in y0..y1 {
            for q in y * gw + x0..y * gw + x1 {
                let m = (f[q] < iso32) as u8 | ((f[q + 1] < iso32) as u8) << 1 | ((f[q + gw + 1] < iso32) as u8) << 2 | ((f[q + gw] < iso32) as u8) << 3;
                if m == 0 || m == 15 {
                    continue;
                }
                let (t, r, b, l) = ((q * 2) as i32, ((q + 1) * 2 + 1) as i32, ((q + gw) * 2) as i32, (q * 2 + 1) as i32);
                let (ti, ri, bi, li) = (t as usize, r as usize, b as usize, l as usize);
                match m {
                    1 => link[li] = t,
                    2 => link[ti] = r,
                    3 => link[li] = r,
                    4 => link[ri] = b,
                    6 => link[ti] = b,
                    7 => link[li] = b,
                    8 => link[bi] = l,
                    9 => link[bi] = t,
                    11 => link[bi] = r,
                    12 => link[ri] = l,
                    13 => link[ri] = t,
                    14 => link[ti] = l,
                    5 => {
                        link[li] = t;
                        link[ri] = b;
                    }
                    10 => {
                        link[ti] = r;
                        link[bi] = l;
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        let end = n.min((y1 + 1) * gw) * 2;
        for s in y0 * gw * 2..end {
            if link[s] < 0 {
                continue;
            }
            let mut p: Vec<f64> = Vec::new();
            let mut e = s as i32;
            while e >= 0 && link[e as usize] >= 0 {
                let eu = e as usize;
                let (q, dn) = (eu >> 1, eu & 1);
                let (a, b) = (f[q] as f64, f[if dn == 1 { q + gw } else { q + 1 }] as f64);
                let t = clamp((iso - a) / (b - a), 0.0, 1.0);
                let (x, y) = (q % gw, q / gw);
                p.push(gx + (x as f64 + if dn == 1 { 0.0 } else { t }) * gs);
                p.push(gy + (y as f64 + if dn == 1 { t } else { 0.0 }) * gs);
                let nx = link[eu];
                link[eu] = -1;
                e = nx;
            }
            if p.len() < 12 {
                continue;
            }
            for _ in 0..passes {
                let m = p.len();
                let r: Vec<f64> = (0..m).map(|i| (p[(i + m - 2) % m] + 2.0 * p[i] + p[(i + 2) % m]) / 4.0).collect();
                p = r;
            }
            out.push(p);
        }
        out
    }

    /// Grid cells around one part (`boxOf`).
    pub fn box_of(&self, p: u8) -> [usize; 4] {
        let Dims { gw, gh, gx, gy, gs } = self.grid.d;
        let (mut x0, mut y0, mut x1, mut y1) = (1e9f64, 1e9f64, -1e9f64, -1e9f64);
        for s in &self.sl {
            if s.part == p || (p >= EARL && s.part == SKULL_P) {
                let r = s.rad * 1.5 + 4.0;
                x0 = x0.min(s.cu - r);
                x1 = x1.max(s.cu + r);
                y0 = y0.min(s.cv - r);
                y1 = y1.max(s.cv + r);
            }
        }
        let c = |t: f64| t.max(0.0) as usize;
        [c(((x0 - gx) / gs).floor()), c(((y0 - gy) / gs).floor()), (gw - 1).min(c(((x1 - gx) / gs).ceil())), (gh - 1).min(c(((y1 - gy) / gs).ceil()))]
    }

    pub fn skin(&mut self, px: f64, step: usize, sk: &Skel, pose: &Pose) {
        self.set_grid(px);
        let d = self.grid.d;
        let n = d.gw * d.gh;
        let mut used = [false; 9];
        let chains = self.chains.clone();
        for ch in &chains {
            let mut f = std::mem::take(&mut self.grid.field[ch.part as usize]);
            if !used[ch.part as usize] {
                used[ch.part as usize] = true;
                f[..n].fill(FAR);
            }
            let e = ch.b.max(ch.a + 1);
            let leg = ch.rim == 1 && ch.part != TAIL;
            for k in ch.a..e {
                self.melt(&mut f, k, (k + 1).min(ch.b), step, if leg && k == e - 1 { 2.5 } else { 0.0 }, 0.0);
            }
            self.grid.field[ch.part as usize] = f;
        }
        // sitting or lying: the paws share one smooth base line instead of a row of little bumps
        let floor = pose.root.y;
        let up = sk.up;
        let rest = (1.0 - smooth(sk.pelvis.y - floor, 17.0, 24.0)) * (1.0 - smooth(pose.root.roll.abs(), 0.2, 0.6));
        if rest > 0.02 {
            let feet: Vec<(usize, f64)> = chains.iter().filter(|c| c.rim == 1 && c.part != TAIL).map(|c| (c.b, (self.sl[c.b].wy - floor - 5.0).max(0.0))).collect();
            let mut body = std::mem::take(&mut self.grid.field[BODY as usize]);
            for a in 0..4 {
                for b in a + 1..4 {
                    self.melt(&mut body, feet[a].0, feet[b].0, step, 0.0, 14.0 * (1.0 - rest) + 1.2 * feet[a].1.max(feet[b].1));
                }
                if a < 2 && up > 0.05 {
                    self.melt(&mut body, sk.chest_at, feet[a].0, step, 0.0, 14.0 * (1.0 - rest * up) + 1.2 * feet[a].1);
                }
            }
            self.grid.field[BODY as usize] = body;
        }
        let kl = 0.5 + 4.5 * (1.0 - rest);
        let times = |sigma: f64| js_round(2.0 * sigma * sigma / (d.gs * d.gs)) as i64;
        let mut tmp = std::mem::take(&mut self.grid.tmp);
        for p in 1..=4usize {
            if used[p] {
                let bx = self.box_of(p as u8);
                Self::soften(d, &mut self.grid.field[p], &mut tmp, times(1.1), Some(bx));
            }
        }
        let g = &mut self.grid;
        {
            let fl = &g.field;
            simd::join(&mut g.sum[..n], [&fl[0], &fl[1], &fl[2], &fl[3], &fl[4], &fl[5], &fl[6], &fl[7], &fl[8]], kl as f32);
        }
        // round off every remaining corner, except the tips of the ears
        g.sharp[..n].copy_from_slice(&g.sum[..n]);
        Self::soften(d, &mut g.sum, &mut tmp, times(1.7), None);
        let (tl, tr) = (project(sk.ear_l.tip), project(sk.ear_r.tip));
        // only the cells within 12 of a tip keep some of the sharp field
        let around = |t: P2| -> [usize; 4] {
            let c = |v: f64, hi: usize| v.max(0.0).min(hi as f64) as usize;
            [c(((t.x - 12.0 - d.gx) / d.gs).floor(), d.gw - 1), c(((t.y - 12.0 - d.gy) / d.gs).floor(), d.gh - 1), c(((t.x + 12.0 - d.gx) / d.gs).ceil(), d.gw - 1), c(((t.y + 12.0 - d.gy) / d.gs).ceil(), d.gh - 1)]
        };
        let (bl, br) = (around(tl), around(tr));
        for (i, b) in [bl, br].iter().enumerate() {
            for y in b[1]..=b[3] {
                for x in b[0]..=b[2] {
                    // a cell in both boxes is done with the first
                    if i == 1 && (bl[0]..=bl[2]).contains(&x) && (bl[1]..=bl[3]).contains(&y) {
                        continue;
                    }
                    let q = y * d.gw + x;
                    let (u, vv) = (d.gx + x as f64 * d.gs, d.gy + y as f64 * d.gs);
                    let (a, b2) = ((u - tl.x) * (u - tl.x) + (vv - tl.y) * (vv - tl.y), (u - tr.x) * (u - tr.x) + (vv - tr.y) * (vv - tr.y));
                    let dd = if a < b2 { a } else { b2 };
                    if dd < 144.0 {
                        g.sum[q] = mix(g.sharp[q] as f64, g.sum[q] as f64, smooth(dd.sqrt(), 4.0, 12.0)) as f32;
                    }
                }
            }
        }
        simd::add_tail(&mut g.sum[..n], &g.field[5][..n]);
        Self::soften(d, &mut g.sum, &mut tmp, 1, None);
        g.tmp = tmp;
    }
}

/// Which grid `trace` reads: the melted outline field or one part's own field.
#[derive(Clone, Copy)]
pub enum Which {
    Sum,
    Part(u8),
}

/// `curves`: the traced loops as one path of quadratic curves through their midpoints.
pub fn curves(cx: &mut Cx, loops: &[Vec<f64>]) {
    cx.begin_path();
    for p in loops {
        let m = p.len();
        cx.move_to((p[m - 2] + p[0]) / 2.0, (p[m - 1] + p[1]) / 2.0);
        let mut i = 0;
        while i < m {
            let k = (i + 2) % m;
            cx.quad_to(p[i], p[i + 1], (p[i] + p[k]) / 2.0, (p[i + 1] + p[k + 1]) / 2.0);
            i += 2;
        }
        cx.close_path();
    }
}
