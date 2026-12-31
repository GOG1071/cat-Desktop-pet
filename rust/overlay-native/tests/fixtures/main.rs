//! Fixture client of `accept-host.sh`, built as a test target so no Cargo.toml entry is needed: a `zwlr_virtual_pointer_v1`
//! clicker (swaymsg cannot click in headless Sway: the seat has no pointer device until a virtual one is created).
//! Run: `CATPET_CLICK=x,y,w,h cargo test -p overlay-native --test fixtures -- --exact virtual_click`
//! x,y is the click in layout pixels, w,h the bounding box of the whole output layout. Without CATPET_CLICK the test does nothing.
//! `CATPET_CLICK_SETTLE_MS=n` waits n ms after creating the virtual pointer, so a client watching the seat has its `wl_pointer`
//! (the seat gains the pointer capability only while a pointer device exists) before the first motion.
//! The click probe is `click-probe.sh` (foot with mouse reporting).
#![cfg(target_os = "linux")]

use smithay_client_toolkit::reexports::client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

struct App;
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for App {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(App: ZwlrVirtualPointerManagerV1);
delegate_noop!(App: ZwlrVirtualPointerV1);

const BTN_LEFT: u32 = 0x110;

#[test]
fn virtual_click() {
    let Ok(spec) = std::env::var("CATPET_CLICK") else { return };
    let n: Vec<u32> = spec.split(',').map(|t| t.parse().expect("CATPET_CLICK=x,y,w,h")).collect();
    let [x, y, w, h] = n[..] else { panic!("CATPET_CLICK=x,y,w,h") };
    let conn = Connection::connect_to_env().expect("wayland");
    let (globals, mut queue) = registry_queue_init::<App>(&conn).expect("registry");
    let qh = queue.handle();
    let mgr: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=2, ()).expect("zwlr_virtual_pointer_manager_v1");
    let ptr = mgr.create_virtual_pointer(None, &qh, ());
    queue.roundtrip(&mut App).unwrap();
    if let Some(ms) = std::env::var("CATPET_CLICK_SETTLE_MS").ok().and_then(|v| v.parse::<u64>().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    let mut t = 0u32;
    let mut tick = || {
        t += 20;
        t
    };
    // Sway picks the surface under the pointer only when the pointer moves (not when an input region changes under a
    // pointer that stands still), so arrive from a few pixels away.
    for (px, py) in [(x + 6, y + 6), (x, y)] {
        ptr.motion_absolute(tick(), px, py, w, h);
        ptr.frame();
        queue.roundtrip(&mut App).unwrap();
    }
    ptr.button(tick(), BTN_LEFT, smithay_client_toolkit::reexports::client::protocol::wl_pointer::ButtonState::Pressed);
    ptr.frame();
    ptr.button(tick(), BTN_LEFT, smithay_client_toolkit::reexports::client::protocol::wl_pointer::ButtonState::Released);
    ptr.frame();
    queue.roundtrip(&mut App).unwrap();
    ptr.destroy();
    queue.roundtrip(&mut App).unwrap();
}
