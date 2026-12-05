//! The blocks this binary ships, versioned with it. Data, not code.
//!
//! Every version a stack has ever shipped is kept, ascending. Reconciling
//! reads the version the section marker names, so upgrading `node@v1` to
//! `node@v2` knows which of the block's lines it put there itself and which
//! the user added — without that history an upgrade would "rescue" its own
//! dropped lines into the free zone. `tests/templates.lock.json` pins every
//! shipped version.
//!
//! Two sources, in this order: the stacks curated here, then the templates
//! imported from github/gitignore (`templates/imported.json`, written by
//! `pnpm templates:import`, never by hand). A line two declared stacks share
//! is rendered once, by the one that comes first ([`resolve`], ADR-0015).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

/// Where an imported template came from.
#[derive(Debug, PartialEq, Eq)]
pub struct Source {
    pub repository: &'static str,
    /// The template's path in that repository, e.g. `C++.gitignore`.
    pub path: &'static str,
    pub commit: &'static str,
}

/// One version of a block shipped with the binary.
#[derive(Debug, PartialEq, Eq)]
pub struct Template {
    pub stack: &'static str,
    pub version: u64,
    pub lines: &'static [&'static str],
    /// `None` for a stack curated here.
    pub source: Option<&'static Source>,
}

const fn t(stack: &'static str, version: u64, lines: &'static [&'static str]) -> Template {
    Template {
        stack,
        version,
        lines,
        source: None,
    }
}

/// The groups `edit` offers stacks in, in the order it shows them.
pub const FAMILIES: &[&str] = &[
    "general",
    "language",
    "framework",
    "game engine",
    "build tool",
    "editor and IDE",
    "tool",
    "application",
    "operating system",
];

/// The family of a stack curated here; the imported ones carry theirs.
fn curated_family(stack: &str) -> &'static str {
    match stack {
        "node" | "go" | "python" | "php" | "rust" => "language",
        "laravel" | "octane" | "nuxt" | "tauri" | "storybook" => "framework",
        "turborepo" | "vite" | "gradle" => "build tool",
        "tofu" | "helm" | "playwright" => "tool",
        "vscode" | "intellij" | "vim" => "editor and IDE",
        "macos" | "windows" | "linux" => "operating system",
        _ => "general",
    }
}

