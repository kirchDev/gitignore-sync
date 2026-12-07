//! Every `.gitignore` at or below a root, classified before anything acts on it.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::gitignore::markers::has_outer_start;
use crate::io::{escape, read_text, unspellable_target};
use crate::js::{self, locale_compare, trim};
use crate::templates::{curated_stacks, current_template};

/// Why a `.gitignore` found below the root is what it is.
///
/// - `managed` — carries a gitignore-sync region already.
/// - `keeper` — exists only to hold an otherwise empty directory in git
///   (`*` plus `!.gitignore`). Owned by a framework.
/// - `framework` — a stub at a path a framework owns (Laravel's `storage/`,
///   husky's `.husky/`).
/// - `plain` — an ordinary `.gitignore`. The only kind worth a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FoundKind {
    Managed,
    Keeper,
    Framework,
    Plain,
}

impl FoundKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Managed => "managed",
            Self::Keeper => "keeper",
            Self::Framework => "framework",
            Self::Plain => "plain",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The root as given, joined with the path below it.
    pub file: String,
    /// Path relative to the root the scan started at.
    pub relative: String,
    pub kind: FoundKind,
    /// Below a directory name that is not valid UTF-8, or reached through
    /// an alias to one: its canonical target has no exact spelling. `file`
    /// then spells that target for messages only ([`escape`]d); nothing
    /// reads or writes the file by it.
    pub unspellable: bool,
}

/// Directory names never descended into, derived from the curated templates
/// (an imported one names `lib/` or `bin/` as readily as build output): a stack
/// that ignores a build directory is exactly a stack whose output must not be
/// scanned, so the list maintains itself.
pub fn skip_directories() -> HashSet<String> {
    let mut skip = HashSet::from([".git".to_owned()]);
    for stack in curated_stacks() {
        for line in current_template(stack).map_or(&[][..], |t| t.lines) {
            add_directory_name(&mut skip, line);
        }
    }
    skip
}

/// Only a bare name qualifies: no globs, and no path either. Taking the last
/// segment of `/public/build` would skip every `build/` in the tree —
/// including the Laravel stubs a recursive scan is supposed to label.
fn add_directory_name(skip: &mut HashSet<String>, line: &str) {
    let raw = trim(line);
    if raw.is_empty() || raw.starts_with('#') || raw.starts_with('!') {
        return;
    }
    let name = raw.trim_start_matches('/').trim_end_matches('/');
    if name.is_empty() || name.contains(['*', '?', '[', ']', '/']) {
        return;
    }
    skip.insert(name.to_owned());
}

/// What a `.gitignore` says not to look at: a directory the repository itself
/// ignores is generated, so a scan has no business walking into it.
pub fn ignored_directories(text: &str) -> HashSet<String> {
    let mut skip = HashSet::new();
    for line in text.split('\n') {
        add_directory_name(&mut skip, line);
    }
    skip
}

/// Matched against any position in the path, so a package inside a monorepo
/// is recognised as readily as a root one.
const FRAMEWORK_PATHS: &[&str] = &["storage", "bootstrap/cache", ".husky"];

fn patterns(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

/// Laravel's `database/.gitignore`, recognised by path **and** content: the
/// skeleton ships it holding exactly `*.sqlite*`.
fn is_laravel_database_stub(rel: &str, text: &str) -> bool {
    let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
    (dir == "database" || dir.ends_with("/database")) && patterns(text) == ["*.sqlite*"]
}

fn under_framework_path(rel: &str) -> bool {
    // The directory part with its trailing slash; empty at the root.
    let dir = rel
        .rsplit_once('/')
        .map_or(String::new(), |(d, _)| format!("{d}/"));
    FRAMEWORK_PATHS.iter().any(|p| {
        let p = format!("{p}/");
        dir.starts_with(&p) || dir.contains(&format!("/{p}"))
    })
}

/// It ignores everything and un-ignores itself. Recognised by content, so it
/// holds for any framework that uses the idiom.
pub fn is_directory_keeper(text: &str) -> bool {
    let lines = patterns(text);
    lines.iter().any(|l| *l == "*" || *l == "*.*") && lines.contains(&"!.gitignore")
}

fn classify(rel: &str, text: Option<&str>) -> FoundKind {
    let Some(text) = text else {
        return FoundKind::Plain;
    };
    if has_outer_start(text) {
        FoundKind::Managed
    } else if is_directory_keeper(text) {
        FoundKind::Keeper
    } else if under_framework_path(rel) || is_laravel_database_stub(rel, text) {
        FoundKind::Framework
    } else {
        FoundKind::Plain
    }
}

pub struct Options {
    pub recursive: bool,
    pub max_depth: u32,
    /// Read a file below a name that is not valid UTF-8, to classify it.
    /// Only `check --recursive` needs to, to fail on a managed one; unread,
    /// such a file is listed as `plain`.
    pub read_unspellable: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            recursive: false,
            max_depth: 12,
            read_unspellable: false,
        }
    }
}

