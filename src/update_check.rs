//! What the last look at the releases found, kept outside any repository:
//! `$XDG_CACHE_HOME/gitignore-sync/update-check.json`, or
//! `~/.cache/gitignore-sync/update-check.json`.
//!
//! Reading it is all an ordinary command does; only `self-update` and the
//! background refresh write it. The directory is trusted only when it is
//! this user's alone ([`dir`]); a cache that is not is no cache.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How often the background refresh may go online.
pub const REFRESH_EVERY: u64 = 24 * 60 * 60;
/// How long after its reservation the background refresh may still run.
const CLAIM_WINDOW: u64 = 120;
/// The most the cache file may weigh: a version and a timestamp.
const READ_LIMIT: u64 = 4096;

const CACHE: &str = "update-check.json";
const ATTEMPT: &str = "update-check.attempt";
const LOCK: &str = "update-check.lock";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cache {
    /// Unix seconds of the last successful lookup.
    pub checked_at: u64,
    /// The latest release's version then, without a `v`.
    pub latest: String,
}

/// Where the cache directory goes: an absolute `XDG_CACHE_HOME`, or an
/// absolute `HOME`'s `.cache`. XDG says a relative `XDG_CACHE_HOME` is
/// invalid; a relative `HOME` would put the cache under whatever directory
/// the command runs in.
fn base() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    var("XDG_CACHE_HOME").or_else(|| var("HOME").map(|h| h.join(".cache")))
}

/// Where the cache would be, whether or not it is there.
pub fn path() -> Option<PathBuf> {
    Some(base()?.join("gitignore-sync").join(CACHE))
}

/// The cache directory, if it is this user's alone: a real directory, not a
/// link, owned by this user, writable by no one else, below no directory
/// others could write through — as the path that was checked
/// ([`crate::install::private_dir`]), which every later access goes through. Anyone who
/// could write there could show a false version or hide a real one.
/// `create` makes a missing one, private; reading never creates it.
fn dir(create: bool) -> Option<PathBuf> {
    let dir = base()?.join("gitignore-sync");
    if create && std::fs::symlink_metadata(&dir).is_err() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&dir).ok()?;
    }
    let meta = std::fs::symlink_metadata(&dir).ok()?;
    if !meta.is_dir() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no preconditions and cannot fail.
        let me = unsafe { libc::geteuid() };
        if meta.uid() != me || meta.mode() & 0o022 != 0 {
            return None;
        }
    }
    crate::install::private_dir(&dir).ok()
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The cached result. Missing, unreadable, oversized, not a plain file,
/// malformed, or in a directory that is not this user's alone: none.
pub fn read() -> Option<Cache> {
    let text = crate::io::read_plain(&dir(false)?.join(CACHE), READ_LIMIT)?;
    let cache: Cache = serde_json::from_slice(&text).ok()?;
    // Written only with a checked version, but the file is not this
    // binary's alone: anything else in it reads as no cache.
    crate::version::release_version(&cache.latest)?;
    Some(cache)
}

/// Record a lookup. Failing to is not worth an error: the cache only saves
/// a later lookup.
pub fn write(latest: &str) {
    let Some(dir) = dir(true) else { return };
    let cache = Cache {
        checked_at: now(),
        latest: latest.to_owned(),
    };
    let Ok(json) = serde_json::to_string(&cache) else {
        return;
    };
    let _ = replace(&dir.join(CACHE), json.as_bytes());
}

