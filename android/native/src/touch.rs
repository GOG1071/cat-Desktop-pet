//! Touch mapping (contract A3). Plain data in, plain commands out, so it is testable on the host.

pub const DOWN: i32 = 0;
pub const MOVE: i32 = 1;
pub const UP: i32 = 2;
pub const CANCEL: i32 = 3;
pub const LONG: i32 = 4;
pub const CAT: i32 = 1;
pub const YARN: i32 = 2;
pub const PLAY: i32 = 3;

/// One command for the engine, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// `HostCmd::Fast` string (desktop C1 grammar), e.g. `d:0,10,20,2`.
    Fast(String),
    /// `HostCmd::Action` with a null payload, e.g. `purr`.
    Action(String),
    /// `HostCmd::Config{silent:true}` carrying only `mode` (the follow-mode override and its release).
    Mode(String),
}

/// The finger currently down: what it started on, and whether a LONG already spent the press.
struct Gesture {
    /// A YARN long press already released the left button (`u:0`), so the later UP sends nothing.
    pressed: bool,
}

/// Per-gesture state: the user's `mode`, `followReleaseMs` (A8) and the pending release.
pub struct Mapper {
    user_mode: String,
    follow_release_ms: f64,
    /// The engine is in `follow` only because a gesture asked for it.
    overridden: bool,
    release_at: Option<f64>,
    gesture: Option<Gesture>,
}

impl Mapper {
    pub fn new(user_mode: &str, follow_release_ms: f64) -> Self {
        Mapper { user_mode: user_mode.to_string(), follow_release_ms, overridden: false, release_at: None, gesture: None }
    }

    /// The user changed `mode` in settings. While a gesture's override is live the engine stays in `follow`
    /// and the new value comes back at the release; the caller keeps `mode` out of the engine config then.
    pub fn set_user_mode(&mut self, mode: &str) {
        self.user_mode = mode.to_string();
    }

    pub fn set_follow_release_ms(&mut self, ms: f64) {
        self.follow_release_ms = ms;
    }

    pub fn overridden(&self) -> bool {
        self.overridden
    }

    pub fn user_mode(&self) -> &str {
        &self.user_mode
    }

    /// One gesture event (`kind` and `target` as in A3; x, y are `rawX/rawY` physical px).
    pub fn touch(&mut self, kind: i32, target: i32, x: f32, y: f32, now_ms: f64) -> Vec<Out> {
        let mut out = Vec::new();
        match kind {
            DOWN => {
                self.release_at = None;
                if self.user_mode != "follow" && !self.overridden {
                    self.overridden = true;
                    out.push(Out::Mode("follow".into()));
                }
                self.gesture = Some(Gesture { pressed: true });
                let flag = if target == YARN { 2 } else { 0 };
                out.push(Out::Fast(format!("d:0,{x},{y},{flag}")));
            }
            MOVE => {
                if self.gesture.as_ref().is_some_and(|g| g.pressed) {
                    out.push(Out::Fast(format!("m:{x},{y}")));
                }
            }
            UP | CANCEL => {
                if let Some(g) = self.gesture.take() {
                    if g.pressed {
                        out.push(Out::Fast(format!("u:0,{x},{y}")));
                    }
                    if self.overridden {
                        self.release_at = Some(now_ms + self.follow_release_ms);
                    }
                }
            }
            LONG => {
                if self.gesture.is_none() {
                    return out;
                }
                match target {
                    YARN => {
                        out.push(Out::Fast(format!("u:0,{x},{y}")));
                        out.push(Out::Fast(format!("d:1,{x},{y},2")));
                        out.push(Out::Fast(format!("u:1,{x},{y}")));
                        if let Some(g) = self.gesture.as_mut() {
                            g.pressed = false;
                        }
                    }
                    CAT => out.push(Out::Action("purr".into())),
                    _ => {}
                }
            }
            _ => {}
        }
        out
    }

    /// Clock tick: `followReleaseMs` after the last UP this returns the user's mode again.
    pub fn tick(&mut self, now_ms: f64) -> Vec<Out> {
        match self.release_at {
            Some(t) if now_ms >= t && self.gesture.is_none() => {
                self.release_at = None;
                self.overridden = false;
                vec![Out::Mode(self.user_mode.clone())]
            }
            _ => Vec::new(),
        }
    }
}
