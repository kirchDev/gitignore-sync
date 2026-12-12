# Contributing to gitignore-sync

Thanks for helping out 🙌 — this guide covers how work is done in this repository.

This project follows the [Contributor Covenant Code of Conduct](CODE_OF_CONDUCT.md).

## Reporting issues

- **Questions, ideas, possible bugs:** the [Discord forum](https://discord.kirch.dev/).
- **Confirmed bugs:** a [bug report](https://github.com/kirchDev/gitignore-sync/issues/new?template=bug_report.yml), with a minimal reproduction.
- **Feature requests:** a [feature request](https://github.com/kirchDev/gitignore-sync/issues/new?template=feature_request.yml).
- **Security vulnerabilities:** never a public issue — see [SECURITY.md](SECURITY.md).

## Development setup

Rust through [rustup](https://rustup.rs/) (it installs the toolchain `rust-toolchain.toml` pins on first use), plus Node **24+**, **pnpm 12** and `git` for the repo's tooling:

```bash
git clone https://github.com/kirchDev/gitignore-sync.git
cd gitignore-sync
pnpm install   # wires the husky hooks
```

### Trying the CLI locally

```bash
pnpm run link         # release build, linked into ~/.local/bin as gitignore-sync and gis
gitignore-sync info   # should print `linked / dev build`
```

The link points at the binary cargo actually built, in `target/release/` or under `CARGO_TARGET_DIR`; `gis` is linked only where no other `gis` on your PATH would be covered. `pnpm build` updates the linked binary in place. `pnpm run unlink` removes the links, and only links that point at this work tree's build. `GITIGNORE_SYNC_INSTALL_DIR` picks another directory than `~/.local/bin`.

## Adding or changing a stack

A new curated stack needs evidence first: run `gitignore-sync audit` over real repositories, or name the tool that writes the files. The guides have the steps and a checklist:

- [Add a stack](docs/7.contributing/2.add-a-stack.md)
- [Change a template](docs/7.contributing/3.change-a-template.md)
- [Import a newer github/gitignore](docs/7.contributing/4.import-github-gitignore.md)

For any other change, [Code boundaries](docs/7.contributing/1.code-boundaries.md) says where to start.

## Running the suite

`pnpm check` is the gate CI runs; `pnpm check:fix` fixes lint and format. Every script is in [`package.json`](package.json); the ones that need a note are in [AGENTS.md](AGENTS.md#commands).

## Brand

Write `#g:` for the mark and `#gitignore-sync:` for the wordmark in plain text. The blue hash and colon come from the editable `# stacks:` header. The letters use the ink color. The SVGs outline DejaVu Sans Mono Bold (700).

On a color terminal, `--version` (`-V` or `-v`) prints the bold wordmark in the dark terminal palette followed by the version number, while redirected output, a nonempty `NO_COLOR`, or `TERM=dumb` gives the bare version number.

| Theme | Hash and colon | Ink       | Background | ANSI truecolor    | ANSI 256  |
| ----- | -------------- | --------- | ---------- | ----------------- | --------- |
| Light | `#0369a1`      | `#15171e` | `#ffffff`  | `38;2;3;105;161`  | `38;5;25` |
| Dark  | `#38bdf8`      | `#e8ebf2` | `#0b0f17`  | `38;2;56;189;248` | `38;5;75` |

The [brand directory](docs/_assets/brand/) holds `mark.svg`, `wordmark.svg` and their `-dark.svg` variants. Both favicons follow the reader's color scheme. Use `favicon-small.svg` at 16 px. The [theme file](docs/_assets/brand/theme.json) lists the palette, font stack and terminal colors. When updating the artwork, copy `favicon.svg` and both wordmarks to [the site's public directory](apps/www/public/). The whole description, with the asset table and the typeface's licence, is in [Branding](docs/7.contributing/8.branding.md).

## Branching & PRs

1. Branch off `dev` and open the PR against `dev`; never push to `main` or `dev` directly.
2. Conventional Commits, enforced by commitlint — e.g. `feat(templates): add the go stack`; breaking changes as `feat!:` or a `BREAKING CHANGE:` footer.
3. One concern per PR, with the docs it affects.
4. Test `parse`, `render` and `reconcile` with fixture pairs in `tests/fixtures/` (`<name>.in` / `<name>.out`), never with a temporary directory.

## Style & quality gates

Husky runs `lint-staged` (oxlint + oxfmt) before a commit and commitlint on its message. If a hook fails, fix it and commit again — never `--no-verify`.

## Website

gitignore-sync.dev renders the pages in `docs/` from `apps/www`, which has its own lockfile. How to run and build it, and when a docs change goes online, is in [The website](docs/7.contributing/7.website.md).

Every `:partly` comparison cell needs a short hover note backed by project docs or code. Follow [Editing a comparison](docs/7.contributing/7.website.md#edit-a-comparison) when updating comparison tables.

## Releases

Releases are automated with [release-please](https://github.com/googleapis/release-please) on `main`: work reaches it through the `dev` → `main` promotion PR, and release-please then opens the release PR that sets the version and `CHANGELOG.md`. Never hand-edit a version or the changelog. The steps after that are in [Releases and signing](docs/7.contributing/5.releases.md).

## Agent instructions

Coding agents follow [AGENTS.md](AGENTS.md); how it is loaded and what agents may run is in [Agent permissions](docs/7.contributing/6.agent-permissions.md).

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
