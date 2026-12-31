//! macOS: mount the .dmg, copy the .app over the running bundle, clear quarantine.

use super::run_cmd;
use std::path::Path;
use std::process::Command;

const APP_NAME: &str = "CatCursorPet.app";

pub fn install(dmg: &Path, tmp: &Path, bundle: &Path) -> Result<(), String> {
    let mount = tmp.join("mnt");
    std::fs::create_dir(&mount).map_err(|e| format!("Cannot create mount point: {e}"))?;
    run_cmd(
        Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-noverify", "-mountpoint"]).arg(&mount).arg(dmg),
        "Mounting the disk image",
    )?;
    let result = replace_bundle(&mount.join(APP_NAME), bundle);
    let detach = run_cmd(Command::new("hdiutil").args(["detach", "-force"]).arg(&mount), "Unmounting the disk image");
    result.and(detach.map(|_| ()))
}

fn replace_bundle(src: &Path, bundle: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Err(format!("The disk image has no {APP_NAME}"));
    }
    let staged = bundle.with_extension("app.new");
    let _ = std::fs::remove_dir_all(&staged);
    // ditto keeps the ad-hoc signature, symlinks and permissions intact.
    run_cmd(Command::new("ditto").arg(src).arg(&staged), "Copying the new app")?;
    run_cmd(Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(&staged), "Clearing quarantine")?;
    std::fs::remove_dir_all(bundle).map_err(|e| format!("Cannot remove the old app ({}): {e}", bundle.display()))?;
    std::fs::rename(&staged, bundle).map_err(|e| format!("Cannot move the new app into place: {e}"))
}
