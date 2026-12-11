<div align="center">

<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/_assets/brand/wordmark-dark.svg">
    <img src="docs/_assets/brand/wordmark.svg" alt="gitignore-sync" height="48">
  </picture>
</h1>

**Keeps your `.gitignore` maintained, not generated — curated blocks in a region the tool owns, everything else untouched**

[![Release](https://img.shields.io/github/v/release/kirchDev/gitignore-sync?style=flat-square&color=0369a1)](https://github.com/kirchDev/gitignore-sync/releases/latest)
[![crates.io](https://img.shields.io/crates/v/gitignore-sync.svg?style=flat-square&color=0369a1)](https://crates.io/crates/gitignore-sync)
[![npm Version](https://img.shields.io/npm/v/@kirchdev/gitignore-sync.svg?style=flat-square&color=0369a1)](https://www.npmjs.com/package/@kirchdev/gitignore-sync)
[![Downloads](https://img.shields.io/npm/dm/@kirchdev/gitignore-sync.svg?style=flat-square&color=0369a1)](https://www.npmjs.com/package/@kirchdev/gitignore-sync)
[![Tests](https://img.shields.io/github/actions/workflow/status/kirchDev/gitignore-sync/ci.yml?branch=dev&style=flat-square&label=tests)](https://github.com/kirchDev/gitignore-sync/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/npm/l/@kirchdev/gitignore-sync.svg?style=flat-square&color=10b981)](LICENSE)

**[📚 Documentation](https://gitignore-sync.dev)**

</div>

---

![init finds the stacks of a small Nuxt repository and writes its .gitignore, add adds vscode, check reports that the file is in sync](.github/assets/demo.gif)

```bash
gis init     # fingerprint the repo, confirm, write the region
gis sync     # re-render it, any time, as often as you like
```

That's it — `gis` is the short name of `gitignore-sync`, one native binary with no runtime. Unlike fetch-and-dump tools such as `gitignore.io`, `gig` or `ignr`, it keeps the blocks it owns current, and every line you wrote yourself survives verbatim.

## 📦 Install & run

On Linux and macOS:

<!-- x-release-please-start-version -->

```bash
(set -e; d="$(mktemp -d)"; trap 'rm -rf -- "${d:?}"' EXIT; cd "${d:?}"
  curl -fsSLO https://raw.githubusercontent.com/kirchDev/gitignore-sync/v0.10.1/install.sh
  sh install.sh)
```

<!-- x-release-please-end -->

It installs `gitignore-sync` and the short name `gis` into `~/.local/bin`, after checking the archive's SHA-256 and its signature. It never runs `sudo`; `--dir` picks another directory, `--version` another release. Afterwards `gitignore-sync self-update` keeps it current. The native binary and `install.sh` ship from v0.7.0 on.

<details>
<summary>How to check the script before it runs</summary>

What the installer checks is on [Installation](https://gitignore-sync.dev/getting-started/installation). The install command downloads the script whole into a private directory of its own, removed afterwards, before it runs: a cut-off transfer runs nothing, and no file of yours is overwritten.

That command takes `install.sh` from the release tag in this repository. To verify the script itself first, check it against the release key — in a private directory again, and only a signature whose signed comment names this release's `install.sh` counts:

<!-- x-release-please-start-version -->

```bash
(set -e; d="$(mktemp -d)"; trap 'rm -rf -- "${d:?}"' EXIT; cd "${d:?}"
  curl -fsSLO https://github.com/kirchDev/gitignore-sync/releases/download/v0.10.1/install.sh
  curl -fsSLO https://github.com/kirchDev/gitignore-sync/releases/download/v0.10.1/install.sh.sig
  minisign -V -P RWR284tUOD7ful9WRVyLZ1vJNvk0zHSURT4Rv49z/infgx48VXYvZn9C -m install.sh -x install.sh.sig | grep -Fq 'tag=v0.10.1 file=install.sh '
  sh install.sh --dir "$HOME/.local/bin")
```

<!-- x-release-please-end -->

The key is also in [`minisign.pub`](minisign.pub).

</details>

With Homebrew, Rust, or through npm:

```bash
brew install kirchdev/tap/gitignore-sync
cargo binstall --only-signed gitignore-sync   # the signed release binary; or: cargo install --locked gitignore-sync
pnpm add -g @kirchdev/gitignore-sync          # npm i -g / yarn global add / bun add -g all work
```

Or run it without installing: `npx @kirchdev/gitignore-sync <command>`. Windows has no binary. cargo puts only `gitignore-sync` on the PATH; the installer, Homebrew and npm add the short name `gis` beside it. [Installation](https://gitignore-sync.dev/getting-started/installation) compares the channels, and the [first run](https://gitignore-sync.dev/getting-started/first-run) takes it from there.

## 🎨 Assets & branding

The mark `#g:` and the wordmark `#gitignore-sync:` take their blue hash and colon from the `# stacks:` header line the tool writes.

> [!NOTE]
> The wordmark is **AI-assisted placeholder artwork** — a stand-in to be replaced at some point, with no fixed timeline. No image generator was involved: it is typeset, not drawn.

Files, colours and the typeface are on the [Branding](https://gitignore-sync.dev/contributing/branding) page.

## 🤝 Contributing

PRs welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

## 🛣️ Versioning

[Semantic Versioning](https://semver.org/) via [release-please](https://github.com/googleapis/release-please) — see [CHANGELOG.md](CHANGELOG.md).

## 📄 License

[MIT](LICENSE) © [Titus Kirch](https://github.com/TitusKirch/) / [IT-Dienstleistungen Titus Kirch](https://kirch.dev)
