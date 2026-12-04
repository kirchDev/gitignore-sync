//! What the last look at the releases found, kept outside any repository:
//! `$XDG_CACHE_HOME/gitignore-sync/update-check.json`, or
//! `~/.cache/gitignore-sync/update-check.json`.
//!
//! Reading it is all an ordinary command does; only `self-update` and the
//! background refresh write it.

use std::path::{Path, PathBuf};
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
    let _ = replace(&path, json.as_bytes());
}

/// Replace `path` with `contents`: written to a file of its own beside it,
/// then renamed over it, so a reader never sees half a file. That file is
/// created exclusively under a fresh name — an entry already there, a
/// symlink included, is never written through — and only it is removed
/// when something fails. A missing directory is made private to this user.
fn replace(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    for attempt in 0..16 {
        let staged = dir.join(format!(
            ".{name}.{}.{nanos}.{attempt}.tmp",
            std::process::id()
        ));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = match options.open(&staged) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = file
            .write_all(contents)
            .and_then(|()| std::fs::rename(&staged, path));
        if result.is_err() {
            let _ = std::fs::remove_file(&staged);
        }
        return result;
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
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
    let _ = replace(&path, now().to_string().as_bytes());
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A link planted where a temporary file might go is never written
    /// through, and a link at the cache's own name is replaced, not
    /// followed.
    #[test]
    fn never_writes_through_a_planted_link() {
        let tmp = tempfile::tempdir().unwrap();
        let victim = tmp.path().join("victim");
        std::fs::write(&victim, "untouched").unwrap();
        let dir = tmp.path().join("cache");
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("update-check.json");
        std::os::unix::fs::symlink(&victim, &path).unwrap();
        for entry in 0..4 {
            std::os::unix::fs::symlink(&victim, dir.join(format!("planted-{entry}"))).unwrap();
        }
        replace(&path, b"{}").unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "untouched");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        assert!(!path.symlink_metadata().unwrap().file_type().is_symlink());
        // Only the planted links and the cache remain.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 5);
    }
}
