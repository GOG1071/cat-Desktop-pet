//! In-app updater behind the panel's "Check for updates" section: no browser, no manual download.
//!
//! The install kind is detected at runtime: a Linux package (exe under /usr), a source checkout (exe inside a
//! git work tree that holds `rust/Cargo.toml`), a Windows folder install, or a macOS .app bundle. Packages and
//! installs follow the newest GitHub release that has a download for this platform; a source checkout follows its
//! upstream branch. Work runs on a thread and reports through [`Report`]; every failure is surfaced, never swallowed.

mod github;
mod linux;
mod macos;
mod source;
mod windows;

use github::Asset;
use std::fs::DirBuilder;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// `(stage, message, version)`; stage is progress | uptodate | avail | restart | error.
pub type Report = Arc<dyn Fn(&str, String, Option<String>) + Send + Sync>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Os {
    Linux,
    Windows,
    Mac,
}

impl Os {
    fn current() -> Os {
        if cfg!(target_os = "windows") { Os::Windows } else if cfg!(target_os = "macos") { Os::Mac } else { Os::Linux }
    }
}

#[derive(PartialEq, Debug)]
pub enum Kind {
    Package,
    Source(PathBuf),
    WinFolder,
    MacBundle(PathBuf),
    Unsupported(String),
}

/// Decide the install kind from the running exe's path. `is_checkout(dir)` says "dir is a repo root".
pub fn classify(os: Os, exe: &Path, is_checkout: &dyn Fn(&Path) -> bool) -> Kind {
    if os == Os::Linux && exe.starts_with("/usr") && !exe.starts_with("/usr/local") {
        return Kind::Package;
    }
    if let Some(root) = exe.ancestors().skip(1).find(|d| is_checkout(d)) {
        return Kind::Source(root.to_path_buf());
    }
    match os {
        Os::Windows => Kind::WinFolder,
        Os::Mac => match exe.ancestors().find(|p| p.extension().map_or(false, |e| e == "app")) {
            Some(b) => Kind::MacBundle(b.to_path_buf()),
            None => Kind::Unsupported("Not running from a .app bundle, so there is nothing to replace.".into()),
        },
        Os::Linux => Kind::Unsupported(
            "This copy is neither a package under /usr nor a source checkout; update it the way you installed it.".into(),
        ),
    }
}

fn is_checkout(dir: &Path) -> bool {
    dir.join(".git").exists() && dir.join("rust").join("Cargo.toml").is_file()
}

/// Start a background check (`install == false`) or check + install + relaunch (`install == true`).
pub fn spawn(install: bool, report: Report) {
    std::thread::spawn(move || {
        if let Err(e) = run(install, &report) {
            report("error", e, None);
        }
    });
}

fn run(install: bool, report: &Report) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate the running program: {e}"))?;
    let kind = classify(Os::current(), &exe, &is_checkout);
    let asset = match &kind {
        Kind::Unsupported(why) => return Err(why.clone()),
        Kind::Source(root) => return source::run(root, &exe, install, report),
        Kind::Package => linux::asset()?,
        Kind::WinFolder => Asset::WinZip,
        Kind::MacBundle(_) => Asset::MacDmg,
    };
    report("progress", "Checking GitHub releases…".into(), None);
    let found = github::latest(asset)?;
    let (new, cur) = (github::parse_version(&found.version), github::parse_version(VERSION));
    if new <= cur {
        report("uptodate", format!("You have the latest version (v{VERSION})"), None);
        return Ok(());
    }
    if !install {
        report("avail", format!("Update available: v{} (you have v{VERSION})", found.version), Some(found.version));
        return Ok(());
    }
    report("progress", format!("Downloading v{}…", found.version), None);
    let dir = temp_dir()?;
    let result = install_release(&kind, asset, &found.url, &dir, &exe, report);
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    relaunch(&exe, &kind)?;
    report("restart", format!("Updated to v{}, restarting…", found.version), None);
    Ok(())
}

