//! One `detect(dir)` pass over two fingerprint tables: the curated stacks' here,
//! the imported ones' in `src/fingerprints.rs`.

use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::discover::ignored_directories;
use crate::fingerprints::{Sign, imported};
use crate::js::is_word;
use crate::templates::stack_order;

/// Where a signal comes from, and therefore how much it may decide on its own.
///
/// - `Repo` — a committed marker (`package.json`, `go.mod`, a `*.tf` file). It
///   describes the project, so it holds for everyone who clones.
/// - `Machine` — the checkout or the machine running the command: a
///   `.vscode/` directory, `$EDITOR`, the platform. It describes one keyboard.
/// - `Hint` — a committed file that points at the stack without settling it:
///   other tools use the file too, or the template ignores files projects
///   commit (`dart` ignores `*.js`). It is named, and taken only when picked.
///
/// The distinction decides whether a signal may write the header **without a
/// human confirming it**, and only `Repo` may: the header is committed, so a CI
/// runner's platform must not end up claiming something for the whole team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Repo,
    Machine,
    Hint,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub stack: &'static str,
    pub source: Source,
}

/// The machine a detection runs on, passed in so tests need not mutate the
/// process environment.
#[derive(Debug, Clone)]
pub struct Machine {
    /// Node's `process.platform` spelling: `linux`, `darwin`, `win32`.
    pub platform: &'static str,
    /// `$VISUAL`, else `$EDITOR`, else empty.
    pub editor: String,
}

impl Machine {
    pub fn current() -> Self {
        let platform = if cfg!(target_os = "macos") {
            "darwin"
        } else if cfg!(windows) {
            "win32"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else {
            std::env::consts::OS
        };
        // `??`, not `||`: a set-but-empty `$VISUAL` wins over `$EDITOR`.
        let editor = std::env::var_os("VISUAL")
            .or_else(|| std::env::var_os("EDITOR"))
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self { platform, editor }
    }
}

/// A curated stack's evidence.
#[derive(Default)]
struct Fingerprint {
    source: Option<Source>,
    /// Always found; `core` alone uses this.
    always: bool,
    /// Any of these existing in the directory is enough.
    files: &'static [&'static str],
    /// `files` count only as files: a directory of that name proves nothing.
    files_only: bool,
    /// Or any file matching this, at the root or one level below it.
    pattern: Option<fn(&str) -> bool>,
    /// A pattern match only counts with one of these in the same directory.
    beside: &'static [&'static str],
    /// Directories this stack's pattern never descends into, beyond `SKIP`.
    skip: &'static [&'static str],
    /// Or the platform running the command.
    platform: Option<&'static str>,
    /// Or `$VISUAL` / `$EDITOR` naming one of these as a whole word.
    editor: &'static [&'static str],
}

/// Never descended into. `examples/` on purpose: a `.tf` file shown as
/// documentation is not a workspace that produces state.
const SKIP: &[&str] = &[
    ".git",
    "node_modules",
    "vendor",
    "dist",
    "coverage",
    "examples",
    "testdata",
    "fixtures",
];

/// Not descended into for an imported stack either: a script or a page in one
/// of these says nothing about what the repository builds.
const SKIP_IMPORTED: &[&str] = &[
    "demo", "demos", "doc", "docs", "example", "sample", "samples", "test", "tests",
];

/// `<base>.[cm]?[jt]s`.
fn js_config(name: &str, base: &str) -> bool {
    name.strip_prefix(base)
        .is_some_and(|ext| matches!(ext, "js" | "ts" | "cjs" | "cts" | "mjs" | "mts"))
}

