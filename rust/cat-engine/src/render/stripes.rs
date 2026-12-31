//! Stripes (`rig.js:889-984`): bands laid round the body in space and seen from the camera. `band` is also the collar.

use super::canvas::Cx;
use super::coat::Coat;
use super::math::*;
use super::skeleton::*;
use super::volumes::*;
use crate::contract::Pose;

/// One point of a band: the fur point, its outward normal, the direction the band is wide in.
#[derive(Clone, Copy)]
pub struct Seg {
    pub p: V,
    pub n: V,
    pub t: V,
}

#[derive(Clone, Copy)]
struct Look {
    k: f64,
    s: Seg,
    q: P2,
    /// 0 = in sight, 1 = round the edge, 2 = something in front.
    no: u8,
}

impl Rig {
    /// A band along `at(k)`, k = -1..1, `n` steps; `half` its half width, `tol` the depth tolerance, `taper` pointed ends.
    pub fn band(&self, cx: &mut Cx, at: &dyn Fn(f64) -> Seg, half: f64, n: usize, tol: f64, taper: bool) {
        let look = |k: f64| -> Look {
            let s = at(k);
            let q = project(s.p);
            let no = if s.n.y * SE + s.n.z * CE < -0.12 {
                1
            } else if self.depth_at(q.x, q.y, 0) > q.depth + tol {
                2
            } else {
                0
            };
            Look { k, s, q, no }
        };
        // returns the last visible look, whether it moved, and whether the hidden end is hidden behind something
        let edge = |seen: Look, hid: Look| -> (Look, bool, bool) {
            let (mut a, mut b, mut moved) = (seen, hid, false);
            for _ in 0..4 {
                let c = look((a.k + b.k) / 2.0);
                if c.no != 0 {
                    b = c;
                } else {
                    a = c;
                    moved = true;
                }
            }
            (a, moved, b.no == 2)
        };
        let mut run: Vec<Look> = Vec::new();
        let mut cut_a = false;
        let mut flush = |cx: &mut Cx, run: &mut Vec<Look>, cut_a: bool, cut_b: bool| {
            let m = run.len();
            if m < 2 {
                run.clear();
                return;
            }
            let mut len = vec![0.0f64];
            for i in 1..m {
                len.push(len[i - 1] + (run[i].q.x - run[i - 1].q.x).hypot(run[i].q.y - run[i - 1].q.y));
            }
            let all = len[m - 1];
            let (small, fade) = (smooth(all, half * 1.4, half * 4.0), half * 4.0);
            if small > 0.05 {
                let (mut aa, mut bb) = (Vec::with_capacity(m), Vec::with_capacity(m));
                for (i, r) in run.iter().enumerate() {
                    let mut h = half * small * if taper { (1.0 - r.k * r.k).max(0.0).powf(0.6) } else { 1.0 };
                    if taper && cut_a {
                        h *= (len[i] / fade).min(1.0).sqrt();
                    }
                    if taper && cut_b {
                        h *= ((all - len[i]) / fade).min(1.0).sqrt();
                    }
                    aa.push(project(add(r.s.p, r.s.t, h)));
                    bb.push(project(add(r.s.p, r.s.t, -h)));
                }
                let side = |cx: &mut Cx, l: &[P2]| {
                    for i in 1..m {
                        cx.quad_to(l[i - 1].x, l[i - 1].y, (l[i - 1].x + l[i].x) / 2.0, (l[i - 1].y + l[i].y) / 2.0);
                    }
                    cx.line_to(l[m - 1].x, l[m - 1].y);
                };
                cx.move_to(aa[0].x, aa[0].y);
                side(cx, &aa);
                bb.reverse();
                cx.line_to(bb[0].x, bb[0].y);
                side(cx, &bb);
                cx.close_path();
            }
            run.clear();
        };
        let mut last: Option<Look> = None;
        for i in 0..=n {
            let c = look(i as f64 / n as f64 * 2.0 - 1.0);
            if c.no == 0 {
                match last {
                    Some(l) if l.no != 0 => {
                        let (p, moved, cut) = edge(c, l);
                        cut_a = cut;
                        if moved {
                            run.push(p);
                        }
                    }
                    None => cut_a = false,
                    _ => {}
                }
                run.push(c);
            } else if let Some(l) = last.filter(|l| l.no == 0) {
                let (p, moved, cut) = edge(l, c);
                if moved {
                    run.push(p);
                }
                flush(cx, &mut run, cut_a, cut);
            }
            last = Some(c);
        }
        flush(cx, &mut run, cut_a, false);
    }
}

/// A band round a tube: centre `c`, axis `t`, radius `r`; from direction `mid`, `span` radians to either side.
fn ring(c: V, t: V, mid: V, r: f64, span: f64) -> impl Fn(f64) -> Seg {
    let e1 = nrm(add(mid, t, -dot(mid, t)), v(0.0, 1.0, 0.0));
    let e2 = cross(t, e1);
    move |k: f64| {
        let a = k * span;
        let d = add(v(e1.x * a.cos(), e1.y * a.cos(), e1.z * a.cos()), e2, a.sin());
        Seg { p: add(c, d, r), n: d, t }
    }
}
pub fn ring_seg(c: V, t: V, mid: V, r: f64, span: f64) -> impl Fn(f64) -> Seg {
    ring(c, t, mid, r, span)
}
fn along(a: V, b: V, c: V, t: f64) -> V {
    nrm(sub(bez(a, b, c, (t + 0.05).min(1.0)), bez(a, b, c, (t - 0.05).max(0.0))), v(0.0, 0.0, 1.0))
}

