//! Floor shadow: `drawShadow`, `rig.js:671-706`. Soft layers of eroded footprints, in the floor plane squashed by the camera.

use super::canvas::Cx;
use super::coat::Col;
use super::math::*;
use super::volumes::*;
use crate::contract::Pose;

impl Rig {
    pub fn draw_shadow(&mut self, cx: &mut Cx, pose: &Pose, hi: bool) {
        let al = clamp(pose.shadow.alpha, 0.0, 1.0) * 0.16;
        if al <= 0.002 {
            return;
        }
        let sc = pose.shadow.scale;
        let l_n = if hi { 11usize } else { 8 };
        let (ox, oz, st) = (pose.root.x, pose.root.z, 4usize);
        cx.save();
        cx.scale(1.0, SE);
        for (i, s) in self.sl.iter().enumerate() {
            let o = i * NDIR;
            let (x, y) = (ox + (s.fx - ox) * sc, oz + (s.fz - oz) * sc);
            let (a, b, d) = (s.fxx * sc * sc, s.fxz * sc * sc, s.fzz * sc * sc);
            for j in (0..NDIR).step_by(st) {
                let (c, sn) = (self.cs[j], self.sn[j]);
                let (pu, pv) = (a * c + b * sn, b * c + d * sn);
                let h = (pu * c + pv * sn).sqrt();
                self.hu[o + j] = x + pu / h;
                self.hv[o + j] = y + pv / h;
                self.hh[o + j] = x * c + y * sn + h;
                self.hx[o + j] = h * 0.95;
            }
        }
        // `'rgba(0,0,0,' + a.toFixed(5) + ')'`: the canvas keeps 8 bits of alpha
        let a1 = ((1.0 - (1.0 - al).powf(1.0 / l_n as f64)) * 1e5).round() / 1e5;
        let col = Col::rgba(0, 0, 0, (a1 * 255.0).round() as u8);
        for l in 0..l_n {
            let g0 = mix(-4.5, 4.5, l as f64 / (l_n - 1) as f64);
            cx.begin_path();
            for ch in &self.chains {
                let jump = if ch.part >= EARL && ch.b > ch.a {
                    ch.b - ch.a
                } else if ch.a == ch.b {
                    1
                } else if ch.part == TAIL {
                    2
                } else {
                    1
                };
                let e = ch.b.max(ch.a + 1);
                let mut k = ch.a;
                while k < e {
                    let k2 = (k + jump).min(ch.b);
                    let (o1, o2) = (k * NDIR, k2 * NDIR);
                    let g1 = g0 * (0.55 + self.sl[k].wy.max(0.0) / 38.0);
                    let g2 = g0 * (0.55 + self.sl[k2].wy.max(0.0) / 38.0);
                    if g1 < -self.sl[k].fmn && g2 < -self.sl[k2].fmn {
                        k += jump;
                        continue;
                    }
                    for j in (0..NDIR).step_by(st) {
                        let (c, sn) = (self.cs[j], self.sn[j]);
                        let (h1, h2) = (self.hh[o1 + j], self.hh[o2 + j]);
                        let (q1, q2) = (g1.max(-self.hx[o1 + j]), g2.max(-self.hx[o2 + j]));
                        let f = h1 + q1 >= h2 + q2;
                        let (o, q) = (if f { o1 } else { o2 } + j, if f { q1 } else { q2 });
                        let (px, py) = (self.hu[o] + c * q, self.hv[o] + sn * q);
                        if j != 0 {
                            cx.line_to(px, py);
                        } else {
                            cx.move_to(px, py);
                        }
                    }
                    cx.close_path();
                    k += jump;
                }
            }
            cx.fill(col);
        }
        cx.restore();
    }
}