fn fingerprint(stack: &str) -> Option<Fingerprint> {
    use Source::{Machine, Repo};
    let repo = Some(Repo);
    let machine = Some(Machine);
    let print = match stack {
        "core" => Fingerprint {
            source: repo,
            always: true,
            ..Default::default()
        },
        // Any repo an agent has run in has the directory; proposing the stack
        // there is what keeps settings.local.json out of a branch.
        "agents" => Fingerprint {
            source: repo,
            files: &[".claude", ".codex", ".opencode"],
            ..Default::default()
        },
        "git" => Fingerprint {
            source: repo,
            files: &[".git"],
            ..Default::default()
        },
        "node" => Fingerprint {
            source: repo,
            files: &["package.json"],
            ..Default::default()
        },
        "turborepo" => Fingerprint {
            source: repo,
            files: &["turbo.json"],
            ..Default::default()
        },
        // Root `Cargo.toml` only — see the template.
        "rust" => Fingerprint {
            source: repo,
            files: &["Cargo.toml"],
            ..Default::default()
        },
        "gradle" => Fingerprint {
            source: repo,
            pattern: Some(|n| {
                matches!(
                    n,
                    "build.gradle" | "build.gradle.kts" | "settings.gradle" | "settings.gradle.kts"
                )
            }),
            ..Default::default()
        },
        "playwright" => Fingerprint {
            source: repo,
            pattern: Some(|n| js_config(n, "playwright.config.")),
            ..Default::default()
        },
        "storybook" => Fingerprint {
            source: repo,
            files: &[".storybook"],
            ..Default::default()
        },
        "php" => Fingerprint {
            source: repo,
            files: &["composer.json"],
            ..Default::default()
        },
        "laravel" => Fingerprint {
            source: repo,
            files: &["artisan"],
            ..Default::default()
        },
        // Published by `octane:install`, whichever server the repo picks.
        "octane" => Fingerprint {
            source: repo,
            files: &["config/octane.php"],
            ..Default::default()
        },
        "go" => Fingerprint {
            source: repo,
            files: &["go.mod"],
            ..Default::default()
        },
        // A pattern: an Ansible repo keeps `requirements.txt` in `ansible/`.
        // Not `docs/`: doc builders keep their requirements there.
        "python" => Fingerprint {
            source: repo,
            pattern: Some(|n| matches!(n, "pyproject.toml" | "requirements.txt" | "setup.py")),
            skip: &["docs"],
            ..Default::default()
        },
        "tofu" => Fingerprint {
            source: repo,
            pattern: Some(|n| {
                n.ends_with(".tf") || n.ends_with(".tofu") || n == ".terraform.lock.hcl"
            }),
            ..Default::default()
        },
        // A chart at the root or one level down; a chart repository keeping
        // each chart in `charts/<name>/` declares the stack by hand.
        "helm" => Fingerprint {
            source: repo,
            pattern: Some(|n| n == "Chart.yaml"),
            ..Default::default()
        },
        "nuxt" => Fingerprint {
            source: repo,
            pattern: Some(|n| js_config(n, "nuxt.config.")),
            ..Default::default()
        },
        // Only beside an `index.html`, the entry every Vite app has and a
        // library or CLI built with Vite does not.
        "vite" => Fingerprint {
            source: repo,
            pattern: Some(|n| js_config(n, "vite.config.")),
            beside: &["index.html"],
            ..Default::default()
        },
        "tauri" => Fingerprint {
            source: repo,
            files: &["src-tauri"],
            ..Default::default()
        },
        // `.env.example` is the committed marker; `.env` is what the stack
        // keeps out, present on a machine that already ran the setup.
        "dotenv" => Fingerprint {
            source: repo,
            files: &[".env.example", ".env"],
            ..Default::default()
        },
        "tituskirch-skills" => Fingerprint {
            source: repo,
            files: &[".tituskirch-skills.json"],
            files_only: true,
            ..Default::default()
        },
        "vscode" => Fingerprint {
            source: machine,
            files: &[".vscode"],
            ..Default::default()
        },
        "intellij" => Fingerprint {
            source: machine,
            files: &[".idea"],
            ..Default::default()
        },
        "vim" => Fingerprint {
            source: machine,
            editor: &["vi", "vim", "nvim"],
            ..Default::default()
        },
        "macos" => Fingerprint {
            source: machine,
            platform: Some("darwin"),
            ..Default::default()
        },
        "windows" => Fingerprint {
            source: machine,
            platform: Some("win32"),
            ..Default::default()
        },
        "linux" => Fingerprint {
            source: machine,
            platform: Some("linux"),
            ..Default::default()
        },
        _ => return None,
    };
    Some(print)
}

