//! A real `World` with the orange coat, composed through the real `render::draw_item` and the ARGB8888 blit: the bytes in
//! the shm buffer are B, G, R, A, and the fur is the golden's orange (plan native-linux-renderer, phase 5, B6).
#![cfg(target_os = "linux")]

use cat_engine::render::draw_item;
use cat_engine::{HostCmd, Item, World};
use overlay_native::compose::{blit, PixFmt};
use std::collections::HashMap;
use tiny_skia::Pixmap;

/// The most common fully opaque pixel (R, G, B) of a premultiplied RGBA buffer: the fur's flat colour.
fn fur(rgba: &[u8]) -> [u8; 3] {
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for p in rgba.chunks_exact(4).filter(|p| p[3] == 255) {
        *counts.entry([p[0], p[1], p[2]]).or_default() += 1;
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c).expect("an opaque fur pixel")
}

#[test]
fn world_orange_fur_reaches_the_buffer_as_b_g_r_a_and_matches_the_golden() {
    let mut w = World::new(1);
    w.apply(&HostCmd::Fast("b:0,0,1920,1080".into()), 1000.0);
    let cfg = serde_json::json!({ "coat": "orange", "scale": 1.0, "sound": false, "yarnEnabled": false, "mode": "roam", "showOutline": false, "showShadow": false });
    w.apply(&HostCmd::Config { silent: true, config: cfg }, 1000.0);
    let mut now = 1000.0;
    let mut out = w.step(1.0 / 60.0, now);
    for _ in 0..30 {
        now += 1000.0 / 60.0;
        out = w.step(1.0 / 60.0, now);
    }
    let item = out.frame.items.iter().find(|i| matches!(i, Item::Cat(..))).expect("the World drew a cat");
    let Item::Cat(_, opts) = item else { unreachable!() };
    assert_eq!(opts.coat, "orange");

    // The golden crop is 300x320 CSS px around the cat's ground point; draw the same box from the World's frame.
    let px = opts.px;
    let (pw, ph) = ((300.0 * px) as u32, (320.0 * px) as u32);
    let mut pm = Pixmap::new(pw, ph).unwrap();
    draw_item(&mut pm.as_mut(), item, (opts.x - 150.0, opts.y - 210.0), px);
    let src = pm.data().to_vec();
    let (r, g, b) = {
        let f = fur(&src);
        (f[0], f[1], f[2])
    };
    assert!(r > g && g > b && r as i32 - b as i32 > 60, "orange fur reads R > G > B, got {r},{g},{b}");

    // The blit puts that pixel into the buffer as B, G, R, A.
    let stride = pw as usize * 4;
    let mut dst = vec![0u8; stride * ph as usize];
    blit(&src, pw as usize, ph as usize, &mut dst, stride, 0, 0, PixFmt::Argb8888);
    let i = src.chunks_exact(4).position(|p| p == [r, g, b, 255]).expect("a fur pixel");
    assert_eq!(&dst[i * 4..i * 4 + 4], &[b, g, r, 255], "ARGB8888 is B, G, R, A in memory");

    // And the fur is the golden's: the JS drew this coat's flat colour within the render tolerance (24 per channel).
    let gold_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../cat-engine/tests/golden/cat/orange_stand_px1_off.png");
    let gold = Pixmap::load_png(&gold_path).expect("orange golden");
    let [gr, gg, gb] = fur(gold.data());
    for (name, ours, theirs) in [("R", r, gr), ("G", g, gg), ("B", b, gb)] {
        assert!(ours.abs_diff(theirs) <= 24, "fur {name}: World {ours} vs golden {theirs}");
    }
}
