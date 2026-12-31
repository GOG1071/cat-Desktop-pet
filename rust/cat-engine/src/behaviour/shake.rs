//! Port of `Shake` in `www/engine/controller.js`: the shake recogniser (CSS px, ms).

const STRAIGHT: f64 = 1.27;

#[derive(Debug, Clone)]
pub struct Stroke {
    pub len: f64,
    pub dur: f64,
    pub path: f64,
    pub ux: f64,
    pub uy: f64,
    pub t0: f64,
    pub t: f64,
    pub mx: f64,
    pub my: f64,
}
#[derive(Debug, Clone)]
struct Last {
    x: f64,
    y: f64,
}
#[derive(Debug, Clone)]
struct K {
    px: f64,
    py: f64,
    pt: f64,
    ex: f64,
    ey: f64,
    et: f64,
    path: f64,
    path_e: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Hard,
    Soft,
}
#[derive(Debug, Clone, Copy)]
pub struct Read {
    pub kind: Option<Kind>,
    pub n: usize,
    pub x: f64,
    pub y: f64,
    pub len: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Shake {
    s: Vec<Stroke>,
    l: Option<Last>,
    k: Option<K>,
}

fn sum(a: &[&Stroke], f: impl Fn(&Stroke) -> f64) -> f64 {
    a.iter().fold(0.0, |n, s| n + f(s))
}
fn evenness(a: &[&Stroke]) -> f64 {
    let mn = a.iter().map(|s| s.len).fold(f64::INFINITY, f64::min);
    let mx = a.iter().map(|s| s.len).fold(f64::NEG_INFINITY, f64::max);
    mn / mx
}

impl Shake {
    pub fn reset(&mut self) {
        self.s.clear();
        self.l = None;
        self.k = None;
    }

    pub fn add(&mut self, x: f64, y: f64, t: f64) -> bool {
        let Some(l) = self.l.clone() else {
            self.l = Some(Last { x, y });
            self.k = Some(K { px: x, py: y, pt: t, ex: x, ey: y, et: t, path: 0.0, path_e: 0.0 });
            return false;
        };
        let d = (x - l.x).hypot(y - l.y);
        let k = self.k.as_mut().expect("shake k");
        if d < 2.5 {
            if (k.ex - k.px).hypot(k.ey - k.py) < 4.0 {
                k.pt = t;
            }
            return false;
        }
        self.l = Some(Last { x, y });
        k.path += d;
        let (cx, cy) = (k.ex - k.px, k.ey - k.py);
        let len = cx.hypot(cy);
        if len < 4.0 {
            k.ex = x;
            k.ey = y;
            k.et = t;
            k.path_e = k.path;
            return false;
        }
        let pr = ((x - k.ex) * cx + (y - k.ey) * cy) / len;
        if pr >= 0.0 {
            k.ex = x;
            k.ey = y;
            k.et = t;
            k.path_e = k.path;
            return false;
        }
        if -pr < 5.0f64.max(0.1 * len) {
            return false;
        }
        self.s.push(Stroke {
            len,
            dur: 0.004f64.max((k.et - k.pt) / 1000.0),
            path: k.path_e,
            ux: cx / len,
            uy: cy / len,
            t0: k.pt,
            t: k.et,
            mx: (k.ex + k.px) / 2.0,
            my: (k.ey + k.py) / 2.0,
        });
        if self.s.len() > 24 {
            self.s.remove(0);
        }
        let h = (x - k.ex).hypot(y - k.ey);
        *k = K { px: k.ex, py: k.ey, pt: k.et, ex: x, ey: y, et: t, path: h, path_e: h };
        true
    }

    /// Unbroken run of straight back-and-forth strokes, newest first.
    fn chain(&self, len_min: f64, dur_max: f64) -> Vec<&Stroke> {
        let mut out: Vec<&Stroke> = Vec::new();
        for s in self.s.iter().rev() {
            if s.len < len_min || s.dur > dur_max || s.path / s.len > STRAIGHT + (if s.len < 32.0 { 4.5 } else { 1.5 }) / s.len {
                break;
            }
            if let Some(q) = out.last() {
                if s.ux * q.ux + s.uy * q.uy > -0.78 || q.t0 - s.t > 60.0 {
                    break;
                }
            }
            out.push(s);
        }
        out
    }

    pub fn read(&self, t: f64) -> Read {
        // TUNE.hard: strokes 4, within 1.0, len 55, speed 1100, each 420, even 0.25
        // TUNE.soft: strokes 3, min 0.45, within 2.6, lenMin 7, lenMax 200, durMin 0.06, dur 0.36, speedMin 40, speed 1100, even 0.3, grow 1.5
        let c = self.chain(7.0, 0.6);
        let k = self.k.as_ref().expect("shake k");
        let live: Vec<&Stroke> = if !c.is_empty() && t - c[0].t < 420.0 { c } else { Vec::new() };
        let mut r = Read { kind: None, n: live.len(), x: 0.0, y: 0.0, len: 0.0 };
        if live.is_empty() {
            return r;
        }
        let two = &live[..live.len().min(2)];
        for s in two {
            r.x += s.mx / two.len() as f64;
            r.y += s.my / two.len() as f64;
            r.len = r.len.max(s.len);
        }
        if live.len() >= 4 {
            let a = &live[..4];
            let (len, dur) = (sum(a, |s| s.len), sum(a, |s| s.dur));
            if dur <= 1.0 && len / a.len() as f64 >= 55.0 && len / dur >= 1100.0 && a.iter().all(|s| s.len / s.dur >= 420.0) && evenness(a) >= 0.25 {
                r.kind = Some(Kind::Hard);
                return r;
            }
        }
        let a: Vec<&Stroke> = live.iter().copied().filter(|s| t - s.t0 < 2.6 * 1000.0 && s.len <= 200.0 && s.dur >= 0.06).collect();
        if a.len() >= 3 && std::ptr::eq(a[a.len() - 1], live[a.len() - 1]) {
            let (len, dur, n) = (sum(&a, |s| s.len), sum(&a, |s| s.dur), a.len());
            let sp = |b: &[&Stroke]| sum(b, |s| s.len) / sum(b, |s| s.dur);
            let last = &a[..3];
            let drift = (last[0].mx - last[last.len() - 1].mx).hypot(last[0].my - last[last.len() - 1].my);
            let now = 0.03f64.max((k.et - k.pt) / 1000.0);
            let cur = (k.ex - k.px).hypot(k.ey - k.py);
            let growing = sp(&a[..2]) > 1.5 * sp(&a[2..]) || (cur > 0.6 * a[0].len && cur / now > 1.5 * 1.25 * len / dur);
            if (t - a[n - 1].t0) / 1000.0 >= 0.45
                && dur / n as f64 <= 0.36
                && len / dur >= 40.0
                && len / dur < 1100.0
                && sp(&a[..2]) < 1100.0
                && evenness(last) >= 0.3
                && drift < 1.1 * len / n as f64
                && !growing
            {
                r.kind = Some(Kind::Soft);
            }
        }
        r
    }
}
