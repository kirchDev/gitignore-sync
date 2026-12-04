use std::io::ErrorKind;

use crate::js;

pub fn gitignore_path(dir: &str) -> String {
    let base = if dir.starts_with('/') {
        dir.to_owned()
    } else {
        js::resolve(dir)
    };
    js::join(&base, ".gitignore")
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
    match read_text(&gitignore_path(dir)) {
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
    let path = gitignore_path(dir);
    let parent = js::dirname(&path);
    // Named after the file it is for: that is what the user asked to write.
    let handle = std::fs::File::open(&parent).map_err(|e| at("write", &path, e))?;
    match handle.lock() {
        Ok(()) => Ok(Some(handle)),
        Err(e) if e.kind() == ErrorKind::Unsupported => Ok(None),
        Err(e) => Err(at("lock", &parent, e)),
    }
}

/// Replace the `.gitignore` in one step: written in full beside it, then
/// renamed over it, so an interrupted run leaves the old file, never half of
/// the new one. A symlinked `.gitignore` keeps its link: the file it points
/// to is the one replaced. An existing file keeps its permissions.
pub fn write_gitignore(dir: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let path = gitignore_path(dir);
    let link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
    let target = if link {
        std::fs::canonicalize(&path).map_err(|e| at("write", &path, e))?
    } else {
        std::path::PathBuf::from(&path)
    };
    let permissions = std::fs::metadata(&target).ok().map(|m| m.permissions());
    let staged = target.with_file_name(format!(".gitignore-sync.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        if let Some(permissions) = permissions {
            std::fs::set_permissions(&staged, permissions)?;
        }
        std::fs::rename(&staged, &target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    result.map_err(|e| at("write", &path, e))
}
