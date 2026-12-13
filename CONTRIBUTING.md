# Contributing to gitignore-sync

Thanks for helping out 🙌 — this guide covers how work is done in this repository.

This project follows the [Contributor Covenant Code of Conduct](CODE_OF_CONDUCT.md).

## Reporting issues

- **Questions, ideas, possible bugs:** the [Discord forum](https://discord.kirch.dev/).
- **Confirmed bugs:** a [bug report](https://github.com/kirchDev/gitignore-sync/issues/new?template=bug_report.yml), with a minimal reproduction.
- **Feature requests:** a [feature request](https://github.com/kirchDev/gitignore-sync/issues/new?template=feature_request.yml).
- **Security vulnerabilities:** never a public issue — see [SECURITY.md](SECURITY.md).

## Development setup

See [Development](docs/7.contributing/1.development.md) to set up a checkout and try the CLI locally.

## Adding or changing a stack

A new curated stack needs evidence first: run `gitignore-sync audit` over real repositories, or name the tool that writes the files. The guides have the steps and a checklist:

- [Add a stack](docs/7.contributing/4.add-a-stack.md)
- [Change a template](docs/7.contributing/5.change-a-template.md)
- [Import a newer github/gitignore](docs/7.contributing/6.import-github-gitignore.md)

For any other change, [Code boundaries](docs/7.contributing/3.code-boundaries.md) says where to start.

## Running the suite

Run `pnpm check` before opening a PR. See [Run the checks](docs/7.contributing/1.development.md#run-the-checks) for what the gate covers and when the site builds run. Every script is in [`package.json`](package.json), with notes in [AGENTS.md](AGENTS.md#commands).

## Branding

See [Branding](docs/7.contributing/9.branding.md) for the wordmark, favicon, terminal palette and rebuild instructions.

## Branching & PRs

1. Branch off `dev` and open the PR against `dev`; never push to `main` or `dev` directly.
2. Conventional Commits, enforced by commitlint — e.g. `feat(templates): add the go stack`; breaking changes as `feat!:` or a `BREAKING CHANGE:` footer.
3. One concern per PR, with the docs it affects.
4. Test `parse`, `render` and `reconcile` with fixture pairs in `tests/fixtures/` (`<name>.in` / `<name>.out`), never with a temporary directory.

## Style & quality gates

Husky runs `lint-staged` (oxlint + oxfmt) before a commit and commitlint on its message. If a hook fails, fix it and commit again — never `--no-verify`.

## Website

gitignore-sync.dev renders the pages in `docs/` from `apps/www`, which has its own lockfile. How to run and build it, and when a docs change goes online, is in [The website](docs/7.contributing/8.website.md).

Every `:partly` comparison cell needs a short hover note backed by project docs or code. Follow [Editing a comparison](docs/7.contributing/8.website.md#edit-a-comparison) when updating comparison tables.

## Releases

Releases are automated with [release-please](https://github.com/googleapis/release-please) on `main`: work reaches it through the `dev` → `main` promotion PR, and release-please then opens the release PR that sets the version and `CHANGELOG.md`. Never hand-edit a version or the changelog. The steps after that are in [Releases and signing](docs/7.contributing/2.releases.md).

## Agent instructions

Coding agents follow [AGENTS.md](AGENTS.md); how it is loaded and what agents may run is in [Agent permissions](docs/7.contributing/7.agent-permissions.md).

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
