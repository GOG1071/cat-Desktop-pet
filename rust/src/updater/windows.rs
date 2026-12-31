//! Windows: Windows lets a running exe be renamed, so the old files move aside to `.old`, the new ones
//! take their names, and the next start deletes the leftovers.

use super::run_cmd;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn old_name(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(".old");
    PathBuf::from(s)
}

pub fn install(zip: &Path, tmp: &Path, exe: &Path) -> Result<(), String> {
    let dest = tmp.join("extracted");
    run_cmd(
        Command::new("powershell")
            .args(["-NoProfile", "-Command", "Expand-Archive -LiteralPath $env:CCP_ZIP -DestinationPath $env:CCP_DEST -Force"])
            .env("CCP_ZIP", zip)
            .env("CCP_DEST", &dest),
        "Extracting the download",
    )?;
    let stage = dest.join("CatCursorPet");
    let dir = exe.parent().ok_or("The exe has no folder")?;
    let files: Vec<PathBuf> = fs::read_dir(&stage)
        .map_err(|e| format!("The download has no CatCursorPet folder: {e}"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .collect();
    if !files.iter().any(|p| p.file_name() == exe.file_name()) {
        return Err("The download does not contain the app exe".into());
    }
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new(); // (live path, .old path)
    for f in &files {
        let live = dir.join(f.file_name().ok_or("bad file name")?);
        if let Err(e) = swap_in(f, &live, &mut moved) {
            for (live, old) in moved.iter().rev() {
                let _ = fs::remove_file(live);
                let _ = fs::rename(old, live);
            }
            return Err(e);
        }
    }
    Ok(())
}

fn swap_in(new: &Path, live: &Path, moved: &mut Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
    if live.exists() {
        let old = old_name(live);
        let _ = fs::remove_file(&old);
        fs::rename(live, &old).map_err(|e| format!("Cannot move {} aside: {e}", live.display()))?;
        moved.push((live.to_path_buf(), old));
    }
    fs::copy(new, live).map(|_| ()).map_err(|e| format!("Cannot write {}: {e}", live.display()))
}

/// Delete `*.exe.old` / `*.dll.old` left by the previous update.
pub fn cleanup_old(exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    let Ok(rd) = fs::read_dir(dir) else { return };
    for p in rd.filter_map(|e| e.ok().map(|e| e.path())) {
        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        if n.ends_with(".exe.old") || n.ends_with(".dll.old") {
            let _ = fs::remove_file(&p);
        }
    }
}