/// The names in the root and one level below it, read once for every stack.
///
/// One level, because a Terraform repo keeps its stacks in `tofu/` or
/// `terraform/` — and because going deeper starts finding other people's
/// examples.
struct Tree {
    root: PathBuf,
    /// The root first, then each directory below it.
    listings: Vec<Listing>,
    /// Directories the repository's own `.gitignore` names: what is in them
    /// is generated, and no evidence of an imported stack.
    ignored: HashSet<String>,
}

struct Listing {
    /// The directory's name; empty for the root.
    name: String,
    path: PathBuf,
    /// Each entry, and whether it is a directory.
    entries: Vec<(String, bool)>,
}

impl Tree {
    fn read(root: &Path) -> Self {
        let mut listings = vec![Listing::read(String::new(), root.to_owned())];
        let below: Vec<Listing> = listings[0]
            .entries
            .iter()
            .filter(|(name, is_dir)| {
                *is_dir && !name.starts_with('.') && !SKIP.contains(&name.as_str())
            })
            .map(|(name, _)| Listing::read(name.clone(), root.join(name)))
            .collect();
        listings.extend(below);
        let ignored = fs::read(root.join(".gitignore")).unwrap_or_default();
        Self {
            root: root.to_owned(),
            listings,
            ignored: ignored_directories(&String::from_utf8_lossy(&ignored)),
        }
    }

    fn without<'a>(&'a self, skip: &'a [&str]) -> impl Iterator<Item = &'a Listing> {
        self.listings
            .iter()
            .filter(|l| !skip.contains(&l.name.as_str()))
    }

    /// Where an imported stack's signs are looked for, the root first.
    fn near(&self) -> Vec<&Listing> {
        self.without(SKIP_IMPORTED)
            .filter(|l| !self.ignored.contains(&l.name))
            .collect()
    }

    /// One sign, looked for in `near` unless it names its path from the root.
    fn shows(&self, sign: &Sign, near: &[&Listing], machine: &Machine) -> bool {
        let root = &self.listings[0];
        let at = |path: &str| self.root.join(path);
        let any_text = |name: &str, holds: &dyn Fn(&str) -> bool| {
            near.iter()
                .filter(|l| l.file(|n| n == name))
                .any(|l| read_text(&l.path.join(name)).is_some_and(|(text, _)| holds(&text)))
        };
        let text = |path: &str, holds: &dyn Fn(&str) -> bool| {
            read_text(&at(path)).is_some_and(|(text, _)| holds(&text))
        };
        match *sign {
            Sign::Root(path) => at(path).is_file(),
            Sign::RootDir(path) => at(path).is_dir(),
            Sign::Name(name) => near.iter().any(|l| l.file(|n| n == name)),
            Sign::Ext(ext) => near.iter().any(|l| l.file(|n| has_ext(n, ext))),
            Sign::ExactExt(ext) => near
                .iter()
                .any(|l| l.file(|n| has_ext(n, ext) && n.ends_with(ext))),
            Sign::RootExt(ext) => root.file(|n| has_ext(n, ext)),
            Sign::Config(base) => root.file(|n| js_config(n, base)),
            Sign::Dir(name) => near.iter().any(|l| l.dir(|n| n == name)),
            Sign::Bundle(ext) => near.iter().any(|l| l.dir(|n| n.ends_with(ext))),
            Sign::RootBundle(ext) => root.dir(|n| n.ends_with(ext)),
            Sign::Depends(path, package) => text(path, &|t| depends(path, t, package)),
            Sign::NearDepends(name, package) => any_text(name, &|t| depends(name, t, package)),
            Sign::Line(path, start) => text(path, &|t| has_line(t, start)),
            Sign::NearLine(name, start) => any_text(name, &|t| has_line(t, start)),
            Sign::Text(path, part) => text(path, &|t| t.contains(part)),
            Sign::NearText(name, part) => any_text(name, &|t| t.contains(part)),
            // Only a file read to its end proves that something is missing.
            Sign::Lacks(path, part) => {
                read_text(&at(path)).is_some_and(|(text, whole)| whole && !text.contains(part))
            }
            Sign::Editor(name) => names_editor(&machine.editor, &[name]),
            Sign::All(signs) => {
                let all = |near: &[&Listing]| signs.iter().all(|s| self.shows(s, near, machine));
                let at_root = signs.iter().any(|s| self.shows(s, &[root], machine));
                if at_root {
                    all(near)
                } else {
                    near.iter().any(|l| all(&[l]))
                }
            }
        }
    }
}