impl Rig {
    pub fn draw_stripes(&self, cx: &mut Cx, sk: &Skel, pose: &Pose, hi: bool, coat: &Coat) {
        let Some(stripe) = coat.stripe else { return };
        let n = if hi { 28 } else { 16 };
        let f = sk.f;
        cx.begin_path();
        // back
        let up = sk.up;
        let fat = clamp((28.0 / sk.sl.max(8.0)).powf(0.25), 0.93, 1.13);
        let (r0, r1, r2) = (mix(14.8, 19.0, up) * fat, mix(14.4, 19.0, up) * fat, mix(14.6, 16.4, up) * fat);
        for (t, span, w) in [(-0.02, 1.5, 1.9), (0.24, 1.95, 2.1), (0.49, 1.5, 2.1), (0.74, 1.95, 2.1), (0.98, 1.45, 1.9)] {
            let c = bez(sk.pelvis, sk.mid, sk.chest, t);
            let r = (1.0 - t) * (1.0 - t) * r0 + 2.0 * t * (1.0 - t) * r1 + t * t * r2;
            let at = ring(c, along(sk.pelvis, sk.mid, sk.chest, clamp(t, 0.0, 1.0)), sk.back, r, span);
            self.band(cx, &at, w, n, 4.0, true);
        }
        // legs: across the outside
        for l in &sk.legs {
            let top = lerp_v(l.hip, if l.front { sk.chest } else { sk.pelvis }, 0.22);
            let out = f.dir(v(l.side, 0.0, 0.35));
            let ctl = v(l.knee.x * 1.7 - (l.hip.x + l.paw.x) * 0.35, l.knee.y * 1.7 - (l.hip.y + l.paw.y) * 0.35, l.knee.z * 1.7 - (l.hip.z + l.paw.z) * 0.35);
            let a = if l.front { 7.4 } else { mix(8.6, 12.0, up) };
            let b = if l.front { 6.4 } else { mix(7.2, 9.5, up) };
            for t in [0.56, 0.86] {
                let r = (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * b + t * t * 5.1;
                self.band(cx, &ring(bez(top, ctl, l.paw, t), along(top, ctl, l.paw, t), out, r, 1.35), 1.35, 10, 2.5, true);
            }
        }
        // tail: whole rings, and a dark tip
        let (tl, tn) = (&sk.tail, TAIL_N);
        for i in [2.5, 4.7, 6.9, 9.1] {
            let j = (i as f64).floor() as usize;
            let c = lerp_v(tl[j], tl[j + 1], i - j as f64);
            let t = nrm(sub(tl[j + 1], tl[j]), v(0.0, 1.0, 0.0));
            self.band(cx, &ring(c, t, v(0.0, SE, CE), tail_r(coat, i), 1.75), 1.25, 10, 2.0, false);
        }
        cx.fill(stripe);
        {
            let q = project(tl[tn]);
            if self.depth_at(q.x, q.y, 1 << TAIL) < q.depth + 1.0 {
                cx.begin_path();
                for i in [10.9f64, 11.4, 12.0] {
                    let j = (tn - 1).min(i.floor() as usize);
                    let p = project(lerp_v(tl[j], tl[j + 1], i - j as f64));
                    cx.move_to(p.x + 3.2, p.y);
                    cx.arc(p.x, p.y, tail_r(coat, i) + 0.9, 0.0, TAU);
                }
                cx.fill(stripe);
            }
        }
        // head: l = sideways angle, e = angle over the crown from the nose (0) to the nape (PI)
        let ax = [nrm0(sk.axes[0]), nrm0(sk.axes[1]), nrm0(sk.axes[2])];
        let s = SKULL;
        let skull = |l: f64, e: f64| -> (V, V) {
            let (x, y, z) = (s[0] * l.sin(), s[1] * l.cos() * e.sin(), s[2] * l.cos() * e.cos());
            let (nx, ny, nz) = (x / (s[0] * s[0]), y / (s[1] * s[1]), z / (s[2] * s[2]));
            (sk.hp(x, y, z), nrm0(add(add(v(ax[0].x * nx, ax[0].y * nx, ax[0].z * nx), ax[1], ny), ax[2], nz)))
        };
        let line = |cx: &mut Cx, l0: f64, e0: f64, l1: f64, e1: f64, w: f64, m: usize| {
            let at = |k: f64| -> Seg {
                let u = (k + 1.0) / 2.0;
                let (a, an) = skull(mix(l0, l1, u), mix(e0, e1, u));
                let (b, _) = skull(mix(l0, l1, u + 0.03), mix(e0, e1, u + 0.03));
                Seg { p: a, n: an, t: nrm0(cross(sub(b, a), an)) }
            };
            self.band(cx, &at, w, m, 1.2, true);
        };
        let brow = 1.0 - clamp(pose.spinner.alpha, 0.0, 1.0);
        let base = cx.alpha;
        cx.begin_path();
        for sd in [1.0, -1.0] {
            line(cx, sd * 0.98, 0.02, sd * 1.5, -0.25, 1.25, 8);
            line(cx, sd * 0.94, -0.42, sd * 1.42, -0.95, 1.2, 8);
            line(cx, sd * 0.36, 1.85, sd * 0.42, 2.75, 1.5, 10);
        }
        line(cx, 0.0, 1.75, 0.0, 2.95, 1.7, 12);
        cx.fill(stripe);
        if brow > 0.01 {
            cx.alpha = base * brow;
            cx.begin_path();
            line(cx, 0.0, 0.62, 0.0, 1.6, 1.7, 12);
            for sd in [1.0, -1.0] {
                line(cx, sd * 0.27, 0.68, sd * 0.3, 1.5, 1.5, 12);
            }
            cx.fill(stripe);
            cx.alpha = base;
        }
    }
}