/// Curated order is the order `init` writes into the header: `core` first,
/// then repository stacks, then the person-level ones. Stable, so the
/// `# stacks:` line does not churn between runs.
///
/// **No line in two curated stacks** (`tests/templates.rs`): precedence would
/// render it once, but a collision among blocks curated here is a curation
/// mistake, not a source the tool has to defer to.
static CURATED: &[(&str, &[Template])] = &[
    // The one file every repo in the estate ignores (51 of 51): a mixed-OS
    // team collects it whoever commits, which is why it sits here rather than
    // in `macos`. Nothing tool-specific belongs in `core`.
    ("core", &[t("core", 1, &[".DS_Store"])]),
    // Agent working files, not agent configuration: across the estate 126
    // files under `.claude/`, `.codex/` and `.opencode/` are committed. Only
    // these describe one machine. `.claude/worktrees/` accumulates for real.
    (
        "agents",
        &[
            t(
                "agents",
                1,
                &[".claude/settings.local.json", ".claude/worktrees/"],
            ),
            // v2: `.codex/config.toml` as written by Laravel Boost's
            // `boost:install` carries one machine's absolute paths. Only the
            // file: `.codex/rules/` stays committed wherever it is.
            t(
                "agents",
                2,
                &[
                    ".claude/settings.local.json",
                    ".claude/worktrees/",
                    ".codex/config.toml",
                ],
            ),
            // v3: the TitusKirch skills' repo-local, never-committed config,
            // on the word of the tool that reads it (TitusKirch/skills#343,
            // 0 repos yet). The committed `.tituskirch-skills.json` stays.
            t(
                "agents",
                3,
                &[
                    ".claude/settings.local.json",
                    ".claude/worktrees/",
                    ".codex/config.toml",
                    ".tituskirch-skills.local.json",
                ],
            ),
        ],
    ),
    // Conflict and backup droppings every git repo can produce. Fingerprinted
    // on `.git` itself, but a stack you can drop, so not folded into `core`.
    (
        "git",
        &[t(
            "git",
            1,
            &[
                "*.orig",
                "*.rej",
                "*.BACKUP.*",
                "*.BASE.*",
                "*.LOCAL.*",
                "*.REMOTE.*",
                "*_BACKUP_*.txt",
                "*_BASE_*.txt",
                "*_LOCAL_*.txt",
                "*_REMOTE_*.txt",
            ],
        )],
    ),
    // `node_modules` lives here, not in `core`: a pure Go repo then correctly
    // does not get it.
    (
        "node",
        &[t(
            "node",
            1,
            &[
                "node_modules",
                "dist",
                "coverage",
                // Anchored: a bare `logs` matches Laravel's `storage/logs` and
                // the keeper it commits there. Found in `gildstone`.
                "/logs",
                "*.log",
                "*.tsbuildinfo",
                ".eslintcache",
                ".npm",
                "*.tgz",
            ],
        )],
    ),
    // Build and test droppings only. `dist` is `node`'s.
    ("go", &[t("go", 1, &["*.exe", "*.test", "*.out", "*.prof"])]),
    // The caches Python tooling drops beside the source, plus the virtualenv.
    // `.venv/` is unanchored for Ansible's `ansible/.venv/`. No `*.py[cod]`:
    // CPython writes bytecode into `__pycache__/` since 3.2 (PEP 3147).
    (
        "python",
        &[t(
            "python",
            1,
            &[
                "__pycache__/",
                ".venv/",
                ".pytest_cache/",
                ".mypy_cache/",
                ".ruff_cache/",
                ".coverage",
                "htmlcov/",
            ],
        )],
    ),
    // State and local overrides. `.terraform.lock.hcl` is meant to be
    // committed. `*.tfvars` usually carries credentials, the example is
    // carved back out.
    (
        "tofu",
        &[t(
            "tofu",
            1,
            &[
                ".terraform/",
                "*.tfstate",
                "*.tfstate.*",
                "*.tfvars",
                "!*.tfvars.example",
                "override.tf",
                "override.tf.json",
                ".terraformrc",
                "terraform.rc",
                "crash.log",
                "crash.*.log",
            ],
        )],
    ),
    // `helm dependency update` vendors tarballs into `charts/`. Only the
    // tarballs, never the directory — a bare `charts/` would hide the charts.
    // `Chart.lock` is meant to be committed.
    ("helm", &[t("helm", 1, &["**/charts/*.tgz"])]),
    // `composer.lock` is a project decision, so it belongs in the free zone.
    (
        "php",
        &[
            t(
                "php",
                1,
                &["/vendor", "/.phpunit.cache", "/.phpunit.result.cache"],
            ),
            // v2 follows the Laravel skeleton's spelling for Composer and PHP
            // tooling, so a fresh `laravel new` is absorbed. `/auth.json` holds
            // registry credentials; `/.phpstan.cache` is the kirchDev `tmpDir`.
            t(
                "php",
                2,
                &[
                    "/vendor",
                    "/.phpunit.cache",
                    ".phpunit.result.cache",
                    "/auth.json",
                    ".phpactor.json",
                    "/.phpstan.cache",
                ],
            ),
        ],
    ),
    // Every committed `storage/` subdirectory is absent: Laravel commits a
    // directory keeper in each. Found by running the rollout against `app`.
    (
        "laravel",
        &[
            t(
                "laravel",
                1,
                &[
                    "/public/build",
                    "/public/hot",
                    "/public/storage",
                    "/storage/*.key",
                    "/bootstrap/ssr",
                    "_ide_helper.php",
                    "_ide_helper_models.php",
                    ".phpstorm.meta.php",
                ],
            ),
            // v2 catches up with the Laravel 13 skeleton: `/storage/pail`
            // (created at runtime), the Vite font plugin's dev manifest and
            // `homestead make`'s machine files.
            t(
                "laravel",
                2,
                &[
                    "/public/build",
                    "/public/hot",
                    "/public/storage",
                    "/public/fonts-manifest.dev.json",
                    "/storage/*.key",
                    "/storage/pail",
                    "/bootstrap/ssr",
                    "_ide_helper.php",
                    "_ide_helper_models.php",
                    ".phpstorm.meta.php",
                    "Homestead.json",
                    "Homestead.yaml",
                ],
            ),
        ],
    ),
    // Exactly what `octane:install` appends, in its spelling. Found in `app`,
    // `gildstone` and `mc-network`.
    (
        "octane",
        &[t(
            "octane",
            1,
            &[
                "**/caddy",
                "frankenphp",
                "frankenphp-worker.php",
                "rr",
                ".rr.yaml",
            ],
        )],
    ),
    // Three repos in the estate run turbo; all three ignore its cache.
    ("turborepo", &[t("turborepo", 1, &[".turbo"])]),
    // The crate target dir. Fingerprinted on a **root** `Cargo.toml` only: a
    // Tauri app's crate under `src-tauri/` is the `tauri` stack's.
    ("rust", &[t("rust", 1, &["/target", "**/*.rs.bk"])]),
    // Gradle's build output, not "Java". `build/` unanchored for subprojects;
    // no `*.jar`, the wrapper jar is committed. Found in `mc-network`.
    (
        "gradle",
        &[t("gradle", 1, &[".gradle/", ".kotlin/", "build/"])],
    ),
    (
        "playwright",
        &[t(
            "playwright",
            1,
            &[
                "test-results/",
                "playwright-report/",
                "blob-report/",
                ".last-run.json",
            ],
        )],
    ),
    ("storybook", &[t("storybook", 1, &["storybook-static"])]),
    (
        "nuxt",
        &[t("nuxt", 1, &[".nuxt", ".output", ".nitro", ".data"])],
    ),
    // The two lines a `create-vue` scaffold carries that `node` does not, in
    // the scaffold's spelling. Named after the build tool, not Vue.
    ("vite", &[t("vite", 1, &["dist-ssr", "*.local"])]),
    (
        "tauri",
        &[t(
            "tauri",
            1,
            &["src-tauri/target", "src-tauri/gen/schemas"],
        )],
    ),
    // Language-agnostic. The `!` exceptions matter — six local repos track a
    // committed `.env.example`; Laravel commits `.env.testing`.
    (
        "dotenv",
        &[t(
            "dotenv",
            1,
            &[
                ".env",
                ".env.*",
                "!.env.example",
                "!.env.*.example",
                "!.env.testing",
            ],
        )],
    ),
    // `.vscode/*` plus targeted `!` exceptions, never a bare `.vscode/`: git
    // does not descend into an ignored directory. Only the files the estate
    // actually tracks.
    (
        "vscode",
        &[t(
            "vscode",
            1,
            &[
                ".vscode/*",
                "!.vscode/extensions.json",
                "!.vscode/settings.json",
                "!.vscode/mcp.json",
            ],
        )],
    ),
    // No repo in the estate tracks `.idea` content; `/*` keeps room for an
    // exception later without a breaking reshape.
    ("intellij", &[t("intellij", 1, &[".idea/*"])]),
    // `.DS_Store` is in `core`. `Icon` is absent: toptal writes it with a
    // trailing CR, and without that byte it matches every file named "Icon".
    (
        "macos",
        &[t(
            "macos",
            1,
            &[
                ".AppleDouble",
                ".LSOverride",
                "._*",
                ".Spotlight-V100",
                ".Trashes",
                ".DocumentRevisions-V100",
                ".fseventsd",
                ".TemporaryItems",
                ".VolumeIcon.icns",
                ".com.apple.timemachine.donotpresent",
                ".AppleDB",
                ".AppleDesktop",
                "Network Trash Folder",
                "Temporary Items",
                ".apdisk",
                "*.icloud",
            ],
        )],
    ),
    (
        "windows",
        &[t(
            "windows",
            1,
            &[
                "Thumbs.db",
                "Thumbs.db:encryptable",
                "ehthumbs.db",
                "ehthumbs_vista.db",
                "[Dd]esktop.ini",
                "$RECYCLE.BIN/",
                "*.stackdump",
                "*.cab",
                "*.msi",
                "*.msix",
                "*.msm",
                "*.msp",
                "*.lnk",
            ],
        )],
    ),
    // Swap and session files — nothing in a repo says who edits it with vim.
    (
        "vim",
        &[t(
            "vim",
            1,
            &["*.swp", "*.swo", "*.swn", "Session.vim", ".netrwhist"],
        )],
    ),
    (
        "linux",
        &[t(
            "linux",
            1,
            &["*~", ".fuse_hidden*", ".directory", ".Trash-*", ".nfs*"],
        )],
    ),
];