/// Replace `path` with `contents`: written to a file of its own beside it,
/// then renamed over it, so a reader never sees half a file. That file is
/// created exclusively under a fresh name — an entry already there, a
/// symlink included, is never written through — and only it is removed
/// when something fails.
fn replace(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    for attempt in 0..16 {
        let staged = dir.join(format!(
            ".{name}.{}.{nanos}.{attempt}.tmp",
            std::process::id()
        ));
        let mut options = OpenOptions::new();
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

/// A time read back from the cache or the attempt marker. One in the
/// future — a clock that was wrong, or a planted file — says nothing about
/// when the last lookup happened, so it counts as none.
fn past(seconds: u64) -> Option<u64> {
    (seconds <= now()).then_some(seconds)
}

/// When the last background refresh was reserved, in Unix seconds: the
/// marker's mtime, read without following a link.
fn attempted_at(dir: &Path) -> Option<u64> {
    let meta = std::fs::symlink_metadata(dir.join(ATTEMPT)).ok()?;
    if !meta.is_file() {
        return None;
    }
    let at = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    past(at.as_secs())
}

/// Whether a background refresh is due: neither the last lookup nor the
/// last attempt is a day old. An attempt that failed offline waits a day
/// like one that succeeded.
pub fn due() -> bool {
    let checked_at = read().and_then(|c| past(c.checked_at));
    let attempted = dir(false).and_then(|d| attempted_at(&d));
    let last = checked_at.into_iter().chain(attempted).max().unwrap_or(0);
    now().saturating_sub(last) >= REFRESH_EVERY
}

/// The environment variable that hands a reservation's claim to the one
/// refresh started for it.
pub const CLAIM_VAR: &str = "GITIGNORE_SYNC_REFRESH_CLAIM";

/// The one background refresh due now, claimed. While a reservation is
/// held, no other run can take one; once it is taken, none can for a day.
/// Its claim goes to the refresh it starts, which spends it ([`claim`]).
pub struct Reservation {
    attempt: PathBuf,
    claim: String,
    _lock: File,
}

impl Reservation {
    /// What the started refresh passes to [`claim`].
    pub fn claim(&self) -> &str {
        &self.claim
    }

    /// The refresh never started: give the day back, so the next run tries
    /// again instead of staying silent for a day.
    pub fn abandon(self) {
        let _ = std::fs::remove_file(&self.attempt);
    }
}

/// Claim the refresh, if one is due and nobody else is claiming it. Under a
/// lock that is only tried, never waited for, the due check runs again and
/// the attempt is recorded. Without a private cache directory, a lock or a
/// recorded attempt there is no reservation, and so no refresh: one that
/// could not be recorded would be started again by every run.
pub fn reserve() -> Option<Reservation> {
    let dir = dir(true)?;
    let lock = crate::io::open_plain(&dir.join(LOCK), true)?;
    lock.try_lock().ok()?;
    if !due() {
        return None;
    }
    let attempt = dir.join(ATTEMPT);
    let claim = fresh_claim();
    replace(&attempt, claim.as_bytes()).ok()?;
    Some(Reservation {
        attempt,
        claim,
        _lock: lock,
    })
}

/// A value no one can guess ahead of time: the process's random hash keys,
/// mixed with the time and the process id.
fn fresh_claim() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.write_u32(std::process::id());
    let high = hasher.finish();
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(high);
    format!("{high:016x}{:016x}", hasher.finish())
}

/// The prefix a spent claim leaves in the attempt marker.
const SPENT: &str = "spent ";

/// Spend the claim this process was started with, if it is the one the
/// latest reservation made, moments ago, and the cache is still stale. The
/// background refresh runs only then — once per reservation, not when
/// someone runs the hidden command by hand or starts it again. Under the
/// reservation lock, the marker is rewritten as spent, keeping the time
/// that holds the next refresh back for a day.
pub fn claim(claim: &str) -> bool {
    let Some(dir) = dir(false) else {
        return false;
    };
    let Some(lock) = crate::io::open_plain(&dir.join(LOCK), true) else {
        return false;
    };
    // Held only for moments: by the run that started this one until it
    // returns, or by another refresh spending its own claim.
    if lock.lock().is_err() {
        return false;
    }
    let attempt = dir.join(ATTEMPT);
    let Some(at) = attempted_at(&dir) else {
        return false;
    };
    let ours = crate::io::read_plain(&attempt, 64).is_some_and(|held| held == claim.as_bytes());
    let fresh = read()
        .and_then(|c| past(c.checked_at))
        .is_some_and(|checked| now().saturating_sub(checked) < REFRESH_EVERY);
    if !ours || claim.is_empty() || now().saturating_sub(at) > CLAIM_WINDOW || fresh {
        return false;
    }
    // The reservation's own time stays: it is what holds the next refresh
    // back for a day.
    let Ok(reserved) = std::fs::symlink_metadata(&attempt).and_then(|m| m.modified()) else {
        return false;
    };
    replace(&attempt, format!("{SPENT}{claim}").as_bytes()).is_ok()
        && crate::io::open_plain(&attempt, true).is_some_and(|f| f.set_modified(reserved).is_ok())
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

    /// A FIFO at a name is opened without waiting for a writer, and
    /// refused as no plain file; so is a link.
    #[test]
    fn opens_only_plain_files_and_never_waits() {
        let tmp = tempfile::tempdir().unwrap();
        let fifo = tmp.path().join("fifo");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a valid path; mkfifo only creates the node.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert!(crate::io::open_plain(&fifo, false).is_none());
        let file = tmp.path().join("file");
        std::fs::write(&file, "x").unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(crate::io::open_plain(&link, false).is_none());
        assert!(crate::io::open_plain(&file, false).is_some());
    }

    #[test]
    fn a_time_in_the_future_is_no_time() {
        assert_eq!(past(now() + 3600), None);
        assert_eq!(past(5), Some(5));
    }
}
