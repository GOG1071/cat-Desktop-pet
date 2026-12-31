//! Source-checkout installs: "update available" means the upstream branch has new commits; updating is
//! `git pull --ff-only` + `cargo build --release`, then a restart. A dirty work tree is never touched.

use super::{relaunch, run_cmd, Kind, Report};
use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(root).args(args).env("GIT_TERMINAL_PROMPT", "0");
    run_cmd(&mut c, &format!("git {}", args.join(" ")))
}

pub fn run(root: &Path, exe: &Path, install: bool, report: &Report) -> Result<(), String> {
    report("progress", "Fetching upstream commits…".into(), None);
    git(root, &["fetch", "--quiet"])?;
    let upstream = git(root, &["rev-parse", "--abbrev-ref", "@{u}"])
        .map_err(|e| format!("{e} (the checked-out branch needs an upstream to follow)"))?;
    let behind: u64 = git(root, &["rev-list", "--count", "HEAD..@{u}"])?
        .parse()
        .map_err(|_| "git printed an unexpected commit count".to_string())?;
    if behind == 0 {
        report("uptodate", format!("Up to date with {upstream}"), None);
        return Ok(());
    }
    let plural = if behind == 1 { "" } else { "s" };
    if !install {
        report("avail", format!("{behind} new commit{plural} on {upstream}"), Some(format!("{behind} commit{plural}")));
        return Ok(());
    }
    if !git(root, &["status", "--porcelain"])?.is_empty() {
        return Err("This checkout has uncommitted changes; commit or stash them, then update.".into());
    }
    report("progress", format!("Pulling {behind} commit{plural}…"), None);
    git(root, &["pull", "--ff-only", "--quiet"])?;
    report("progress", "Building (this takes a few minutes)…".into(), None);
    let release = exe.parent().and_then(|p| p.file_name()).map_or(true, |n| n != "debug");
    let mut build = cargo(&root.join("rust"))?;
    build.arg("build");
    if release {
        build.arg("--release");
    }
    run_cmd(&mut build, "cargo build")?;
    relaunch(exe, &Kind::Source(root.to_path_buf()))?;
    report("restart", "Rebuilt, restarting…".into(), None);
    Ok(())
}

/// A working `cargo` for `rust_dir`: plain `cargo` (which honours rust-toolchain files and mise.toml), else, when
/// that is a version-less mise shim, the newest Rust that mise has installed.
fn cargo(rust_dir: &Path) -> Result<Command, String> {
    let mut probe = Command::new("cargo");
    probe.arg("--version").current_dir(rust_dir);
    let first = match run_cmd(&mut probe, "cargo --version") {
        Ok(_) => {
            let mut c = Command::new("cargo");
            c.current_dir(rust_dir);
            return Ok(c);
        }
        Err(e) => e,
    };
    let mut ls = Command::new("mise");
    ls.args(["ls", "--installed", "--json", "rust"]).current_dir(rust_dir);
    let json = run_cmd(&mut ls, "mise ls rust").map_err(|e| format!("No usable Rust toolchain: {first}; {e}"))?;
    let list: serde_json::Value = serde_json::from_str(&json).map_err(|e| format!("mise printed unreadable JSON: {e}"))?;
    let newest = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["version"].as_str())
        .filter_map(|v| super::github::parse_version(v).map(|n| (n, v)))
        .max()
        .map(|(_, v)| v.to_string())
        .ok_or_else(|| format!("No usable Rust toolchain: {first}; mise has no installed Rust"))?;
    let mut c = Command::new("mise");
    c.args(["x", &format!("rust@{newest}"), "--", "cargo"]).current_dir(rust_dir);
    Ok(c)
}