#[derive(Deserialize)]
struct Imported {
    repository: String,
    stacks: Vec<ImportedStack>,
}

#[derive(Deserialize)]
struct ImportedStack {
    stack: String,
    path: String,
    family: String,
    versions: Vec<ImportedVersion>,
}

#[derive(Deserialize)]
struct ImportedVersion {
    version: u64,
    commit: String,
    lines: Vec<String>,
}

struct Entry {
    stack: &'static str,
    family: &'static str,
    curated: bool,
    versions: &'static [Template],
}

struct Registry {
    entries: Vec<Entry>,
    index: HashMap<&'static str, usize>,
}

/// Built once per process; what it leaks lives as long as the process does.
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut entries: Vec<Entry> = CURATED
            .iter()
            .map(|(stack, versions)| Entry {
                stack,
                family: curated_family(stack),
                curated: true,
                versions,
            })
            .collect();
        let imported: Imported = serde_json::from_str(include_str!("../templates/imported.json"))
            .expect("templates/imported.json is written by the import script");
        let repository = leak(imported.repository);
        for stack in imported.stacks {
            let name = leak(stack.stack);
            let path = leak(stack.path);
            let family = FAMILIES
                .iter()
                .find(|f| **f == stack.family)
                .copied()
                .unwrap_or("general");
            let versions: Vec<Template> = stack
                .versions
                .into_iter()
                .map(|v| Template {
                    stack: name,
                    version: v.version,
                    lines: Box::leak(v.lines.into_iter().map(leak).collect()),
                    source: Some(Box::leak(Box::new(Source {
                        repository,
                        path,
                        commit: leak(v.commit),
                    }))),
                })
                .collect();
            entries.push(Entry {
                stack: name,
                family,
                curated: false,
                versions: Box::leak(versions.into_boxed_slice()),
            });
        }
        let index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.stack, i))
            .collect();
        Registry { entries, index }
    })
}