/// Every `.gitignore` at or below `root`. Non-recursive returns at most the
/// root's own file.
pub fn find_gitignores(root: &str, options: &Options) -> Vec<Found> {
    let mut found = Vec::new();
    // Lexically, as every file below it is joined and as the root was
    // checked: `link/..` is the directory holding `link`, not the parent of
    // wherever `link` points.
    let root = js::normalize(root);
    let at = At {
        path: PathBuf::from(&root),
        spelled: Some(root),
        relative: String::new(),
    };
    walk(&at, 0, &skip_directories(), options, &mut found);
    found.sort_by(|a, b| locale_compare(&a.relative, &b.relative));
    found
}

/// A directory a walk is in.
struct At {
    /// What the walk reads, raw.
    path: PathBuf,
    /// Its exact spelling, as the root was given; none below a name that is
    /// not valid UTF-8.
    spelled: Option<String>,
    /// Relative to the root, for messages; escaped where `spelled` is none.
    relative: String,
}

impl At {
    fn child(&self, name: &OsString) -> Self {
        let shown = name.to_str().map_or_else(|| escape(name), str::to_owned);
        let relative = if self.relative.is_empty() {
            shown
        } else {
            format!("{}/{shown}", self.relative)
        };
        match (&self.spelled, name.to_str()) {
            (Some(dir), Some(name)) => {
                let spelled = js::join(dir, name);
                Self {
                    path: PathBuf::from(&spelled),
                    spelled: Some(spelled),
                    relative,
                }
            }
            // Descended into by its raw path, never by a lossy spelling.
            _ => Self {
                path: self.path.join(name),
                spelled: None,
                relative,
            },
        }
    }
}

fn walk(
    at: &At,
    depth: u32,
    inherited: &HashSet<String>,
    options: &Options,
    found: &mut Vec<Found>,
) {
    let Ok(read) = fs::read_dir(&at.path) else {
        return;
    };
    let entries: Vec<(OsString, fs::FileType)> = read
        .flatten()
        .filter_map(|e| Some((e.file_name(), e.file_type().ok()?)))
        .collect();

    let mut here: Option<HashSet<String>> = None;
    if entries
        .iter()
        .any(|(name, t)| name == ".gitignore" && t.is_file())
    {
        let relative = if at.relative.is_empty() {
            ".gitignore".to_owned()
        } else {
            format!("{}/.gitignore", at.relative)
        };
        let read_raw = |path: &Path| {
            options
                .read_unspellable
                .then(|| fs::read(path).ok())
                .flatten()
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        };
        let (file, text, unspellable) = match &at.spelled {
            Some(dir) => {
                let file = js::join(dir, ".gitignore");
                // Spelled here, but an alias may lead where nothing is: the
                // canonical target decides, as for a single file.
                match unspellable_target(&file) {
                    None => {
                        let text = read_text(&file).ok();
                        (file, text, false)
                    }
                    Some(shown) => (shown, read_raw(Path::new(&file)), true),
                }
            }
            None => {
                // Resolved by its raw path before it is escaped, so every raw
                // component the file ends up under is shown.
                let path = at.path.join(".gitignore");
                let target = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                (escape(target.as_os_str()), read_raw(&path), true)
            }
        };
        found.push(Found {
            // A refused file is read for its marker only: managed or plain.
            kind: if unspellable && !text.as_deref().is_some_and(has_outer_start) {
                FoundKind::Plain
            } else {
                classify(&relative, text.as_deref())
            },
            file,
            relative,
            unspellable,
        });
        // What this file ignores applies to everything below it — unless it
        // was refused: read only to classify it, it decides nothing.
        if let Some(text) = text.filter(|_| !unspellable) {
            let mut set = inherited.clone();
            set.extend(ignored_directories(&text));
            here = Some(set);
        }
    }
    let here = here.as_ref().unwrap_or(inherited);

    if !options.recursive || depth >= options.max_depth {
        return;
    }
    for (name, kind) in &entries {
        if !kind.is_dir() || name.to_str().is_some_and(|n| here.contains(n)) {
            continue;
        }
        let child = at.child(name);
        // A directory holding its own `.git` is a separate repository — a
        // submodule, a vendored checkout, or an agent worktree.
        if child.path.join(".git").exists() {
            continue;
        }
        walk(&child, depth + 1, here, options, found);
    }
}
