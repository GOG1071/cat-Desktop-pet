//! "Add Super+Alt+C shortcut to Hyprland": writes a compositor binding that runs
//! `<this binary> --show-panel` (Wayland has no global key grabs, so the key lives in the compositor).
//!
//! Omarchy (Lua config) gets an `o.bind(...)` line in `~/.config/hypr/bindings.lua`; plain Hyprland gets a
//! `bindd = ...` line in `hyprland.conf` (or the bindings file it sources). Idempotent, backs up first,
//! refuses to override a different binding on the same keys, then reloads Hyprland.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const FLAG: &str = "--show-panel";
const DESC: &str = "Cat settings";
/// Hyprland modmask for SUPER (64) + ALT (8).
const MODMASK: u64 = 72;
const KEY: &str = "C";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Lua,
    Conf,
}

#[derive(PartialEq, Debug)]
pub enum Edit {
    Added(String),
    Updated(String),
    AlreadySet,
}

/// True when the app runs under a Hyprland session.
pub fn is_hyprland() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}

fn quote(exe: &str) -> String {
    let plain = exe.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+:@%".contains(c));
    if plain { exe.to_string() } else { format!("'{}'", exe.replace('\'', "'\\''")) }
}

fn is_comment(line: &str, style: Style) -> bool {
    let t = line.trim_start();
    match style {
        Style::Lua => t.starts_with("--"),
        Style::Conf => t.starts_with('#'),
    }
}

/// True when the file text already has an active `--show-panel` binding line.
pub fn has_binding(text: &str, style: Style) -> bool {
    text.lines().any(|l| !is_comment(l, style) && l.contains(FLAG))
}

fn new_line(style: Style, cmd: &str) -> String {
    match style {
        Style::Lua => format!(
            "-- Opens the Cat Cursor Pet control panel (added by its Hyprland button).\no.bind(\"SUPER + ALT + C\", \"{}\", {{ launch = \"{} {}\" }})\n",
            DESC, cmd, FLAG
        ),
        Style::Conf => format!(
            "# Opens the Cat Cursor Pet control panel (added by its Hyprland button).\nbindd = SUPER ALT, C, {}, exec, {} {}\n",
            DESC, cmd, FLAG
        ),
    }
}

/// Where the command starts inside an existing binding line.
fn cmd_start(line: &str, style: Style, flag_at: usize) -> Option<usize> {
    match style {
        Style::Lua => line[..flag_at].rfind('"').map(|i| i + 1),
        Style::Conf => line.find("exec,").map(|i| {
            let rest = &line[i + 5..];
            i + 5 + (rest.len() - rest.trim_start().len())
        }),
    }
}

/// Pure edit: add the binding, repoint an existing one at `exe`, or report it is already set.
pub fn plan_edit(text: &str, style: Style, exe: &str) -> Result<Edit, String> {
    if exe.contains(['"', '\n', '\r']) {
        return Err(format!("Binary path has a quote or newline, cannot write it: {}", exe));
    }
    let cmd = quote(exe);
    let mut out = String::with_capacity(text.len() + 160);
    let mut found = false;
    let mut changed = false;
    for line in text.split_inclusive('\n') {
        let flag_at = if is_comment(line, style) { None } else { line.find(FLAG) };
        let Some(flag_at) = flag_at else {
            out.push_str(line);
            continue;
        };
        found = true;
        let start = cmd_start(line, style, flag_at)
            .filter(|s| *s <= flag_at)
            .ok_or_else(|| format!("Cannot parse the existing binding: {}", line.trim()))?;
        if line[start..flag_at].trim_end() == cmd {
            out.push_str(line);
        } else {
            changed = true;
            out.push_str(&line[..start]);
            out.push_str(&cmd);
            out.push(' ');
            out.push_str(&line[flag_at..]);
        }
    }
    if found {
        return Ok(if changed { Edit::Updated(out) } else { Edit::AlreadySet });
    }
    let mut added = text.to_string();
    if !added.is_empty() && !added.ends_with('\n') {
        added.push('\n');
    }
    if !added.is_empty() {
        added.push('\n');
    }
    added.push_str(&new_line(style, &cmd));
    Ok(Edit::Added(added))
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "HOME is not set".to_string())
}

/// Config files to consider, in order, with their style. Omarchy's Lua file wins when it exists.
fn candidates(hypr_dir: &Path) -> Vec<(PathBuf, Style)> {
    let lua = hypr_dir.join("bindings.lua");
    if lua.is_file() {
        return vec![(lua, Style::Lua)];
    }
    let main = hypr_dir.join("hyprland.conf");
    let mut list = vec![(main.clone(), Style::Conf)];
    if let Ok(text) = fs::read_to_string(&main) {
        for l in text.lines().filter(|l| !is_comment(l, Style::Conf)) {
            let Some(rest) = l.trim_start().strip_prefix("source") else { continue };
            let Some(path) = rest.trim_start().strip_prefix('=') else { continue };
            let path = path.trim();
            let p = match path.strip_prefix("~/") {
                Some(r) => home().map(|h| h.join(r)).unwrap_or_default(),
                None => hypr_dir.join(path),
            };
            if p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().contains("bind")) {
                list.push((p, Style::Conf));
            }
        }
    }
    list
}