fn entry(stack: &str) -> Option<&'static Entry> {
    let registry = registry();
    registry.index.get(stack).map(|&i| &registry.entries[i])
}

fn versions(stack: &str) -> Option<&'static [Template]> {
    entry(stack).map(|e| e.versions)
}

/// Registry order: the curated stacks, then the imported ones by name.
pub fn stack_order() -> Vec<&'static str> {
    registry().entries.iter().map(|e| e.stack).collect()
}

/// The stacks curated here, in registry order. `audit` measures these and
/// `discover` derives its skip list from them, as before anything was
/// imported.
pub fn curated_stacks() -> Vec<&'static str> {
    registry()
        .entries
        .iter()
        .filter(|e| e.curated)
        .map(|e| e.stack)
        .collect()
}

/// One of [`FAMILIES`].
pub fn family(stack: &str) -> Option<&'static str> {
    entry(stack).map(|e| e.family)
}

/// Alphabetical, as `list` shows them.
pub fn known_stacks() -> Vec<&'static str> {
    let mut stacks = stack_order();
    stacks.sort_unstable();
    stacks
}

pub fn is_known_stack(stack: &str) -> bool {
    versions(stack).is_some()
}

/// The version a fresh render of this stack produces.
pub fn current_template(stack: &str) -> Option<&'static Template> {
    versions(stack)?.last()
}

/// A specific past version, for working out what a section put there itself.
pub fn template_at(stack: &str, version: u64) -> Option<&'static Template> {
    versions(stack)?.iter().find(|t| t.version == version)
}

/// Every shipped version, for the lock test.
pub fn all_versions() -> impl Iterator<Item = &'static Template> {
    registry().entries.iter().flat_map(|e| e.versions.iter())
}

/// A line an earlier block renders, so this one does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Covered {
    pub line: &'static str,
    /// The stack whose block renders it.
    pub by: &'static str,
}

/// One declared stack's block, once the stacks before it took their lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub template: &'static Template,
    /// What the block renders: the template minus [`Self::covered`].
    pub lines: Vec<&'static str>,
    pub covered: Vec<Covered>,
}

/// The current template of every declared stack this binary ships, with each
/// line given to the first declared stack in **registry order** that carries
/// it — whatever order the header names them in, so the curated stacks keep
/// their lines and dropping a stack hands its lines to the next one. A block
/// whose every line is covered resolves to no lines, and stays.
pub fn resolve<S: AsRef<str>>(declared: &[S]) -> Vec<Resolved> {
    let rank: HashMap<&str, usize> = registry()
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.stack, i))
        .collect();
    let mut blocks: Vec<(usize, &'static Template)> = Vec::new();
    for stack in declared {
        let stack = stack.as_ref();
        if blocks.iter().any(|(_, t)| t.stack == stack) {
            continue;
        }
        if let (Some(&r), Some(template)) = (rank.get(stack), current_template(stack)) {
            blocks.push((r, template));
        }
    }
    let placed = place(
        &blocks
            .iter()
            .map(|&(r, t)| (t.stack, r, t.lines))
            .collect::<Vec<_>>(),
    );
    let mut resolved: Vec<(usize, Resolved)> = blocks
        .iter()
        .zip(placed)
        .map(|(&(r, template), (lines, covered))| {
            (
                r,
                Resolved {
                    template,
                    lines,
                    covered,
                },
            )
        })
        .collect();
    resolved.sort_by_key(|(r, _)| *r);
    resolved.into_iter().map(|(_, r)| r).collect()
}

