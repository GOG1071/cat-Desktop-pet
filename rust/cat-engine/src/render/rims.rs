//! Rim lines (`drawRims`, `rig.js:846-887`): a thin grey line along the edge of a limb that has another part of the cat some
//! way behind it, traced from the limb's own smooth edge; its width follows the depth gap.

use super::canvas::Cx;
use super::coat::Coat;
use super::field::{js_round, Which};
use super::math::*;
use super::skeleton::Skel;
use super::volumes::*;

fn run_pass(r: &mut Vec<f32>, span: usize, pick: fn(f32, f32) -> f32) {
    let m = r.len();
    let o: Vec<f32> = (0..m)
        .map(|i| {
            let mut z = r[i];
            for k in 0..=2 * span {
                z = pick(z, r[(i + k + m - span) % m]);
            }
            z
        })
        .collect();
    *r = o;
}

impl Rig {
    pub fn draw_rims(&mut self, cx: &mut Cx, px: f64, sk: &Skel, coat: &Coat) {
        let base = (0.85f64).max(1.0 / px);
        cx.begin_path();
        let chains = self.chains.clone();
        for ch in &chains {
            if ch.rim == 0 {
                continue;
            }
            let t = ch.rim;
            let me = 1u32 << ch.part;
            let skip = if t == 1 { me } else if t == 2 { me | 1 << EARL | 1 << EARR } else { me | 1 << SKULL_P };
            let (g0, g1) = (if t == 3 { 5.0 } else if t == 2 { 0.8 } else { 0.6 }, if t == 3 { 14.0 } else if t == 2 { 5.0 } else { 3.6 });
            let tip = if t == 3 { Some(project(if ch.part == EARL { sk.ear_l.tip } else { sk.ear_r.tip })) } else { None };
            let bx = self.box_of(ch.part);
            let loops = self.trace(Which::Part(ch.part), 0.0, 3, Some(bx));
            let d = self.grid.d;
            for p in loops {
                let m = p.len() / 2;
                let mut r = vec![0f32; m];
                let (mut nx, mut ny) = (vec![0f32; m], vec![0f32; m]);
                let mut any = false;
                for i in 0..m {
                    let (a, b) = ((i + m - 2) % m, (i + 2) % m);
                    let (dx, dy) = (p[b * 2] - p[a * 2], p[b * 2 + 1] - p[a * 2 + 1]);
                    let l = match dx.hypot(dy) {
                        l if l == 0.0 => 1.0,
                        l => l,
                    };
                    nx[i] = (dy / l) as f32;
                    ny[i] = (-dx / l) as f32;
                    let (u, v) = (p[i * 2], p[i * 2 + 1]);
                    // `deep` at or below 0.8 zeroes the whole product (`smooth(deep, 0.8, 2.6)` is exactly 0), so the
                    // slice and depth sums below are skipped for the points on or near the silhouette
                    let gi = |t: f64, hi: usize| clamp(js_round(t), 0.0, hi as f64 - 1.0) as usize;
                    let deep = -(self.grid.sum[gi((v - d.gy) / d.gs, d.gh) * d.gw + gi((u - d.gx) / d.gs, d.gw)] as f64);
                    if deep <= 0.8 {
                        continue;
                    }
                    let (mut w, mut ws) = (0.0, 0.0);
                    for k in ch.a..=ch.b {
                        let s = &self.sl[k];
                        let (x, y) = (u - s.cu, v - s.cv);
                        let z = (x * x + y * y).sqrt() - s.rad;
                        if z > 12.0 {
                            continue;
                        }
                        let g = if z > 0.0 { (-z / 1.5).exp() } else { 1.0 };
                        w += g * (s.cw + s.gu * x + s.gv * y);
                        ws += g;
                    }
                    if ws < 1e-9 {
                        continue;
                    }
                    w /= ws;
                    let dd = self.depth_at(u + nx[i] as f64 * 0.6, v + ny[i] as f64 * 0.6, skip);
                    if dd > -1e8 && dd < w + 0.4 {
                        let tipk = match tip {
                            Some(t) => 1.0 - smooth((u - t.x).hypot(v - t.y), 7.0, 15.0),
                            None => 1.0,
                        };
                        r[i] = (smooth(w - dd, g0, g1) * smooth(deep, 0.8, 2.6) * tipk) as f32;
                        if r[i] > 0.0 {
                            any = true;
                        }
                    }
                }
                if !any {
                    continue;
                }
                let span = ((2.6 / d.gs).round() as usize).max(1);
                run_pass(&mut r, span, f32::max);
                run_pass(&mut r, span, f32::min);
                run_pass(&mut r, span, f32::min);
                run_pass(&mut r, span, f32::max);
                for _ in 0..2 {
                    let o: Vec<f32> = (0..m)
                        .map(|i| {
                            let mut c = 0.0f32;
                            for k in 0..=2 * span {
                                c += r[(i + k + m - span) % m];
                            }
                            c / (2 * span + 1) as f32
                        })
                        .collect();
                    r = o;
                }
                let mut s = 0;
                while s < m && r[s] > 0.04 {
                    s += 1;
                }
                if s == m {
                    s = 0;
                }
                let mut i = 0;
                while i < m {
                    if r[(s + i) % m] <= 0.04 {
                        i += 1;
                        continue;
                    }
                    let (mut e, mut len_, mut top) = (i, 0.0f64, 0.0f32);
                    while e < m && r[(s + e) % m] > 0.04 {
                        let (a, b) = ((s + e) % m, (s + e + 1) % m);
                        len_ += (p[b * 2] - p[a * 2]).hypot(p[b * 2 + 1] - p[a * 2 + 1]);
                        top = top.max(r[a]);
                        e += 1;
                    }
                    if len_ > 9.0 && top > 0.45 {
                        for k in i..e {
                            let a = (s + k) % m;
                            if k == i {
                                cx.move_to(p[a * 2], p[a * 2 + 1]);
                            } else {
                                cx.line_to(p[a * 2], p[a * 2 + 1]);
                            }
                        }
                        for k in (i..e).rev() {
                            let a = (s + k) % m;
                            let q = r[a] as f64 * base;
                            cx.line_to(p[a * 2] - nx[a] as f64 * q, p[a * 2 + 1] - ny[a] as f64 * q);
                        }
                        cx.close_path();
                    }
                    i = e;
                }
            }
        }
        cx.fill(coat.rim);
    }
}
