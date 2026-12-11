# Security Policy

## Supported Versions

This tool follows [Semantic Versioning](https://semver.org/). Security fixes are applied to the latest release only. There are no maintenance branches to back-port fixes to; upgrade to the current release.

While the tool is pre-1.0, only the **latest `0.x` release** receives security updates. Breaking changes may ship in minor versions per SemVer's `0.x` exception — please pin the version you install where it matters, such as the GitHub Action's `version` input or a dev dependency.

|        Version         | Supported |
| :--------------------: | :-------: |
|     `0.x` (latest)     |    ✅     |
| `< 0.x` (older minors) |    ❌     |

Once `1.0.0` is released, this table will be updated to reflect the supported major lines.

## Reporting a Vulnerability

**Please do not file a public GitHub issue for security problems.**

In the context of this CLI, a "vulnerability" typically means:

- A path traversal or write outside the repository the CLI was pointed at.
- A rendered block that silently drops or leaks lines the user wrote by hand.
- A way to make `install.sh`, `self-update` or the GitHub Action run a binary this project did not release.
- An insecure default in a shipped workflow (e.g. overly broad `permissions`).
- A dependency in `Cargo.toml` or `package.json` that introduces a known CVE.

Use one of the following private channels:

1. **GitHub Private Vulnerability Reporting** (preferred): open a private advisory at <https://github.com/kirchDev/gitignore-sync/security/advisories/new>.
2. **Email**: [titus.kirch@kirch.dev](mailto:titus.kirch@kirch.dev). PGP available on request.

Please include:

- A description of the vulnerability and its impact.
- Steps to reproduce (a minimal `.gitignore` and the command you ran are ideal).
- The affected version(s), as `gitignore-sync --version` prints them.
- Any suggested fix, if you have one.

### What to expect

| Stage                        | Target timeline                                   |
| :--------------------------- | :------------------------------------------------ |
| Acknowledgement of report    | within **3 business days**                        |
| Initial assessment & triage  | within **7 business days**                        |
| Patch released (if accepted) | depends on severity — critical issues prioritised |
| Public disclosure & advisory | coordinated with reporter after the patch ships   |

If the report is **declined** (e.g. behaviour is intentional, out of scope, or a duplicate), you will receive a written explanation. You may publish your findings after we close the report.

### Scope

`gitignore-sync` is a **CLI shipped as a native binary**, through GitHub releases, crates.io and npm. It reads and rewrites a repository's `.gitignore` on the machine it runs on. It goes online only to look up and install its own updates, and replaces no binary before the release's signature verifies ([Update the binary](docs/5.binary/1.update-the-binary.md)).

## Credit

Reporters who follow this process responsibly are credited in the [CHANGELOG](CHANGELOG.md) and the corresponding GitHub Security Advisory, unless they prefer to remain anonymous.

---

Maintained by [Titus Kirch](https://github.com/TitusKirch/) / [IT-Dienstleistungen Titus Kirch](https://kirch.dev).
