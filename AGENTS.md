# gitignore-sync

`gitignore-sync` is a CLI that **keeps** a repo's `.gitignore` maintained: curated blocks (`core` plus one per declared stack) inside a managed region it owns, re-rendered idempotently, nothing outside the region touched. How it works is in [`docs/1.concepts/`](docs/1.concepts/index.md); the settled decisions and their reasons are in [`docs/99.adr/`](docs/99.adr/index.md). Change a decision only against its reason, and record the change as a new ADR.

## Commands

| Command                | Note                                                                                                                                                   |
| :--------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm check`           | The gate CI runs: `cargo fmt --check`, clippy `-D warnings`, `cargo test`, `test:scripts`, oxlint, oxfmt, `tsc`, `check:policy`, `check:gitignore`       |
| `pnpm install`         | Installs the maintenance tooling; `prepare` wires the husky hooks                                                                                      |
| `pnpm build`           | `cargo build --release --locked` → `target/release/gitignore-sync`                                                                                     |
| `pnpm test`            | `cargo test --locked --all-targets`                                                                                                                    |
| `pnpm test:scripts`    | `node --test scripts/*.test.ts` — the importer against a clone rebuilt from `templates/github/`, offline                                               |
| `pnpm format`          | `oxfmt --check .` — the **check**, not the fix; `pnpm format:rust` is `cargo fmt --check`                                                              |
| `pnpm check:fix`       | Fixes lint, then formats with oxfmt and `cargo fmt`                                                                                                    |
| `pnpm check:gitignore` | The binary built from this tree checks this repo's own `.gitignore`                                                                                    |
| `pnpm check:policy`    | Proves the Claude and Codex policy files ban the same commands                                                                                         |
| `pnpm templates:lock`  | Rewrites and formats `tests/templates.lock.json` (`examples/templates-lock.rs`)                                                                        |
| `pnpm run link`        | Release build linked into `~/.local/bin` as `gitignore-sync` and `gis`; `pnpm run unlink` removes only those links. Bare `pnpm link` is pnpm's own command |
| `pnpm skills:update`   | Updates project-scoped agent skills via the skills.sh CLI                                                                                              |
| `pnpm taze`            | Interactive upgrade check for the Node tooling                                                                                                         |

## Behaviour that must not change

- **Configuration lives in the `.gitignore` itself** — no second config file ([ADR-0001](docs/99.adr/0001-keep-the-configuration-in-the-gitignore-itself.md)). The `# stacks:` header is input, the sections are output; `core` is declared, never rendered implicitly.
- **Only `init` detects.** `sync` renders from the header alone and `sync --detect` only proposes — adding a `composer.json` must never quietly rewrite a `.gitignore` ([ADR-0003](docs/99.adr/0003-detect-only-at-init-and-gate-unconfirmed-writes-on-committed-evidence.md)). `init` and `sync` never walk the tree. One exception names, never writes: where a declared stack's newest version gives up a line another stack carries, `check` and `sync` name that stack — only if its committed marker file is present and the header does not declare it — and `check` still exits 0 on that alone ([ADR-0016](docs/99.adr/0016-let-check-and-sync-name-the-stack-a-template-version-hands-a-line-to.md)).
- **Never drop a hand-written line:** one found inside a managed section moves to the free zone. Dedup removes only exact duplicates; equivalent spellings (`.idea`, `.idea/`, `/.idea`, `.idea/*`) are reported, never merged ([ADR-0004](docs/99.adr/0004-rescue-hand-written-lines-and-report-equivalent-spellings.md)). Every non-blank free-zone line survives verbatim and in order — that is what makes a second `sync` a no-op and `check` usable as a gate.
- **A repository path with no exact UTF-8 spelling is refused, never spelled lossily:** a directory argument, the working directory a relative one resolves against, and the `.gitignore`'s canonical target, checked before any read or write (every hop, directory links included; the file is still opened by its own path). A symlinked `.gitignore` whose canonical path cannot be formed is refused; a plain one is read as before. The error names the path with its invalid bytes escaped and exits non-zero. A recursive walk descends into such a directory by its raw path; `check --recursive` fails only on a managed file there, `audit --recursive` warns and leaves it out unread; detection passes over it. Paths stay `String`s; messages, install hints and `self-update` stay lossy.
- **`edit`, `add` and `remove` only rewrite the `# stacks:` line and re-render.**
- **`init` and `edit` are interactive, `add` and `remove` their scriptable form.** `init` asks in two steps: confirm the whole proposal, then a pick over the rest; answering "no" falls back to picking by hand with nothing pre-ticked. `edit` is the same pick over an existing header. The pick is family first: the picked stacks and the families, then one family's multiselect at a time (`src/commands/prompt.rs`), so several hundred stacks stay usable without a new dependency.
- **Never hang or guess without a TTY.** `init` without a TTY (or with `--yes` / `--stacks=`) takes committed detection and writes; `edit` refuses and names `add` / `remove`.
- **Only `repo` signals may write the header unconfirmed.** `repo` and `machine` are proposed together, unsorted; a `hint` (an imported stack whose sign is ambiguous or whose template ignores files projects commit) is named and taken only when picked. `committed_only()` filters to `repo`; `init --yes` and the no-TTY path are its only callers and must say what they skipped and how to add it back. `tests/detect.rs` pins that `.vscode/` and `.idea/` never pass it.

## Where code may touch the world

- **`parse`, `render` and `reconcile` (`src/gitignore/`) touch no filesystem.** Test them with fixture pairs under `tests/fixtures/` (`<name>.in` / `<name>.out`), **never with temporary directories**.
- **Repository files** are read and written only in `src/io.rs`, `src/detect.rs`, `src/discover.rs` and the `check`, `audit` and `info` commands. Keep the commands thin over the pure parts.
- **Network access lives in `src/release.rs` only**, reached from `self-update` and the update notice's background refresh — GitHub's release hosts over HTTPS, every redirect hop checked ([ADR-0013](docs/99.adr/0013-go-online-only-to-update-and-cache-outside-the-repository.md)). `init`, `sync` and `check` never go online; templates are never fetched. Tests use the local server in `tests/self_update.rs`, never the real network.
- **The update path writes outside the repository only:** the cache (`src/update_check.rs`, `$XDG_CACHE_HOME/gitignore-sync/`) and the binary being replaced (`src/release.rs`, `src/commands/self_update.rs`). `src/install.rs` works out how this copy was installed; `self-update` never uses `sudo`.
- **Nothing installs or replaces a binary before its minisign signature and trusted comment verify** ([ADR-0014](docs/99.adr/0014-sign-releases-and-attest-their-provenance.md)). The one exception is the opt-in `install.sh --skip-signature` (neither `minisign` nor `gh` present): SHA-256 only, said on every run. Keep it opt-in.

## Stacks and templates

Sources, in this order: the word of the tool that writes the files, then evidence from the 52 locally cloned `kirchDev` / `TitusKirch` repos — both for the curated stacks in `src/templates.rs` ([ADR-0009](docs/99.adr/0009-accept-stacks-on-the-word-of-the-tool-that-writes-the-files.md)) — then [github/gitignore](https://github.com/github/gitignore), pinned to a commit, for every other stack ([ADR-0015](docs/99.adr/0015-ship-github-gitignore-as-stacks-pinned-to-a-commit.md)). No other template site qualifies. The provenance comment above each curated template names its source; the counts below stay honest, `0` included. Fingerprints are in the README's stack tables.

| Repos | Stacks                                                               |
| ----: | :------------------------------------------------------------------- |
|    52 | `core`, `git`                                                        |
|    50 | `node`                                                               |
|    47 | `agents`                                                             |
|    46 | `tituskirch-skills`                                                  |
|    11 | `dotenv`                                                             |
|     8 | `go`                                                                 |
|     5 | `rust`                                                               |
|     4 | `php`, `turborepo`, `tofu`                                           |
|     3 | `vite`                                                               |
|     2 | `nuxt`                                                               |
|     1 | `laravel`, `tauri`, `storybook`, `gradle`, `playwright`              |
|     0 | `octane`, `python`, `helm`                                           |
|     — | `vscode`, `intellij`, `vim`, `macos`, `windows`, `linux` _(machine)_ |

Why the zeros: `octane` matches `config/octane.php`, which no clone carries today — its lines are `octane:install`'s, as found in `app`, `gildstone` and `mc-network`; `python` is in the estate but triggers no fingerprint, so it is declared by hand (it was contributed for three `kirch-ostendorf` Ansible repos); `helm` ships on its tool's word.

- **Imported stacks change only through `pnpm templates:import <clone>`** (`scripts/import-github-gitignore.ts`), run on a github/gitignore clone checked out at the commit to pin. Never hand-edit `templates/github/` or `templates/imported.json`. The script's `BALLAST` and `EXCLUDED` lists carry a reason per entry, `OURS` maps a template to the curated stack that wins over it, `FAMILY` must name every imported template, and `NAMES` spells a brand the way its project does (`WordPress` → `wordpress`, not `word-press`) — check every new name against it. A new template also gets an entry in `src/fingerprints.rs` or in `UNSIGNED` (`tests/detect.rs`); it is `Repo` only if its sign is unambiguous and its template hides nothing projects commit (`COMMITTED` in `tests/detect.rs`), else `Hint` ([ADR-0017](docs/99.adr/0017-name-a-doubtful-imported-stack-as-a-hint.md)). Prefer `Depends` and `Line` to `Text`, which a comment satisfies. A shipped name never changes and stays reserved after its path is gone, a new curated stack included; a template that changed upstream gets a new version.
- **Add a version, never edit one in place** — `reconcile` reads the version the marker names. `tests/templates.rs` fails on a changed locked version and on an unlocked one; run `pnpm templates:lock` after adding one, and treat a diff on an existing entry as a reviewer question. Dropping a very old version is allowed ([ADR-0005](docs/99.adr/0005-version-templates-append-only-behind-a-lock.md)).
- **No line in two curated stacks**, and **`core` holds `.DS_Store` only** — enforced by `tests/templates.rs` ([ADR-0006](docs/99.adr/0006-give-each-line-one-stack-and-keep-core-to-ds-store.md)). A line an imported template shares is rendered once, by the first declared stack in registry order — curated first — with no marker in the file; of a line one template repeats, the last copy counts; `list` shows it ([ADR-0015](docs/99.adr/0015-ship-github-gitignore-as-stacks-pinned-to-a-commit.md)).
- **Never a bare `.vscode/` or `.idea/`:** `.vscode/*` plus `!` exceptions only for files the estate tracks (`extensions.json`, `settings.json`, `mcp.json`) — the import drops any other. `intellij` ships none.
- **`agents` holds machine-local files only** (`settings.local.json`, `.claude/worktrees/`, `.codex/config.toml` from v2) — the rest of `.claude/`, `.codex/`, `.opencode/` is committed. Ignore the file, never the directory. `.tituskirch-skills.local.json` was in `agents@v3` only; from `agents@v4` it is `tituskirch-skills`', on the skills' word, fingerprinted on the committed `.tituskirch-skills.json`.
- **`node_modules` and `dist` belong to `node`**, not `core` or `go`; `dist/` and `build/` stay out of `python`.
- **`octane`, `php@v2` and `laravel@v2` use their installer's or skeleton's exact spelling**, so a fresh install is absorbed rather than reported. `/auth.json`, `.phpactor.json` and `/.phpstan.cache` are `php`'s; `/storage/pail` is the only `storage/` path a curated template may name (imported ones stay verbatim); the skeleton's `/.codex`, `/.cursor/`, `/.nova`, `/.zed` are in neither.
- **Deliberately absent:** `composer.lock`, `.terraform.lock.hcl`, `Chart.lock`, a bare `charts/` (`helm` names `**/charts/*.tgz` only), `*.jar`, `*.py[cod]`, a `java` or `prisma` stack ([`docs/1.concepts/4.templates.md`](docs/1.concepts/4.templates.md)). The import's exclusion list keeps them out of the imported stacks too; `maven` is imported.
- **Measure before adding a curated stack** with `gitignore-sync audit <dirs…>`, which measures the curated stacks only — never reimplement its semantics. A stack that moves the number by one line ships only on its tool's word ([`docs/2.guides/3.add-a-stack.md`](docs/2.guides/3.add-a-stack.md)).

## Release and distribution

- **One native binary** per `darwin`/`linux` × `arm64`/`x64`, built by `binaries.yml` and called by `release.yml` ([ADR-0011](docs/99.adr/0011-ship-one-native-rust-binary-instead-of-node-single-executables.md)). Archive names carry no version. No Windows binary.
- **npm ships no implementation and no install script** — only `npm/gitignore-sync.mjs` plus one platform package per binary, generated by `scripts/npm-packages.ts` from verified archives.
- **Releases stay a draft until signed:** `binaries` → `assets` → `publish` → crates.io and npm. The release job fails while `minisign.pub` or `MINISIGN_SECRET_KEY_BWS_ID` is a placeholder — never weaken that to an unsigned release.
- **Change signing in all places at once.** The public key is in `minisign.pub`, `install.sh`, `Cargo.toml` (binstall) and the README — `tests/signing.rs` fails when they differ; the trusted comment `gitignore-sync tag=<tag> file=<file> sha256=<digest>` is checked by `src/release.rs`, `install.sh` and the npm job.
- **`GITIGNORE_SYNC_TEST_PUBKEY` works in debug builds only;** `binaries.yml` proves the release binary lacks it.
- **`action.yml` stays a composite action** that downloads and verifies the binary on every run, cache hit included — no Node, no `npx` ([ADR-0012](docs/99.adr/0012-let-the-action-download-and-verify-the-release-binary.md)).
- **Consumers call `gitignore-sync check` through a named script** (`"check:gitignore": "gitignore-sync check"`, run from `check` as `pnpm check:gitignore`) — `_ci-check.yml` runs only named `pnpm` scripts, so a bare command there is skipped.

## Conventions

- **Rust stable, edition 2024** via `rust-toolchain.toml` (channel `stable`, no fixed version, plus components). Run cargo with `--locked`.
- **Node 24 and pnpm 12 serve the maintenance tooling only** (`.nvmrc`, `engines`, `packageManager`); nothing that ships runs on Node except the npm launcher. Not Bun. Leave `pmOnFail` unset in `pnpm-workspace.yaml` (the file says why).
- **oxc, not eslint/prettier.** The TypeScript in `scripts/` and `*.config.ts` stays under `erasableSyntaxOnly` — no enums, no parameter properties — with `.ts` import extensions, so it runs directly on Node 24.
- **Published as the crate `gitignore-sync` and the npm package `@kirchdev/gitignore-sync`;** the commands (`gitignore-sync`, `gis`) and release-please's `package-name` stay unscoped.
- **Never hand-edit a version.** release-please owns `Cargo.toml`, `package.json` and the README's install blocks (between `x-release-please` markers); `--version` comes from `Cargo.toml`, and `tests/version.rs` fails when they disagree. release-please also writes `CHANGELOG.md` and `.release-please-manifest.json`; `release-owned-files.yml` refuses a PR into `dev` that edits any of them.
- **Keep the dependency tree small:** no config-file crate (there is no config file), no second HTTP or TLS stack beside `ureq` with rustls.
- **Keep JavaScript semantics spelled out in `src/js.rs`** (`trim`, `\s`, `localeCompare`, path joining) — files the former TypeScript implementation wrote must render byte for byte the same. Do not swap them for Rust's defaults.
- **Never `--no-verify`** unless explicitly asked: `pre-commit` runs `lint-staged` (skips `README.md`, `AGENTS.md`, `pnpm-lock.yaml`), `commit-msg` runs commitlint.
- **Action pins:** GitHub's own actions by major version (`actions/checkout@v7`), everything else — `kirchDev/workflows` included — by commit SHA with the version as a comment.
- **Secrets:** workflows pass only `BWS_ACCESS_TOKEN`; Bitwarden secret ids are written into the workflow. The minisign secret key has its own id in `MINISIGN_SECRET_KEY_BWS_ID` (`release.yml`).

## Branching

Branch off `dev`, PR into `dev`. `promotion-pr.yml` keeps a draft `dev` → `main` rollup PR open; merge it with a **merge commit, never a squash**, or release-please cuts nothing. `ai/queue-*` branches (`queue-branch.yml`) land by fast-forward after approval (`fast-forward-queue.yml`). `ci.yml` takes no path filter, because `CI / Gate` is a required check.

## Agent permissions

- **`.claude/settings.json` and `.codex/rules/default.rules` carry the same ban list — change both together.** `pnpm check:policy` (`scripts/check-policy-parity.ts`) fails on an undeclared difference and on a stale entry in the script's `DELIBERATE` list, which the rules file header declares too. Neither side normalises flag order or case — `rm -rf /` and `rm -fr /` are separate bans. Check a rule with `codex execpolicy check --pretty --rules .codex/rules/default.rules -- git push --force`.
- **`deny` may be generous** and cover stacks the estate might grow into. It blocks what wrecks the machine or remote state, or destroys work without a recovery path (force-push, `reset --hard`, `stash drop`, `git reflog expire`, `git gc --prune=now`); ordinary local destruction (`rm -rf node_modules`, `docker compose down -v`, deleting a remote branch) must prompt, not be denied.
- **`allow` stays short** — only what runs many times per session (read-only git, `ls`/`grep`/`rg`, the project's check scripts, plain `git push`) — and **never holds a rule that runs arbitrary code** (`pnpm exec turbo run`, `find . *`, a raw `pnpm dlx`, an SQL-executing MCP tool). Permissions cannot see a push's target branch (use branch protection) and miss flags placed before a subcommand.
- **`.tituskirch-skills.json`** configures the TitusKirch skills; reconcile it with `tituskirch-skills-config`. They are installed with `pnpm dlx skills add TitusKirch/skills`, not vendored. Write READMEs with the `/write-readme` skill.
