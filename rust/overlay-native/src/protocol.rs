//! Contract C1: the stdin commands, the stdout envelopes and the exit codes. Pure, no Wayland connection needed.
//! Mirrors `rust/overlay-gtk4/src/overlay.rs:58-72,144-184` (helper side) and `rust/src/overlay.rs:20-30,196-233`.

use crate::compose::{pick_format, PixFmt};
use smithay_client_toolkit::reexports::client::protocol::wl_shm;

/// No `zwlr_layer_shell_v1` global.
pub const EXIT_NO_LAYER_SHELL: i32 = 10;
/// The Wayland connection (or the compositor global) is unusable.
pub const EXIT_NO_CONNECT: i32 = 11;
/// No usable `wl_shm` format.
pub const EXIT_NO_SHM_FORMAT: i32 = 12;

/// One parsed stdin line.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// `f <msg>`, forwarded verbatim (`m:`, `d:btn,x,y,flag`, `u:`, `w:`, `v:`, `b:`).
    Fast(String),
    /// `c <json>`: `{"silent":bool,"config":{..}}`.
    Config { silent: bool, config: serde_json::Value },
    /// `a <json>`: `{"action":name,"payload":value|null}`.
    Action { action: String, payload: serde_json::Value },
    /// `r x y w h`: logical geometry of the output to sit on.
    Output { x: i32, y: i32, w: i32, h: i32 },
    /// `y x y r [...]` / `y -`: yarn circles (surface-local px); empty = fully click-through.
    Yarn(Vec<(i32, i32, i32)>),
    /// `v 0|1`.
    Visible(bool),
    /// `q`.
    Quit,
}

/// Parses one line. `Ok(None)` for an empty line; `Err` carries the text for a `log` line.
pub fn parse_line(line: &str) -> Result<Option<Cmd>, String> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.is_empty() {
        return Ok(None);
    }
    let (cmd, rest) = line.split_at(1);
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    let ints = || rest.split(' ').filter_map(|t| t.parse::<i32>().ok()).collect::<Vec<_>>();
    Ok(Some(match cmd {
        "f" => Cmd::Fast(rest.to_string()),
        "c" => {
            let v: serde_json::Value = serde_json::from_str(rest).map_err(|e| format!("bad c json: {e}"))?;
            let silent = v.get("silent").and_then(|s| s.as_bool()).unwrap_or(false);
            let config = v.get("config").cloned().ok_or("c without config")?;
            Cmd::Config { silent, config }
        }
        "a" => {
            let v: serde_json::Value = serde_json::from_str(rest).map_err(|e| format!("bad a json: {e}"))?;
            let action = v.get("action").and_then(|s| s.as_str()).ok_or("a without action")?.to_string();
            Cmd::Action { action, payload: v.get("payload").cloned().unwrap_or(serde_json::Value::Null) }
        }
        "r" => match ints()[..] {
            [x, y, w, h] => Cmd::Output { x, y, w, h },
            _ => return Err(format!("bad r line {line:?}")),
        },
        "y" => Cmd::Yarn(ints().chunks_exact(3).map(|c| (c[0], c[1], c[2])).collect()),
        "v" => Cmd::Visible(rest == "1"),
        "q" => Cmd::Quit,
        _ => return Err(format!("unknown command {line:?}")),
    }))
}

/// The yarn circles as 2 px horizontal strips `(x, y, w, h)`, like `apply_input_shape` of overlay-gtk4.
pub fn yarn_strips(balls: &[(i32, i32, i32)]) -> Vec<(i32, i32, i32, i32)> {
    let mut out = Vec::new();
    for &(x, y, r) in balls {
        let mut dy = -r;
        while dy <= r {
            let half = ((r * r - dy * dy).max(0) as f64).sqrt() as i32;
            out.push((x - half, y + dy, half * 2 + 1, 2));
            dy += 2;
        }
    }
    out
}

/// `{"t":"log","msg":..}` as one line.
pub fn log_line(msg: &str) -> String {
    serde_json::json!({ "t": "log", "msg": msg }).to_string()
}

pub const READY_LINE: &str = "{\"t\":\"ready\"}";

/// A startup failure: the process exits with `code` after one `log` line with `msg`.
#[derive(Debug, Clone, PartialEq)]
pub struct StartupError {
    pub code: i32,
    pub msg: String,
}

/// Exit-code mapping from the registry's interface names (before anything is bound).
pub fn check_interfaces(interfaces: &[&str]) -> Result<(), StartupError> {
    let has = |n: &str| interfaces.contains(&n);
    if !has("wl_compositor") {
        return Err(StartupError { code: EXIT_NO_CONNECT, msg: "no wl_compositor global".into() });
    }
    if !has("zwlr_layer_shell_v1") {
        return Err(StartupError { code: EXIT_NO_LAYER_SHELL, msg: "compositor has no zwlr_layer_shell_v1".into() });
    }
    if !has("wl_shm") {
        return Err(StartupError { code: EXIT_NO_SHM_FORMAT, msg: "no wl_shm global".into() });
    }
    Ok(())
}

/// The full mapping: interfaces, then the `wl_shm` format list (known after a roundtrip).
pub fn check_globals(interfaces: &[&str], shm_formats: &[wl_shm::Format]) -> Result<PixFmt, StartupError> {
    check_interfaces(interfaces)?;
    pick_format(shm_formats).ok_or(StartupError { code: EXIT_NO_SHM_FORMAT, msg: "wl_shm offers neither Abgr8888 nor Argb8888".into() })
}