impl Listing {
    fn read(name: String, path: PathBuf) -> Self {
        // A name that is not valid UTF-8 is passed over: its lossy spelling
        // would be another entry's, and the raw one is never read.
        let entries = fs::read_dir(&path)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                Some((e.file_name().into_string().ok()?, is_dir))
            })
            .collect();
        Self {
            name,
            path,
            entries,
        }
    }

    /// A regular file, or a link to one: a dangling link proves nothing.
    fn file(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.entries
            .iter()
            .any(|(n, is_dir)| !is_dir && matches(n) && self.path.join(n).is_file())
    }

    fn dir(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.entries.iter().any(|(n, is_dir)| *is_dir && matches(n))
    }
}

/// `ext` in any case, and not on a dotfile.
fn has_ext(name: &str, ext: &str) -> bool {
    !name.starts_with('.')
        && name
            .len()
            .checked_sub(ext.len())
            .and_then(|at| name.get(at..))
            .is_some_and(|end| end.eq_ignore_ascii_case(ext))
}

/// A manifest is far smaller; what is not one is not worth reading whole.
const TEXT_LIMIT: u64 = 1024 * 1024;

/// The start of the file, and whether that is all of it; `None` where there
/// is no file to read.
fn read_text(path: &Path) -> Option<(String, bool)> {
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(TEXT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let whole = bytes.len() as u64 <= TEXT_LIMIT;
    Some((String::from_utf8_lossy(&bytes).into_owned(), whole))
}

/// Whether the `package.json` or `composer.json` at `path` depends on
/// `package`. A keyword or a description that names it is no dependency.
fn depends(path: &str, manifest: &str, package: &str) -> bool {
    let kinds = if path.ends_with("composer.json") {
        ["require", "require-dev"]
    } else {
        ["dependencies", "devDependencies"]
    };
    let manifest = manifest.trim_start_matches('\u{FEFF}');
    serde_json::from_str::<serde_json::Value>(manifest)
        .is_ok_and(|json| kinds.iter().any(|kind| json[kind].get(package).is_some()))
}

/// Whether a top-level line starts with `start`: not indented, and in TOML
/// above the first table.
fn has_line(text: &str, start: &str) -> bool {
    text.lines()
        .take_while(|l| !l.starts_with('['))
        .any(|l| l.starts_with(start))
}

fn matches_pattern(tree: &Tree, print: &Fingerprint, pattern: fn(&str) -> bool) -> bool {
    tree.without(print.skip).any(|l| {
        l.entries.iter().any(|(n, is_dir)| !is_dir && pattern(n))
            && (print.beside.is_empty() || print.beside.iter().any(|f| l.path.join(f).exists()))
    })
}

/// `\b(?:vi|vim|nvim)\b`: one of the names as a whole run of word characters.
fn names_editor(editor: &str, names: &[&str]) -> bool {
    editor
        .split(|c: char| !is_word(c))
        .any(|word| names.contains(&word))
}

fn matches(tree: &Tree, print: &Fingerprint, machine: &Machine) -> bool {
    print.always
        || print.files.iter().any(|f| has(&tree.root, print, f))
        || print.platform == Some(machine.platform)
        || (!print.editor.is_empty() && names_editor(&machine.editor, print.editor))
        || print
            .pattern
            .is_some_and(|p| matches_pattern(tree, print, p))
}

/// What a match of this stack's signs counts as; `None` where it has no sign
/// and is declared by hand.
pub fn source_of(stack: &str) -> Option<Source> {
    match imported(stack) {
        Some((source, _)) => Some(source),
        None => fingerprint(stack)?.source,
    }
}

pub fn detect(dir: &str) -> Vec<Detected> {
    detect_with(dir, &Machine::current())
}

/// Returns registry order, so the header reads the same on every run.
pub fn detect_with(dir: &str, machine: &Machine) -> Vec<Detected> {
    // Lexically, as pathe.join did: `link/../project` is `project`, wherever
    // the symlink `link` points. Following it first would fingerprint another
    // repo than the one whose .gitignore gets written.
    let dir = crate::js::normalize(dir);
    let tree = Tree::read(Path::new(&dir));
    let near = tree.near();
    stack_order()
        .into_iter()
        .filter_map(|stack| {
            if let Some((source, signs)) = imported(stack) {
                let found = signs.iter().any(|s| tree.shows(s, &near, machine));
                return found.then_some(Detected { stack, source });
            }
            let print = fingerprint(stack)?;
            let source = print.source?;
            matches(&tree, &print, machine).then_some(Detected { stack, source })
        })
        .collect()
}

/// Just the names, for callers that do not care where a signal came from.
pub fn stacks_of(found: &[Detected]) -> Vec<String> {
    found.iter().map(|d| d.stack.to_owned()).collect()
}

/// What may be written without asking. Only committed evidence: `init --yes`
/// and the no-TTY path run in CI, where the platform is the runner's and the
/// editor directory is nobody's.
pub fn committed_only(found: &[Detected]) -> Vec<Detected> {
    found
        .iter()
        .filter(|d| d.source == Source::Repo)
        .cloned()
        .collect()
}

/// What detection proposes to take: everything but the hints.
pub fn proposed(found: &[Detected]) -> Vec<String> {
    names_where(found, |source| source != Source::Hint)
}

/// What detection only names. Taken when someone picks it, never as part of
/// a proposal.
pub fn hints(found: &[Detected]) -> Vec<String> {
    names_where(found, |source| source == Source::Hint)
}

fn names_where(found: &[Detected], keep: impl Fn(Source) -> bool) -> Vec<String> {
    found
        .iter()
        .filter(|d| keep(d.source))
        .map(|d| d.stack.to_owned())
        .collect()
}

/// The committed file that proves `stack` in `dir`, if there is one: a
/// `repo` fingerprint's own files, checked one by one. A pattern fingerprint
/// never answers here, because matching it walks the tree, which only `init`
/// and `sync --detect` do; of an imported stack's signs only a root file does.
pub fn committed_marker(dir: &str, stack: &str) -> Option<&'static str> {
    if let Some((source, signs)) = imported(stack) {
        if source != Source::Repo {
            return None;
        }
        let dir = crate::js::normalize(dir);
        return signs.iter().find_map(|sign| match *sign {
            Sign::Root(path) if Path::new(&dir).join(path).is_file() => Some(path),
            _ => None,
        });
    }
    let print = fingerprint(stack)?;
    if print.source != Some(Source::Repo) {
        return None;
    }
    let dir = crate::js::normalize(dir);
    let dir = Path::new(&dir);
    print.files.iter().copied().find(|f| has(dir, &print, f))
}

/// One of a fingerprint's `files` in `dir`, a file where it must be one.
fn has(dir: &Path, print: &Fingerprint, file: &str) -> bool {
    let path = dir.join(file);
    if print.files_only {
        path.is_file()
    } else {
        path.exists()
    }
}
