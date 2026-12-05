use std::io::ErrorKind;

use std::ffi::OsStr;

use crate::js;

/// A path for a message, each byte that is not UTF-8 spelled `\xFF`.
pub fn escape(path: &OsStr) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for chunk in path.as_encoded_bytes().utf8_chunks() {
        out.push_str(chunk.valid());
        for byte in chunk.invalid() {
            let _ = write!(out, "\\x{byte:02X}");
        }
    }
    out
}

/// Why a repository path is neither read nor written: it has no exact UTF-8
/// spelling, and a lossy one would name another file. `shown` is [`escape`]d.
pub fn not_utf8(shown: &str) -> String {
    format!(
        "{shown} is not valid UTF-8 — gitignore-sync reads and writes only paths it can spell exactly."
    )
}

fn refused(path: &OsStr) -> std::io::Error {
    std::io::Error::new(ErrorKind::InvalidInput, not_utf8(&escape(path)))
}

/// A repository directory as given on the command line, refused where it or
/// the directory it resolves to has no exact UTF-8 spelling.
pub fn repo_dir(arg: &OsStr) -> std::io::Result<String> {
    let dir = arg.to_str().ok_or_else(|| refused(arg))?;
    js::resolve(dir).map_err(|raw| refused(&raw))?;
    Ok(dir.to_owned())
}

pub fn gitignore_path(dir: &str) -> std::io::Result<String> {
    let base = if dir.starts_with('/') {
        dir.to_owned()
    } else {
        js::resolve(dir).map_err(|raw| refused(&raw))?
    };
    Ok(js::join(&base, ".gitignore"))
}

/// The error with the operation and the path it failed on, as Node's carry.
fn at(op: &str, path: &str, e: std::io::Error) -> std::io::Error {
    std::io::Error::new(e.kind(), format!("could not {op} {path}: {e}"))
}

/// Read as UTF-8 the way Node does: invalid bytes become U+FFFD.
pub fn read_text(path: &str) -> std::io::Result<String> {
    std::fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .map_err(|e| at("read", path, e))
}

