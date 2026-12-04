//! What the last look at the releases found, kept outside any repository:
//! `$XDG_CACHE_HOME/gitignore-sync/update-check.json`, or
//! `~/.cache/gitignore-sync/update-check.json`.
//!
//! Reading it is all an ordinary command does; only `self-update` and the
//! background refresh write it.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cache {
    /// Unix seconds of the last successful lookup.
    pub checked_at: u64,
    /// The latest release's version then, without a `v`.
    pub latest: String,
}

/// Where the cache lives, if a home or an XDG cache directory is known.
pub fn path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    // XDG says a relative XDG_CACHE_HOME is invalid and must be ignored.
    let base = var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| var("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("gitignore-sync").join("update-check.json"))
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The cached result. Missing, unreadable or malformed reads as none.
pub fn read() -> Option<Cache> {
    let text = std::fs::read_to_string(path()?).ok()?;
    let cache: Cache = serde_json::from_str(&text).ok()?;
    // Written only with a checked version, but the file is not this
    // binary's alone: anything else in it reads as no cache.
    crate::version::release_version(&cache.latest)?;
    Some(cache)
}

/// Record a lookup. Failing to is not worth an error: the cache only saves
/// a later lookup.
pub fn write(latest: &str) {
    let Some(path) = path() else { return };
    let cache = Cache {
        checked_at: now(),
        latest: latest.to_owned(),
    };
    let Ok(json) = serde_json::to_string(&cache) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Written beside it and renamed, so a reader never sees half a file.
    let staged = path.with_extension(format!("json.{}", std::process::id()));
    if std::fs::write(&staged, json).is_ok() && std::fs::rename(&staged, &path).is_err() {
        let _ = std::fs::remove_file(&staged);
    }
}

/// Beside the cache: touched before each background refresh, so a refresh
/// that fails offline waits a day like one that succeeded.
fn attempt_path() -> Option<PathBuf> {
    Some(path()?.with_file_name("update-check.attempt"))
}

/// When the last background refresh started, in Unix seconds.
pub fn attempted_at() -> Option<u64> {
    let modified = std::fs::metadata(attempt_path()?).ok()?.modified().ok()?;
    modified
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

pub fn mark_attempt() {
    let Some(path) = attempt_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, now().to_string());
}
