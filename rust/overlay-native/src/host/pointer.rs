//! The pointer: a click or drag on a yarn ball. The input region (`y`) makes the compositor deliver pointer events on the balls
//! to this surface; the main app withholds those presses from its own evdev feed (`input_hook.rs`, `YARN_PRESS`) and expects the
//! overlay to deliver them, as the web page's input shim does (`rust/src/assets.rs`). Here they go to the engine as the same
//! fast messages (`d:`, `m:`, `u:` in desktop px).

use super::state::{log, Host};
use crate::protocol::{pointer_button, pointer_msg, PointerMsg};
use cat_engine::HostCmd;
use smithay_client_toolkit::{
    reexports::client::{protocol::wl_pointer::WlPointer, protocol::wl_seat, Connection, QueueHandle},
    seat::{
        pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec},
        Capability, SeatHandler, SeatState,
    },
    shell::WaylandSurface,
};

impl Host {
    fn send_pointer(&mut self, kind: PointerMsg, btn: u8, local: (f64, f64)) {
        let now = self.now_ms();
        let msg = pointer_msg(kind, btn, local, self.origin);
        self.engine.apply(&HostCmd::Fast(msg), now);
    }

    /// The surface is going away (hop to another output, hidden, remapped): a button still held on it would never be released,
    /// because the main app swallowed that release too. Let go of every held button where the pointer last was.
    pub(super) fn release_held_buttons(&mut self) {
        let pos = self.pointer_pos;
        for btn in std::mem::take(&mut self.held_buttons) {
            self.send_pointer(PointerMsg::Up, btn, pos);
        }
    }
}

impl SeatHandler for Host {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability != Capability::Pointer || self.pointer.is_some() {
            return;
        }
        let cursor_surface = self.compositor.create_surface(qh);
        match self.seat_state.get_pointer_with_theme_and_data(qh, &seat, self.shm.wl_shm(), cursor_surface, ThemeSpec::System, ()) {
            Ok(p) => {
                log("overlay: pointer ready (yarn balls take clicks)");
                self.pointer = Some(p);
            }
            Err(e) => log(&format!("overlay: no pointer, the yarn cannot be clicked: {e}")),
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer {
            self.pointer = None;
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Host {
    fn pointer_frame(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &WlPointer, events: &[PointerEvent]) {
        for e in events {
            if !self.surf.as_ref().is_some_and(|s| s.layer.wl_surface() == &e.surface) {
                continue;
            }
            self.pointer_pos = e.position;
            match e.kind {
                PointerEventKind::Enter { .. } => {
                    // a surface that never sets a cursor leaves whatever the last client had
                    if let Some(Err(err)) = self.pointer.as_ref().map(|p| p.set_cursor(conn, CursorIcon::Default)) {
                        log(&format!("overlay: cannot set the cursor: {err}"));
                    }
                }
                PointerEventKind::Motion { .. } if !self.held_buttons.is_empty() => self.send_pointer(PointerMsg::Move, 0, e.position),
                PointerEventKind::Press { button, .. } => {
                    if let Some(btn) = pointer_button(button) {
                        self.held_buttons.push(btn);
                        self.send_pointer(PointerMsg::Down, btn, e.position);
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    if let Some(btn) = pointer_button(button) {
                        self.held_buttons.retain(|b| *b != btn);
                        self.send_pointer(PointerMsg::Up, btn, e.position);
                    }
                }
                _ => {}
            }
        }
    }
}
