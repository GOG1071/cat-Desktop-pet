//! Compose and damage: the channel order in shm bytes, a 3-buffer rotation against a full redraw, and the skip path.
#![cfg(target_os = "linux")]

use cat_engine::Rect;
use overlay_native::compose::*;
use tiny_skia::{Paint, PixmapMut, Transform};

type Draw<'a> = &'a mut dyn FnMut(&mut PixmapMut, (f64, f64), f64);

#[test]
fn orange_reads_b_g_r_a_in_argb8888_and_r_g_b_a_in_abgr8888() {
    let mut src = vec![0u8; 2 * 2 * 4];
    {
        let mut pm = PixmapMut::from_bytes(&mut src, 2, 2).unwrap();
        let mut p = Paint::default();
        p.set_color_rgba8(255, 128, 0, 255);
        pm.fill_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, 2.0, 2.0).unwrap(), &p, Transform::identity(), None);
    }
    assert_eq!(&src[..4], &[255, 128, 0, 255], "tiny-skia stores R,G,B,A");
    let mut dst = vec![0u8; 8 * 4 * 4];
    blit(&src, 2, 2, &mut dst, 8 * 4, 3, 1, PixFmt::Argb8888);
    assert_eq!(&dst[(8 + 3) * 4..][..4], &[0, 128, 255, 255], "ARGB8888 little endian is B,G,R,A in memory");
    assert_eq!(&dst[..4], &[0, 0, 0, 0], "outside the blit stays untouched");
    blit(&src, 2, 2, &mut dst, 8 * 4, 3, 1, PixFmt::Abgr8888);
    assert_eq!(&dst[(8 + 3) * 4..][..4], &[255, 128, 0, 255], "ABGR8888 little endian is R,G,B,A: a plain copy");
}

#[test]
fn format_choice_prefers_abgr() {
    use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format as F;
    assert_eq!(pick_format(&[F::Argb8888, F::Abgr8888]), Some(PixFmt::Abgr8888));
    assert_eq!(pick_format(&[F::Xrgb8888, F::Argb8888]), Some(PixFmt::Argb8888));
    assert_eq!(pick_format(&[F::Xrgb8888]), None);
}

#[test]
fn damage_rects_round_outward_clip_and_merge() {
    let r = Rect { x0: 10.2, y0: 5.5, x1: 20.1, y1: 9.0 };
    assert_eq!(to_pixels(&r, 2.0, 100, 100), Some(IRect { x0: 20, y0: 11, x1: 41, y1: 18 }));
    assert_eq!(to_pixels(&Rect { x0: -50.0, y0: -50.0, x1: 5.0, y1: 5.0 }, 1.0, 100, 100), Some(IRect { x0: 0, y0: 0, x1: 5, y1: 5 }));
    assert_eq!(to_pixels(&Rect { x0: 200.0, y0: 0.0, x1: 300.0, y1: 5.0 }, 1.0, 100, 100), None);
    let a = IRect { x0: 0, y0: 0, x1: 10, y1: 10 };
    let b = IRect { x0: 5, y0: 5, x1: 20, y1: 12 };
    let c = IRect { x0: 50, y0: 50, x1: 60, y1: 60 };
    let m = merge(vec![a, b, c]);
    assert_eq!(m.len(), 2);
    assert!(m.contains(&IRect { x0: 0, y0: 0, x1: 20, y1: 12 }) && m.contains(&c));
}

// ---- the scene: a few translucent boxes that move every frame, drawn on integer device pixels so a cropped draw is
// byte-identical to the same pixels of a full draw.
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as u32
    }
}

const W: i32 = 96;
const H: i32 = 64;
const SCALE: f64 = 2.0;

#[derive(Clone)]
struct Scene(Vec<(Rect, [u8; 4])>);

impl Scene {
    fn random(rng: &mut Rng) -> Scene {
        Scene((0..4).map(|i| {
            let (x, y) = (rng.next(W as u32 / 2 - 14) as f64, rng.next(H as u32 / 2 - 10) as f64);
            let c = [(40 + 50 * i) as u8, rng.next(255) as u8, 200, 160];
            (Rect { x0: x, y0: y, x1: x + 3.0 + rng.next(10) as f64, y1: y + 3.0 + rng.next(7) as f64 }, c)
        }).collect())
    }
    fn dirty(&self) -> Vec<Rect> {
        self.0.iter().map(|(r, _)| *r).collect()
    }
    fn draw(&self, pm: &mut PixmapMut, origin: (f64, f64), dpr: f64) {
        for (r, c) in &self.0 {
            let mut p = Paint::default();
            p.set_color_rgba8(c[0], c[1], c[2], c[3]);
            let rect = tiny_skia::Rect::from_xywh(((r.x0 - origin.0) * dpr) as f32, ((r.y0 - origin.1) * dpr) as f32, ((r.x1 - r.x0) * dpr) as f32, ((r.y1 - r.y0) * dpr) as f32).unwrap();
            pm.fill_rect(rect, &p, Transform::identity(), None);
        }
    }
}

