//! `story.json` (contract C6): atomic versioned save, errors on a corrupt or newer file, never overwritten by load.
//! The only module with I/O (and the only clock read, for the corrupt-file name in `reset`).

use crate::Story;
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const FILE: &str = "story.json";
pub const TMP_FILE: &str = "story.json.tmp";
pub const CORRUPT_PREFIX: &str = "story.json.corrupt-";
pub const SAVE_VERSION: u32 = 1;

/// A save problem with the path it concerns.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveError {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for SaveError {}

fn err(path: &Path, message: impl fmt::Display) -> SaveError {
    SaveError { path: path.to_path_buf(), message: message.to_string() }
}

/// `Ok(None)` = no file. A parse error or `version > 1` is an error and the bytes stay untouched.
pub fn load(dir: &Path) -> Result<Option<Story>, SaveError> {
    let path = dir.join(FILE);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(err(&path, e)),
    };
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| err(&path, e))?;
    if let Some(v) = value.get("version").and_then(|v| v.as_u64()) {
        if v > u64::from(SAVE_VERSION) {
            return Err(err(&path, format!("save version {v} is newer than supported version {SAVE_VERSION}")));
        }
    }
    let story: Story = serde_json::from_value(value).map_err(|e| err(&path, e))?;
    Ok(Some(story))
}

/// Writes `story.json.tmp`, `sync_all`, renames over `story.json`.
pub fn save(dir: &Path, story: &Story) -> Result<(), SaveError> {
    fs::create_dir_all(dir).map_err(|e| err(dir, e))?;
    let tmp = dir.join(TMP_FILE);
    let target = dir.join(FILE);
    let json = serde_json::to_vec_pretty(story).map_err(|e| err(&target, e))?;
    let mut file = File::create(&tmp).map_err(|e| err(&tmp, e))?;
    file.write_all(&json).map_err(|e| err(&tmp, e))?;
    file.sync_all().map_err(|e| err(&tmp, e))?;
    drop(file);
    fs::rename(&tmp, &target).map_err(|e| err(&target, e))
}

fn remove_if_exists(path: &Path) -> Result<(), SaveError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(err(path, e)),
    }
}

/// Deletes `story.json` and `story.json.tmp`; a file that fails to load is renamed to `story.json.corrupt-<unix ms>`
/// instead (kept for a bug report).
pub fn reset(dir: &Path) -> Result<(), SaveError> {
    let path = dir.join(FILE);
    if load(dir).is_err() {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let corrupt = dir.join(format!("{CORRUPT_PREFIX}{ms}"));
        fs::rename(&path, &corrupt).map_err(|e| err(&path, e))?;
    } else {
        remove_if_exists(&path)?;
    }
    remove_if_exists(&dir.join(TMP_FILE))
}
