//! The JavaScript semantics the former TypeScript implementation relied on,
//! spelled out so files it wrote come out byte-identical now:
//! `String.prototype.trim`, regex `\s` and `\w`, pathe's path handling and
//! ICU's `localeCompare`.

use std::cmp::Ordering;

/// ECMAScript WhiteSpace + LineTerminator — what `trim()` and `\s` strip.
/// Not Rust's `char::is_whitespace`: that one takes U+0085 and leaves U+FEFF.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// ECMAScript's LineTerminator: where `.` stops and a multiline `^`/`$` match.
pub fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Regex `\w` without the `u` flag: ASCII only.
pub fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn trim_start(s: &str) -> &str {
    s.trim_start_matches(is_space)
}

pub fn is_blank(s: &str) -> bool {
    trim(s).is_empty()
}

pub fn is_comment(s: &str) -> bool {
    trim_start(s).starts_with('#')
}

/// `split('\n')`, as JavaScript does it: an empty string yields `[""]`.
pub fn split_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
}

// ── paths (pathe) ──────────────────────────────────────────────────────────

/// pathe's `normalize`: resolve `.` and `..` lexically, keep a trailing slash.
pub fn normalize(path: &str) -> String {
    // Split at `/` and joined with it, valid UTF-8 stays valid UTF-8.
    String::from_utf8(normalize_bytes(path.as_bytes())).expect("segments of a str")
}

/// [`normalize`] over a path's bytes, for one that may not be UTF-8.
fn normalize_bytes(path: &[u8]) -> Vec<u8> {
    if path.is_empty() {
        return b".".to_vec();
    }
    let absolute = path.starts_with(b"/");
    let trailing = path.ends_with(b"/");
    let mut out: Vec<&[u8]> = Vec::new();
    for seg in path.split(|&b| b == b'/') {
        match seg {
            b"" | b"." => {}
            b".." => {
                if out.last().is_some_and(|last| *last != b"..") {
                    out.pop();
                } else if !absolute {
                    out.push(b"..");
                }
            }
            s => out.push(s),
        }
    }
    let mut s = out.join(&b'/');
    if s.is_empty() {
        return if absolute {
            b"/".to_vec()
        } else if trailing {
            b"./".to_vec()
        } else {
            b".".to_vec()
        };
    }
    if trailing {
        s.push(b'/');
    }
    if absolute {
        s.insert(0, b'/');
    }
    s
}

/// pathe's `join`.
pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        return normalize(b);
    }
    if b.is_empty() {
        return normalize(a);
    }
    let joined = match (a.ends_with('/'), b.starts_with('/')) {
        (true, true) => format!("{a}{}", &b[1..]),
        (true, false) | (false, true) => format!("{a}{b}"),
        (false, false) => format!("{a}/{b}"),
    };
    normalize(&joined)
}

/// pathe's `resolve` for one argument, against the working directory. A
/// result that is not valid UTF-8 comes back as the error, unspelled: a
/// lossy string would name another directory.
pub fn resolve(path: &str) -> Result<String, std::ffi::OsString> {
    if path.starts_with('/') {
        return Ok(trim_trailing(normalize(path)));
    }
    let cwd = std::env::current_dir().map_or_else(|_| ".".into(), |p| p.into_os_string());
    let mut joined = cwd.into_encoded_bytes();
    joined.push(b'/');
    joined.extend_from_slice(path.as_bytes());
    let mut resolved = normalize_bytes(&joined);
    while resolved.len() > 1 && resolved.ends_with(b"/") {
        resolved.pop();
    }
    String::from_utf8(resolved).map_err(|e| {
        // SAFETY: an OS string's bytes, joined with and split at the ASCII
        // `/` only, which the encoding allows.
        unsafe { std::ffi::OsString::from_encoded_bytes_unchecked(e.into_bytes()) }
    })
}

fn trim_trailing(mut s: String) -> String {
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

/// pathe's `basename`: the last non-empty segment.
pub fn basename(path: &str) -> &str {
    path.split('/').rev().find(|s| !s.is_empty()).unwrap_or("")
}

/// pathe's `dirname` for the relative paths a scan produces.
pub fn dirname(path: &str) -> String {
    let p = path.strip_suffix('/').unwrap_or(path);
    match p.rsplit_once('/') {
        Some(("", _)) => "/".into(),
        Some((dir, _)) => dir.into(),
        None => ".".into(),
    }
}

// ── collation (ICU root, as `localeCompare` uses it) ───────────────────────

/// ICU's order for the ASCII punctuation, before digits and letters.
const PUNCTUATION: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

fn primary(c: char) -> (u8, u32) {
    if is_space(c) {
        return (0, c as u32);
    }
    if let Some(i) = PUNCTUATION.find(c) {
        return (1, i as u32);
    }
    if c.is_ascii_digit() {
        return (2, c as u32);
    }
    if c.is_alphabetic() {
        return (3, c.to_lowercase().next().unwrap_or(c) as u32);
    }
    (4, c as u32)
}

/// An approximation of `a.localeCompare(b)` good for paths and patterns:
/// punctuation before digits before letters, case-insensitive first, then
/// lowercase before uppercase.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    a.chars()
        .map(primary)
        .cmp(b.chars().map(primary))
        .then_with(|| {
            a.chars()
                .map(|c| c.is_uppercase())
                .cmp(b.chars().map(|c| c.is_uppercase()))
        })
        .then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_like_pathe() {
        assert_eq!(join(".", ".gitignore"), ".gitignore");
        assert_eq!(join("../x/", ".gitignore"), "../x/.gitignore");
        assert_eq!(join("./a", "b"), "a/b");
        assert_eq!(join("/a/b/../c", ".gitignore"), "/a/c/.gitignore");
        assert_eq!(basename("../foo/"), "foo");
        assert_eq!(basename("."), ".");
        assert_eq!(dirname("apps/web/.gitignore"), "apps/web");
    }

    #[test]
    fn collates_like_icu() {
        let mut v = vec!["B", "a", ".x", "_y", "-z", "a/b", "a-b", "a.b", "10", "9"];
        v.sort_by(|a, b| locale_compare(a, b));
        assert_eq!(
            v,
            ["_y", "-z", ".x", "10", "9", "a", "a-b", "a.b", "a/b", "B"]
        );
    }

    #[test]
    fn trims_like_javascript() {
        assert_eq!(trim("\u{FEFF} a \r"), "a");
        assert_eq!(trim("\u{85}a"), "\u{85}a");
    }
}