/// What each block renders, for `(stack, registry rank, template lines)` in
/// the order the blocks stand in the file.
///
/// A shared line belongs to the declared stack first in registry order, and
/// another block leaves its copy out only where that cannot change git's last
/// match: when the owner's copy comes later in the file, or when no line of
/// the other sign (`!` or not) stands between the two. Of a line a template
/// repeats, only its last copy counts.
fn place(
    blocks: &[(&'static str, usize, &[&'static str])],
) -> Vec<(Vec<&'static str>, Vec<Covered>)> {
    let own: Vec<Vec<&'static str>> = blocks
        .iter()
        .map(|(_, _, lines)| {
            let mut kept = Vec::new();
            for (i, &line) in lines.iter().enumerate() {
                if !lines[i + 1..].contains(&line) {
                    kept.push(line);
                }
            }
            kept
        })
        .collect();
    // Every copy in file order, and how many `!` lines precede each position.
    let mut negations_before = vec![0];
    let mut at: HashMap<(usize, &str), usize> = HashMap::new();
    for (b, lines) in own.iter().enumerate() {
        for &line in lines {
            at.insert((b, line), negations_before.len() - 1);
            let last = *negations_before.last().unwrap_or(&0);
            negations_before.push(last + usize::from(line.starts_with('!')));
        }
    }
    let mut owner: HashMap<&str, usize> = HashMap::new();
    for (b, lines) in own.iter().enumerate() {
        for &line in lines {
            let first = owner.entry(line).or_insert(b);
            if blocks[b].1 < blocks[*first].1 {
                *first = b;
            }
        }
    }
    own.iter()
        .enumerate()
        .map(|(b, lines)| {
            let mut rendered = Vec::new();
            let mut covered = Vec::new();
            for &line in lines {
                let o = owner[line];
                let (p, q) = (at[&(b, line)], at[&(o, line)]);
                let between = |from: usize, to: usize| {
                    let negations = negations_before[to] - negations_before[from + 1];
                    if line.starts_with('!') {
                        to - from - 1 - negations
                    } else {
                        negations
                    }
                };
                if o != b && (q > p || between(q, p) == 0) {
                    covered.push(Covered {
                        line,
                        by: blocks[o].0,
                    });
                } else {
                    rendered.push(line);
                }
            }
            (rendered, covered)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_copy_of_a_line_a_template_repeats() {
        let template = ["*.gis-cache", "!keep.gis-cache", "*.gis-cache"];
        let placed = place(&[("gis", 0, &template)]);
        assert_eq!(placed[0].0, ["!keep.gis-cache", "*.gis-cache"]);
        assert!(placed[0].1.is_empty());
    }

    #[test]
    fn keeps_a_shared_line_a_negation_stands_before() {
        // The negation is the later block's own.
        let placed = place(&[
            ("a", 0, &["*.x", "*.y"]),
            ("b", 1, &["*.y", "!keep.x", "*.x"]),
        ]);
        assert_eq!(placed[1].0, ["!keep.x", "*.x"]);
        assert_eq!(
            placed[1].1,
            [Covered {
                line: "*.y",
                by: "a"
            }]
        );
        // The negation is the owner's, after its copy.
        let placed = place(&[("a", 0, &["*.x", "!keep.x"]), ("b", 1, &["*.x"])]);
        assert_eq!(placed[1].0, ["*.x"]);
    }

    #[test]
    fn leaves_out_a_copy_the_owner_s_later_copy_overrides() {
        // `b` stands first in the file, `a` first in the registry.
        let placed = place(&[("b", 1, &["!keep.x", "*.x"]), ("a", 0, &["*.x", "!keep.x"])]);
        assert_eq!(placed[0].0, Vec::<&str>::new());
        assert_eq!(placed[1].0, ["*.x", "!keep.x"]);
        // A positive line between keeps the later copy of a negation.
        let placed = place(&[("a", 0, &["!keep.x", "*.x"]), ("b", 1, &["!keep.x"])]);
        assert_eq!(placed[1].0, ["!keep.x"]);
    }
}
