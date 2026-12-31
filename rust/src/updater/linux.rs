//! Linux package installs: pick the .pkg.tar.zst or .deb for this distro and install it through polkit.

use super::github::Asset;
use super::run_cmd;
use std::path::Path;
use std::process::Command;

fn have(tool: &str) -> bool {
    std::env::var_os("PATH").map_or(false, |p| std::env::split_paths(&p).any(|d| d.join(tool).is_file()))
}

pub fn asset() -> Result<Asset, String> {
    if have("pacman") {
        Ok(Asset::Pacman)
    } else if have("dpkg") && have("apt-get") {
        Ok(Asset::Deb)
    } else {
        Err("Neither pacman nor apt-get found: cannot install a package on this system.".into())
    }
}

/// `pkexec` shows the system password prompt; never sudo.
pub fn install(asset: Asset, file: &Path) -> Result<(), String> {
    if !have("pkexec") {
        return Err("pkexec (polkit) is not installed, so the update cannot ask for your password.".into());
    }
    let mut cmd = Command::new("pkexec");
    match asset {
        Asset::Pacman => cmd.args(["pacman", "-U", "--noconfirm"]).arg(file),
        Asset::Deb => cmd.args(["apt-get", "install", "-y"]).arg(file),
        _ => return Err("internal: not a Linux package asset".into()),
    };
    run_cmd(&mut cmd, "Package install (password prompt dismissed or install failed)").map(|_| ())
}
