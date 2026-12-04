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

/// Read as UTF-8 the way Node does: invalid bytes become U+FFFD.
pub fn read_text(path: &str) -> std::io::Result<String> {
    std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// A missing `.gitignore` reads as empty — that is `init`'s first-run case.
pub fn read_gitignore(dir: &str) -> std::io::Result<String> {
    match read_text(&gitignore_path(dir)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

pub fn write_gitignore(dir: &str, text: &str) -> std::io::Result<()> {
    std::fs::write(gitignore_path(dir), text)
}
