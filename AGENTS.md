# AGENTS.md

`gitignore-sync` is a Rust CLI that keeps a managed region in a repository's `.gitignore` up to date and leaves every other line alone. Node and pnpm run the maintenance tooling and the website in `apps/www`, which has its own lockfile. Where a change starts is in [`docs/7.contributing/3.code-boundaries.md`](docs/7.contributing/3.code-boundaries.md).

## Commands

| Command                           | Note                                                                                                                                     |
| :-------------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm check`                      | **The gate**, and what CI runs: Rust and script tests, every linter and formatter, the policy check, this repo's own `.gitignore`          |
| `pnpm check:fix`                  | Fixes lint and formatting. `pnpm format` only checks                                                                                     |
| `pnpm templates:lock`             | Run after adding a template version. A changed entry in the lock diff means a shipped version was edited                                  |
| `pnpm docs:stacks`                | Rewrites the stack list and the website's stack numbers. Run after a stack, a fingerprint or `CURATED` in `tests/stack_list.rs` changes |
| `pnpm templates:import <clone>`   | The only way imported stacks change ([guide](docs/7.contributing/6.import-github-gitignore.md))                                                |
| `pnpm run link`                   | Links a release build into `~/.local/bin`; `pnpm run unlink` removes it. Bare `pnpm link` is pnpm's own command                          |

Run cargo with `--locked`.

## Never

- **Never edit a shipped template version** — append a new one. Files out there name the old version, and `reconcile` reads it to tell template lines from hand-written ones.
- **Never hand-edit `templates/github/`, `templates/imported.json`, `tests/templates.lock.json`, `docs/6.reference/3.stacks.md` or `apps/www/app/stack-numbers.json`** — the commands above write them.
- **Never hand-edit a version, `CHANGELOG.md` or an `x-release-please` block in the README or the docs** — bumpthis owns them, and a check refuses the PR. It refuses any edit to `README.md` and `docs/1.getting-started/1.installation.md`; one outside the blocks needs the `release-please: override` label.
- **Never drop a hand-written line.** One found inside a managed block moves to the free zone; only exact duplicates are removed, other spellings are reported.
- **Never let `sync` or `check` change the declared stacks.** Only `init` detects, and without a confirmation it writes `repo` signals only. Without a terminal no command may wait for input.
- **Never add a configuration file** — the `# stacks:` line is the configuration.
- **Never reach the network outside `src/release.rs`, or a file from `src/gitignore/`.** Only `self-update` and the update notice's refresh go online.
- **Never spell a repository path lossily** — refuse it, as `src/io.rs` does.
- **Never weaken a signature check** or let a release go out unsigned: `draft = true` in `bumpthis.toml` hides it until its files are signed. `install.sh --skip-signature` stays opt-in.
- **Never use `--no-verify`** unless asked to.

## Traps

- **Rust's `trim`, sorting and path joining differ from `src/js.rs`** — use the latter, or files written by the former TypeScript version render differently.
- **`parse`, `render` and `reconcile` are tested with fixture pairs** in `tests/fixtures/`, never with temporary directories.
- **A line belongs to one curated stack, and `core` holds `.DS_Store` only.** Never ignore a bare `.vscode/` or `.idea/`: it disables every `!` exception below it.
- **Lines such as `composer.lock`, `*.jar` or `Chart.lock` are missing on purpose** — read [`docs/2.concepts/4.templates.md`](docs/2.concepts/4.templates.md) before adding one.
- **`skills/gitignore-sync/SKILL.md` is shipped to users** and quotes commands, statuses and warnings — change it together with them; `tests/skill.rs` compares.
- **`gitignore-sync audit` measures stack coverage** — do not reimplement it in a script.
- **Every `:partly` comparison cell needs a short hover note** backed by project docs or code. See [Editing a comparison](docs/7.contributing/8.website.md#edit-a-comparison).
- **The release key and the signed comment are repeated in several files** — change them together; `tests/signing.rs` compares them.
- **`.claude/settings.json` and `.codex/rules/default.rules` forbid the same commands** — change both ([how](docs/7.contributing/7.agent-permissions.md)).
- **`ci.yml` takes no path filter** — `CI / Gate` is a required check, and one that never reports blocks the merge.
- **GitHub's own actions are pinned by major version, all others by commit SHA** with the version as a comment.
- **Workflows read their secrets from the environments `release`, `homebrew` and `docs`** — all three admit only `main` and are managed in `kirchDev/infrastructure`.
- **The promotion PR from `dev` to `main` takes a merge commit** — after a squash, bumpthis cuts no release.
- **Keep the dependency tree small:** no second HTTP or TLS stack beside `ureq` with rustls.

## Where it is decided

- Branches, commits, pull requests — [`CONTRIBUTING.md`](CONTRIBUTING.md). Work branches off `dev` and goes back into it.
- How the tool behaves, and why — [`docs/2.concepts/`](docs/2.concepts/)
- Settled decisions — [`docs/99.adr/`](docs/99.adr/index.md). Change one only against its reason, as a new ADR.
- Adding or changing a stack — [`docs/7.contributing/`](docs/7.contributing/index.md), with the rules in [`docs/2.concepts/4.templates.md`](docs/2.concepts/4.templates.md)
- Releases and signing — [`docs/7.contributing/2.releases.md`](docs/7.contributing/2.releases.md)
- The website, gitignore-sync.dev — [`docs/7.contributing/8.website.md`](docs/7.contributing/8.website.md)