/// A live binding on Super+Alt+C that is not ours, as `hyprctl binds -j` reports it.
fn live_binds() -> Result<Vec<Value>, String> {
    let out = Command::new("hyprctl").args(["binds", "-j"]).output()
        .map_err(|e| format!("Cannot run hyprctl: {}", e))?;
    if !out.status.success() {
        return Err(format!("hyprctl binds failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("hyprctl binds gave bad JSON: {}", e))?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

fn same_keys(b: &Value) -> bool {
    b.get("modmask").and_then(|m| m.as_u64()) == Some(MODMASK)
        && b.get("key").and_then(|k| k.as_str()).is_some_and(|k| k.eq_ignore_ascii_case(KEY))
}

fn backup(path: &Path) -> Result<PathBuf, String> {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".bak.{}", ts));
    let dest = path.with_file_name(name);
    fs::copy(path, &dest).map_err(|e| format!("Backup of {} failed: {}", path.display(), e))?;
    Ok(dest)
}

fn reload() -> Result<(), String> {
    let out = Command::new("hyprctl").arg("reload").output().map_err(|e| format!("Cannot run hyprctl reload: {}", e))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && (text.is_empty() || text.eq_ignore_ascii_case("ok")) {
        Ok(())
    } else {
        Err(format!("hyprctl reload said: {} {}", text, String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Runs the whole flow; `Ok(message)` or `Err(message)` is shown to the user as is.
pub fn apply() -> Result<String, String> {
    if !is_hyprland() {
        return Err("Not running under Hyprland".into());
    }
    let exe = std::env::current_exe().map_err(|e| format!("Cannot find this binary's path: {}", e))?;
    let exe = exe.to_str().ok_or("Binary path is not valid UTF-8")?.to_string();
    let hypr_dir = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).map(Ok).unwrap_or_else(|| home().map(|h| h.join(".config")))?.join("hypr");

    let files = candidates(&hypr_dir);
    let mut texts = Vec::new();
    for (p, style) in &files {
        match fs::read_to_string(p) {
            Ok(t) => texts.push((p.clone(), *style, t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot read {}: {}", p.display(), e)),
        }
    }
    if texts.is_empty() {
        return Err(format!("No Hyprland config found in {}", hypr_dir.display()));
    }
    // Repoint an existing binding wherever it lives; otherwise add to the last (bindings) file.
    let target = texts.iter().position(|(_, s, t)| has_binding(t, *s)).unwrap_or(texts.len() - 1);
    let (path, style, text) = &texts[target];
    let edit = plan_edit(text, *style, &exe)?;
    if edit == Edit::AlreadySet {
        return Ok(format!("Shortcut Super+Alt+C already set in {}", path.display()));
    }
    if matches!(edit, Edit::Added(_)) {
        for b in live_binds()?.iter().filter(|b| same_keys(b)) {
            let desc = b.get("description").and_then(|d| d.as_str()).unwrap_or("");
            if desc == DESC {
                return Ok("Shortcut Super+Alt+C is already bound (set outside the files checked)".into());
            }
            let what = if desc.is_empty() { b.get("dispatcher").and_then(|d| d.as_str()).unwrap_or("another action") } else { desc };
            return Err(format!("Super+Alt+C is already bound to \"{}\"; nothing written", what));
        }
    }
    let (Edit::Added(new_text) | Edit::Updated(new_text)) = &edit else { unreachable!() };
    let bak = backup(path)?;
    fs::write(path, new_text).map_err(|e| format!("Cannot write {}: {}", path.display(), e))?;
    reload().map_err(|e| format!("Wrote {} (backup {}) but {}", path.display(), bak.display(), e))?;
    let verb = if matches!(edit, Edit::Added(_)) { "Added" } else { "Updated" };
    Ok(format!("{} Super+Alt+C in {} and reloaded Hyprland", verb, path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "/opt/cat/CatCursorPet";

    #[test]
    fn adds_updates_and_is_idempotent() {
        for (style, base) in [(Style::Lua, "o.bind(\"SUPER + Q\", \"Quit\", \"x\")"), (Style::Conf, "bind = SUPER, Q, killactive")] {
            let Edit::Added(once) = plan_edit(base, style, EXE).unwrap() else { panic!("expected Added") };
            assert!(once.starts_with(base) && once.contains(&format!("{} {}", EXE, FLAG)));
            assert_eq!(plan_edit(&once, style, EXE).unwrap(), Edit::AlreadySet);
            let Edit::Updated(moved) = plan_edit(&once, style, "/home/a b/CatCursorPet").unwrap() else { panic!("expected Updated") };
            assert_eq!(moved.matches(FLAG).count(), 1);
            assert!(moved.contains("'/home/a b/CatCursorPet' --show-panel") && !moved.contains(EXE));
            assert_eq!(plan_edit(&moved, style, "/home/a b/CatCursorPet").unwrap(), Edit::AlreadySet);
        }
    }

    #[test]
    fn commented_binding_does_not_count() {
        assert!(!has_binding("-- o.bind(x, { launch = \"a --show-panel\" })", Style::Lua));
        assert!(!has_binding("# bindd = X, exec, a --show-panel", Style::Conf));
    }
}