fn full_redraw(scene: &Scene, fmt: PixFmt) -> Vec<u8> {
    let mut canvas = vec![0u8; (W * H * 4) as usize];
    let mut scratch = Vec::new();
    let mut d = |pm: &mut PixmapMut, o, dpr| scene.draw(pm, o, dpr);
    render_rects(&mut canvas, (W * 4) as usize, fmt, &[IRect::full(W, H)], SCALE, &mut scratch, &mut d as Draw);
    canvas
}

/// Runs `frames` frames of the host's own draw path (frame_damage, ring, pick, render_rects) with a compositor that
/// releases buffers at random. `skip_push` simulates a broken ring (damage not given to other buffers).
fn rotate(seed: u64, frames: usize, release_odds: u32, fmt: PixFmt, skip_push: bool) -> (usize, usize) {
    let mut rng = Rng(seed);
    let mut ring = DamageRing::new(W, H);
    let (mut bufs, mut held): (Vec<Vec<u8>>, Vec<bool>) = (vec![], vec![]);
    let (mut prev, mut shown, mut scratch) = (Vec::new(), None::<usize>, Vec::new());
    let (mut committed, mut skipped) = (0, 0);
    for _ in 0..frames {
        for i in 0..held.len() {
            if held[i] && Some(i) != shown && rng.next(10) < release_odds {
                held[i] = false;
            }
        }
        let idx = match pick(&held, 3) {
            Pick::Skip => {
                skipped += 1;
                continue; // nothing stepped: the scene does not advance, no damage is lost
            }
            Pick::Alloc => {
                bufs.push(vec![0xEE; (W * H * 4) as usize]); // garbage: only damage may make it right
                held.push(false);
                ring.add_buffer();
                bufs.len() - 1
            }
            Pick::Use(i) => i,
        };
        let scene = Scene::random(&mut rng);
        let damage = frame_damage(&scene.dirty(), &mut prev, SCALE, W, H);
        if skip_push {
            ring.push(&damage[..0]);
        } else {
            ring.push(&damage);
        }
        let rects = merge(ring.take(idx));
        let mut d = |pm: &mut PixmapMut, o, dpr| scene.draw(pm, o, dpr);
        render_rects(&mut bufs[idx], (W * 4) as usize, fmt, &rects, SCALE, &mut scratch, &mut d as Draw);
        held[idx] = true;
        shown = Some(idx);
        committed += 1;
        assert!(bufs[idx] == full_redraw(&scene, fmt), "frame {committed}: buffer {idx} differs from a full redraw (seed {seed})");
    }
    (committed, skipped)
}

#[test]
fn three_buffer_rotation_over_50_frames_equals_a_full_redraw() {
    for fmt in [PixFmt::Argb8888, PixFmt::Abgr8888] {
        for seed in [7u64, 99, 12345] {
            let (committed, _) = rotate(seed, 50, 6, fmt, false);
            assert!(committed >= 30, "enough frames were drawn: {committed}");
        }
    }
}

#[test]
fn skip_frame_path_carries_the_damage() {
    // the compositor rarely lets go, so all 3 buffers are often held and frames are skipped
    let (committed, skipped) = rotate(4242, 50, 2, PixFmt::Argb8888, false);
    assert!(skipped > 5 && committed > 5, "exercised both paths: committed {committed}, skipped {skipped}");
    assert_eq!(pick(&[true, true], 3), Pick::Alloc, "a third buffer only when both are held");
    assert_eq!(pick(&[true, true, true], 3), Pick::Skip);
    assert_eq!(pick(&[true, false], 3), Pick::Use(1));
    assert_eq!(pick(&[], 3), Pick::Alloc);
}

#[test]
fn the_test_can_fail_a_ring_that_forgets_damage() {
    let r = std::panic::catch_unwind(|| rotate(7, 50, 6, PixFmt::Argb8888, true));
    assert!(r.is_err(), "a ring that does not hand damage to the other buffers must be caught");
}
