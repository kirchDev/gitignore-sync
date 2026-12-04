//! Every `.gitignore` at or below a root, classified before anything acts on it.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::gitignore::markers::is_outer_start;
use crate::io::read_text;
use crate::js::{self, locale_compare, trim};
use crate::templates::{current_template, stack_order};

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
}

/// Directory names never descended into, derived from the templates: a stack
/// that ignores a build directory is exactly a stack whose output must not be
/// scanned, so the list maintains itself.
pub fn skip_directories() -> HashSet<String> {
    let mut skip = HashSet::from([".git".to_owned()]);
    for stack in stack_order() {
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

/// `/^#\s*region\s+gitignore-sync\s*$/m`.
fn has_region(text: &str) -> bool {
    text.split('\n')
        .any(|l| is_outer_start(l.strip_suffix('\r').unwrap_or(l)))
}

fn classify(rel: &str, text: Option<&str>) -> FoundKind {
    let Some(text) = text else {
        return FoundKind::Plain;
    };
    if has_region(text) {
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
}

impl Default for Options {
    fn default() -> Self {
        Self {
            recursive: false,
            max_depth: 12,
        }
    }
}

/// Every `.gitignore` at or below `root`. Non-recursive returns at most the
/// root's own file.
pub fn find_gitignores(root: &str, options: &Options) -> Vec<Found> {
    let mut found = Vec::new();
    walk(root, "", 0, &skip_directories(), options, &mut found);
    found.sort_by(|a, b| locale_compare(&a.relative, &b.relative));
    found
}

fn walk(
    dir: &str,
    rel_dir: &str,
    depth: u32,
    inherited: &HashSet<String>,
    options: &Options,
    found: &mut Vec<Found>,
) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let entries: Vec<(String, fs::FileType)> = read
        .flatten()
        .filter_map(|e| {
            Some((
                e.file_name().to_string_lossy().into_owned(),
                e.file_type().ok()?,
            ))
        })
        .collect();

    let mut here: Option<HashSet<String>> = None;
    if entries
        .iter()
        .any(|(name, t)| name == ".gitignore" && t.is_file())
    {
        let file = js::join(dir, ".gitignore");
        let relative = if rel_dir.is_empty() {
            ".gitignore".to_owned()
        } else {
            format!("{rel_dir}/.gitignore")
        };
        let text = read_text(&file).ok();
        found.push(Found {
            kind: classify(&relative, text.as_deref()),
            file,
            relative,
        });
        // What this file ignores applies to everything below it.
        if let Some(text) = text {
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
        if !kind.is_dir() || here.contains(name) {
            continue;
        }
        let child = js::join(dir, name);
        // A directory holding its own `.git` is a separate repository — a
        // submodule, a vendored checkout, or an agent worktree.
        if Path::new(&child).join(".git").exists() {
            continue;
        }
        let rel = if rel_dir.is_empty() {
            name.clone()
        } else {
            format!("{rel_dir}/{name}")
        };
        walk(&child, &rel, depth + 1, here, options, found);
    }
}
