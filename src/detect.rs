//! One fingerprint table, one `detect(dir)` pass.

use std::fs;
use std::path::Path;

use crate::js::is_word;
use crate::templates::stack_order;

/// Where a signal comes from, and therefore how much it may decide on its own.
///
/// - `Repo` — a committed marker (`package.json`, `go.mod`, a `*.tf` file). It
///   describes the project, so it holds for everyone who clones.
/// - `Machine` — the checkout or the machine running the command: a
///   `.vscode/` directory, `$EDITOR`, the platform. It describes one keyboard.
///
/// The distinction only decides whether a signal may write the header
/// **without a human confirming it**: the header is committed, so a CI
/// runner's platform must not end up claiming something for the whole team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Repo,
    Machine,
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

#[derive(Default)]
struct Fingerprint {
    source: Option<Source>,
    /// Always found; `core` alone uses this.
    always: bool,
    /// Any of these existing in the directory is enough.
    files: &'static [&'static str],
    /// `files` count only as files: a directory of that name proves nothing.
    files_only: bool,
    /// Or any entry matching this, searched to `PATTERN_DEPTH`.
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

/// How deep a pattern fingerprint looks. One level below the root, because a
/// Terraform repo keeps its stacks in `tofu/` or `terraform/` — and because
/// going deeper starts finding other people's examples.
const PATTERN_DEPTH: u32 = 2;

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
        // The first wave of imported stacks: each on a file its own
        // toolchain needs committed, at the root or one level down.
        "c" => Fingerprint {
            source: repo,
            pattern: Some(|n| n.ends_with(".c")),
            ..Default::default()
        },
        "cpp" => Fingerprint {
            source: repo,
            pattern: Some(|n| {
                [".cpp", ".cc", ".cxx", ".c++", ".hpp", ".hh", ".hxx"]
                    .iter()
                    .any(|ext| n.ends_with(ext))
            }),
            ..Default::default()
        },
        "dotnet" => Fingerprint {
            source: repo,
            pattern: Some(|n| {
                [".csproj", ".fsproj", ".vbproj"]
                    .iter()
                    .any(|ext| n.ends_with(ext))
                    || matches!(n, "Directory.Build.props" | "Directory.Packages.props")
            }),
            ..Default::default()
        },
        "cmake" => Fingerprint {
            source: repo,
            pattern: Some(|n| n == "CMakeLists.txt"),
            ..Default::default()
        },
        // A solution or a C++ project file. `dotnet new gitignore` writes
        // this template too, which is why a `.sln` proposes it beside
        // `dotnet`.
        "visual-studio" => Fingerprint {
            source: repo,
            pattern: Some(|n| {
                [".sln", ".slnx", ".vcxproj"]
                    .iter()
                    .any(|ext| n.ends_with(ext))
            }),
            ..Default::default()
        },
        // Every Unity project commits it, and the template's paths are
        // anchored at the project root.
        "unity" => Fingerprint {
            source: repo,
            files: &["ProjectSettings/ProjectVersion.txt"],
            ..Default::default()
        },
        "unreal-engine" => Fingerprint {
            source: repo,
            pattern: Some(|n| n.ends_with(".uproject") || n.ends_with(".uplugin")),
            ..Default::default()
        },
        "godot" => Fingerprint {
            source: repo,
            pattern: Some(|n| n == "project.godot"),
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

fn matches_pattern(dir: &Path, print: &Fingerprint, pattern: fn(&str) -> bool, depth: u32) -> bool {
    let Ok(read) = fs::read_dir(dir) else {
        return false;
    };
    // A name that is not valid UTF-8 is passed over: its lossy spelling
    // would be another entry's, and the raw one is never read.
    let entries: Vec<(String, bool)> = read
        .flatten()
        .filter_map(|e| {
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            Some((e.file_name().into_string().ok()?, is_dir))
        })
        .collect();
    let beside = print.beside.is_empty() || print.beside.iter().any(|f| dir.join(f).exists());
    if beside
        && entries
            .iter()
            .any(|(name, is_dir)| !is_dir && pattern(name))
    {
        return true;
    }
    if depth <= 1 {
        return false;
    }
    entries.iter().any(|(name, is_dir)| {
        *is_dir
            && !name.starts_with('.')
            && !SKIP.contains(&name.as_str())
            && !print.skip.contains(&name.as_str())
            && matches_pattern(&dir.join(name), print, pattern, depth - 1)
    })
}

/// `\b(?:vi|vim|nvim)\b`: one of the names as a whole run of word characters.
fn names_editor(editor: &str, names: &[&str]) -> bool {
    editor
        .split(|c: char| !is_word(c))
        .any(|word| names.contains(&word))
}

fn matches(dir: &Path, print: &Fingerprint, machine: &Machine) -> bool {
    print.always
        || print.files.iter().any(|f| has(dir, print, f))
        || print.platform == Some(machine.platform)
        || (!print.editor.is_empty() && names_editor(&machine.editor, print.editor))
        || print
            .pattern
            .is_some_and(|p| matches_pattern(dir, print, p, PATTERN_DEPTH))
}

/// Detection against this machine.
pub fn detect(dir: &str) -> Vec<Detected> {
    detect_with(dir, &Machine::current())
}

/// Returns registry order, so the header reads the same on every run.
pub fn detect_with(dir: &str, machine: &Machine) -> Vec<Detected> {
    // Lexically, as pathe.join did: `link/../project` is `project`, wherever
    // the symlink `link` points. Following it first would fingerprint another
    // repo than the one whose .gitignore gets written.
    let dir = crate::js::normalize(dir);
    let dir = Path::new(&dir);
    stack_order()
        .into_iter()
        .filter_map(|stack| {
            let print = fingerprint(stack)?;
            let source = print.source?;
            matches(dir, &print, machine).then_some(Detected { stack, source })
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

/// The committed file that proves `stack` in `dir`, if there is one: a
/// `repo` fingerprint's own files, checked one by one. A pattern fingerprint
/// never answers here, because matching it walks the tree, which only `init`
/// and `sync --detect` do.
pub fn committed_marker(dir: &str, stack: &str) -> Option<&'static str> {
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