fn install_release(kind: &Kind, asset: Asset, url: &str, dir: &Path, exe: &Path, report: &Report) -> Result<(), String> {
    let file = dir.join(match asset {
        Asset::Deb => "cat-cursor-pet-update.deb",
        Asset::Pacman => "cat-cursor-pet-update.pkg.tar.zst",
        Asset::WinZip => "update.zip",
        Asset::MacDmg => "update.dmg",
    });
    github::download(url, &file)?;
    report("progress", "Installing…".into(), None);
    match kind {
        Kind::Package => linux::install(asset, &file),
        Kind::WinFolder => windows::install(&file, dir, exe),
        Kind::MacBundle(bundle) => macos::install(&file, dir, bundle),
        _ => Err("internal: no installer for this install kind".into()),
    }
}

/// Spawn a detached helper that starts the app again once this process has exited (single-instance lock).
fn relaunch(exe: &Path, kind: &Kind) -> Result<(), String> {
    let target = match kind {
        Kind::MacBundle(b) => b.clone(),
        _ => exe.to_path_buf(),
    };
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-Command", "Start-Sleep 2; Start-Process -FilePath $env:CCP_TARGET"]);
        c
    } else {
        let mut c = Command::new("sh");
        let open = if cfg!(target_os = "macos") { "open \"$CCP_TARGET\"" } else { "exec \"$CCP_TARGET\"" };
        c.args(["-c", &format!("sleep 2; {open}")]);
        c
    };
    quiet(&mut cmd);
    cmd.env("CCP_TARGET", target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Updated, but could not restart the app (start it again by hand): {e}"))
}

/// No console window flashing up for helper commands on Windows.
fn quiet(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(target_os = "windows"))]
    let _ = cmd;
}

/// Run a command, returning stdout; a non-zero exit becomes an error carrying the tail of stderr.
fn run_cmd(cmd: &mut Command, what: &str) -> Result<String, String> {
    quiet(cmd);
    let out = cmd.stdin(std::process::Stdio::null()).output().map_err(|e| format!("{what}: cannot start: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let tail: String = err.trim().chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
    Err(format!("{what} failed ({}): {tail}", out.status))
}

/// Private (0700) scratch directory for the download.
fn temp_dir() -> Result<PathBuf, String> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("catcursorpet-update-{}-{nanos}", std::process::id()));
    let mut b = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Windows: remove the `.old` files a previous update left next to the exe.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        windows::cleanup_old(&exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout_at(root: &'static str) -> impl Fn(&Path) -> bool {
        move |d| d == Path::new(root)
    }

    #[test]
    fn linux_package_vs_source_vs_unknown() {
        let no = |_: &Path| false;
        assert_eq!(classify(Os::Linux, Path::new("/usr/bin/CatCursorPet"), &no), Kind::Package);
        let src = Path::new("/home/a/cat/rust/target/release/CatCursorPet");
        assert_eq!(classify(Os::Linux, src, &checkout_at("/home/a/cat")), Kind::Source("/home/a/cat".into()));
        assert!(matches!(classify(Os::Linux, Path::new("/opt/cat/CatCursorPet"), &no), Kind::Unsupported(_)));
        // /usr/local is not a package-managed prefix
        assert!(matches!(classify(Os::Linux, Path::new("/usr/local/bin/CatCursorPet"), &no), Kind::Unsupported(_)));
    }

    #[test]
    fn windows_and_mac_installs() {
        let no = |_: &Path| false;
        assert_eq!(classify(Os::Windows, Path::new("C:/Apps/CatCursorPet/CatCursorPet.exe"), &no), Kind::WinFolder);
        let app = Path::new("/Applications/CatCursorPet.app/Contents/MacOS/CatCursorPet");
        assert_eq!(classify(Os::Mac, app, &no), Kind::MacBundle("/Applications/CatCursorPet.app".into()));
        assert!(matches!(classify(Os::Mac, Path::new("/tmp/CatCursorPet"), &no), Kind::Unsupported(_)));
    }
}
