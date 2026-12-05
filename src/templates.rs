//! Curated blocks, versioned with the binary. Data, not code.
//!
//! Every version a stack has ever shipped is kept, ascending. Reconciling
//! reads the version the section marker names, so upgrading `node@v1` to
//! `node@v2` knows which of the block's lines it put there itself and which
//! the user added — without that history an upgrade would "rescue" its own
//! dropped lines into the free zone.
//!
//! **No line may appear in two stacks.** A repo declaring both would otherwise
//! render it twice, and the equivalence report would nag about a collision the
//! tool created itself. `tests/templates.rs` enforces this, and
//! `tests/templates.lock.json` pins every shipped version.

/// A curated block shipped with the binary.
#[derive(Debug, PartialEq, Eq)]
pub struct Template {
    pub stack: &'static str,
    pub version: u64,
    pub lines: &'static [&'static str],
}

const fn t(stack: &'static str, version: u64, lines: &'static [&'static str]) -> Template {
    Template {
        stack,
        version,
        lines,
    }
}

/// Registry order is the order `init` writes into the header: `core` first,
/// then repository stacks, then the person-level ones. Stable, so the
/// `# stacks:` line does not churn between runs.
static REGISTRY: &[(&str, &[Template])] = &[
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
            // v4: the skills' local config moves to `tituskirch-skills`, the
            // stack of the tool that reads it. `check` and `sync` name that
            // stack where `.tituskirch-skills.json` is committed (ADR-0016).
            t(
                "agents",
                4,
                &[
                    ".claude/settings.local.json",
                    ".claude/worktrees/",
                    ".codex/config.toml",
                ],
            ),
        ],
    ),
    // The TitusKirch skills' repo-local, never-committed config beside the
    // committed `.tituskirch-skills.json` (46 of 52 repos), on the word of
    // the tool that reads it (TitusKirch/skills `tituskirch-skills-config`,
    // `skills/README.md`). Its other machine-local files — the global config
    // and the cache — live outside the repository.
    (
        "tituskirch-skills",
        &[t(
            "tituskirch-skills",
            1,
            &[".tituskirch-skills.local.json"],
        )],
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

fn versions(stack: &str) -> Option<&'static [Template]> {
    REGISTRY
        .iter()
        .find(|(name, _)| *name == stack)
        .map(|(_, v)| *v)
}

/// Registry order.
pub fn stack_order() -> Vec<&'static str> {
    REGISTRY.iter().map(|(name, _)| *name).collect()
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
    REGISTRY.iter().flat_map(|(_, v)| v.iter())
}

/// A line a declared stack's newest version no longer carries, and a stack
/// the header does not declare now does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handover {
    pub line: &'static str,
    /// The declared stack that gave the line up.
    pub from: &'static str,
    /// The undeclared stack that carries it now.
    pub to: &'static str,
}

/// Every line a declared stack gave up since the version its block's marker
/// names — in that version or a later one, absent from the newest — that
/// another, undeclared stack's newest version carries. A block already on
/// the newest version counts the newest transition, so the hint stands until
/// a later version ships. `marked` pairs a section's stack with its marker
/// version; a declared stack without a section counts as current. Whether to
/// name that stack is the caller's call: only where the repository shows it
/// uses it (ADR-0016).
pub fn handovers<S: AsRef<str>>(declared: &[S], marked: &[(&str, u64)]) -> Vec<Handover> {
    let declared: Vec<&str> = declared.iter().map(AsRef::as_ref).collect();
    handovers_in(REGISTRY, &declared, marked)
}

fn handovers_in(
    registry: &[(&'static str, &[Template])],
    declared: &[&str],
    marked: &[(&str, u64)],
) -> Vec<Handover> {
    let mut found = Vec::new();
    for (from, history) in registry {
        if !declared.contains(from) {
            continue;
        }
        let [.., before, newest] = history else {
            continue;
        };
        let since = marked
            .iter()
            .find(|(stack, _)| stack == from)
            .map_or(before.version, |&(_, v)| v.min(before.version));
        let mut given_up: Vec<&'static str> = Vec::new();
        for t in history
            .iter()
            .filter(|t| (since..newest.version).contains(&t.version))
        {
            for &line in t.lines {
                if !newest.lines.contains(&line) && !given_up.contains(&line) {
                    given_up.push(line);
                }
            }
        }
        for line in given_up {
            for (to, versions) in registry {
                if to == from || declared.contains(to) {
                    continue;
                }
                if versions.last().is_some_and(|t| t.lines.contains(&line)) {
                    found.push(Handover { line, from, to });
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = ".tituskirch-skills.local.json";
    static AGENTS: &[Template] = &[
        t("agents", 3, &["settings.local.json", LOCAL]),
        t("agents", 4, &["settings.local.json"]),
        t("agents", 5, &["settings.local.json", ".claude/worktrees/"]),
    ];
    static SKILLS: &[Template] = &[t("tituskirch-skills", 1, &[LOCAL])];

    const HANDED: Handover = Handover {
        line: LOCAL,
        from: "agents",
        to: "tituskirch-skills",
    };

    /// Counted from the version the file's marker names up to the newest:
    /// a repo still on v3 hears of v4's handover after v5 ships, one on v4
    /// does not, and an already-current block keeps the hint while its
    /// version is the newest.
    #[test]
    fn names_every_handover_since_the_version_the_file_carries() {
        let v5 = [("agents", AGENTS), ("tituskirch-skills", SKILLS)];
        let declared = ["core", "agents"];
        assert_eq!(handovers_in(&v5, &declared, &[("agents", 3)]), [HANDED]);
        assert!(handovers_in(&v5, &declared, &[("agents", 4)]).is_empty());
        assert!(handovers_in(&v5, &declared, &[("agents", 5)]).is_empty());
        let v4 = [("agents", &AGENTS[..2]), ("tituskirch-skills", SKILLS)];
        assert_eq!(handovers_in(&v4, &declared, &[("agents", 4)]), [HANDED]);
        assert_eq!(handovers_in(&v4, &declared, &[("agents", 3)]), [HANDED]);
    }
}