/// A missing `.gitignore` reads as empty — that is `init`'s first-run case.
pub fn read_gitignore(dir: &str) -> std::io::Result<String> {
    let path = gitignore_path(dir)?;
    spelled_target(&path).map_err(|e| at("read", &path, e))?;
    match read_text(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

/// Hold this until the write is done: two gitignore-sync runs on one
/// directory take turns from their last read to their rename, so the later
/// one sees the earlier one's result instead of overwriting it. An advisory
/// lock on the directory, so it covers a `.gitignore` that does not exist
/// yet. A file system without locks writes unlocked, as before.
pub fn lock_dir(dir: &str) -> std::io::Result<Option<std::fs::File>> {
    let path = gitignore_path(dir)?;
    let parent = js::dirname(&path);
    // Named after the file it is for: that is what the user asked to write.
    let handle = std::fs::File::open(&parent).map_err(|e| at("write", &path, e))?;
    match handle.lock() {
        Ok(()) => Ok(Some(handle)),
        Err(e) if e.kind() == ErrorKind::Unsupported => Ok(None),
        Err(e) => Err(at("lock", &parent, e)),
    }
}

/// The file a write to `path` lands in: `path` itself, or the file at the
/// end of its symlink chain — which may not exist yet, as a plain write
/// through a dangling link would create it.
/// As many links as Linux follows on one path (`MAXSYMLINKS`).
const MAX_LINKS: usize = 40;

fn link_target(path: &str) -> std::io::Result<std::path::PathBuf> {
    let mut target = std::path::PathBuf::from(path);
    let mut followed = 0;
    loop {
        match std::fs::symlink_metadata(&target) {
            Ok(m) if m.file_type().is_symlink() => {
                if followed == MAX_LINKS {
                    return Err(std::io::Error::other("too many levels of symbolic links"));
                }
                followed += 1;
                let next = std::fs::read_link(&target)?;
                let base = target.parent().unwrap_or(std::path::Path::new("/"));
                target = base.join(next);
            }
            Ok(_) => return Ok(target),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(target),
            Err(e) => return Err(e),
        }
    }
}

/// Where the kernel lands for `path`: its canonical path, or, where nothing
/// is there yet, the canonical directory the end of its link chain names
/// plus that last name.
fn canonical(path: &str) -> std::io::Result<std::path::PathBuf> {
    match std::fs::canonicalize(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let target = link_target(path)?;
            let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else {
                return Err(e);
            };
            Ok(std::fs::canonicalize(parent)?.join(name))
        }
        other => other,
    }
}

/// The [`escape`]d canonical target of `path`, where it has no exact UTF-8
/// spelling: the same rule as [`spelled_target`], for a file found by a walk.
pub fn unspellable_target(path: &str) -> Option<String> {
    canonical(path)
        .ok()
        .filter(|target| target.to_str().is_none())
        .map(|target| escape(target.as_os_str()))
}

/// Refuse the `.gitignore` at `path` before it is read, created or replaced
/// when the file it ends up as has no exact UTF-8 spelling. Every hop counts,
/// directory links inside a link's target included, because the canonical
/// path is checked; what is opened stays `path`. Where no canonical path can
/// be formed (longer than `PATH_MAX`, say), only a symlinked `.gitignore` is
/// refused: a plain one is the file the path names.
pub fn spelled_target(path: &str) -> std::io::Result<()> {
    match canonical(path) {
        Ok(target) if target.to_str().is_some() => Ok(()),
        Ok(target) => Err(refused(target.as_os_str())),
        Err(e) => {
            let linked = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
            if linked {
                Err(std::io::Error::new(
                    e.kind(),
                    format!("cannot resolve the link to check that its target is valid UTF-8: {e}"),
                ))
            } else {
                Ok(())
            }
        }
    }
}

/// Replace the `.gitignore` in one step: written in full beside it, then
/// renamed over it, so an interrupted run leaves the old file, never half of
/// the new one. A symlinked `.gitignore` keeps its link: the file it points
/// to is the one replaced, or created when the link dangles. An existing
/// file keeps its permissions from the moment the new one is created, and
/// one this user may not write stays as it is — the rename would otherwise
/// get past a read-only file in a writable directory.
pub fn write_gitignore(dir: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let path = gitignore_path(dir)?;
    spelled_target(&path).map_err(|e| at("write", &path, e))?;
    let target = link_target(&path).map_err(|e| at("write", &path, e))?;
    let existing = match std::fs::metadata(&target) {
        Ok(m) => {
            // The same access a direct write needed, without changing a byte.
            std::fs::OpenOptions::new()
                .write(true)
                .open(&target)
                .map_err(|e| at("write", &path, e))?;
            Some(m.permissions())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(at("write", &path, e)),
    };
    let dir_of = target.parent().unwrap_or(std::path::Path::new("."));
    let mut staged = None;
    for attempt in 0..16 {
        let candidate = dir_of.join(format!(
            ".gitignore-sync.{}.{attempt}.tmp",
            std::process::id()
        ));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(permissions) = &existing {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            options.mode(permissions.mode() & 0o777);
        }
        match options.open(&candidate) {
            Ok(file) => {
                staged = Some((candidate, file));
                break;
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(at("write", &path, e)),
        }
    }
    let Some((staged, mut file)) = staged else {
        return Err(at("write", &path, ErrorKind::AlreadyExists.into()));
    };
    let result = (|| {
        file.write_all(text.as_bytes())?;
        if let Some(permissions) = existing {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        std::fs::rename(&staged, &target)
    })();
    if result.is_err() {
        // Only the file this run created.
        let _ = std::fs::remove_file(&staged);
    }
    result.map_err(|e| at("write", &path, e))
}

/// Open `path` without following a link at its name and without waiting: a
/// FIFO planted there must not hold a command up. Only a plain file comes
/// back. With `write`, a missing file is created, private to this user.
pub fn open_plain(path: &std::path::Path, write: bool) -> Option<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    if write {
        options.write(true).create(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .mode(0o600);
    }
    let file = options.open(path).ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// A small plain file's bytes ([`open_plain`]), or none when it is not one
/// or weighs more than `limit`: for files outside the repository a command
/// only glances at, such as the update cache or a manifest above the binary.
pub fn read_plain(path: &std::path::Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = open_plain(path, false)?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}
