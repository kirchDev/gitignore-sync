---
title: Ship one native Rust binary instead of Node single executables
description: gitignore-sync is a Rust program; every install path — curl, cargo, npm, the action — runs the same native binary, and Node is left to the repository's own upkeep.
status: accepted
date: 2026-12-04
---

# ADR-0011 — Ship one native Rust binary instead of Node single executables

> **Supersedes** [ADR-0010](/adr/0010-ship-standalone-binaries-as-node-single-executables)

## Context

ADR-0010 answered "run it without Node" by packing Node itself into every
binary. Each archive weighed as much as a node runtime, the packaging rested
on an experimental Node feature, a CommonJS side build and a macOS re-sign,
and the npm package, the action and the binaries were still three ways of
starting a JavaScript bundle. The next requirements — a binary that replaces
itself, verifies signatures and checks for updates — would have grown that
bundle and its dependencies further.

The tool's output is a contract: a `.gitignore` written by one release has to
render byte for byte the same under the next, or `check` turns red on
upgrade. A rewrite therefore had to prove parity before it could replace
anything.

## Decision

- gitignore-sync is a Rust crate at the repository root, and the only
  implementation. It replaced the TypeScript one only after rendering the
  shared fixtures, thousands of real `.gitignore` files and the audit reports
  of the estate identically.
- Every release builds one native binary per platform — static on Linux
  (musl), linked only against the system libraries on macOS, as Apple
  requires. curl, `cargo binstall`, the npm package and the GitHub Action all
  run that binary; `cargo install` builds the same crate.
- The npm package is a thin launcher plus one optional dependency per
  platform that carries the binary. It contains no implementation.
- Where the old implementation's output depended on JavaScript semantics —
  whitespace trimming, locale-aware sorting, path joining — the Rust code
  spells those semantics out rather than adopting Rust's defaults.
- Node remains in the repository for maintenance tooling only.

## Consequences

- A binary is a few megabytes, starts instantly and needs no runtime; the
  tests exercise exactly what ships.
- Contributors need a Rust toolchain; the repository pins its channel.
- The npm launcher still needs Node to start, which is acceptable: whoever
  installs through npm has it.
- JavaScript-compatibility helpers stay in the code for as long as files
  written by the old implementation exist — which is indefinitely.

## Alternatives considered

- **Keep Node single executables.** Rejected for the size, the experimental
  packaging and the runtime every install would keep carrying.
- **`bun build --compile` or `deno compile`.** Rejected in ADR-0010 for
  running on a runtime the tests do not use; that reason still holds.
- **Go.** A static binary as well. Rust won because a port in Rust had
  already proven parity, and its crates for minisign, TLS and archives
  covered the update path without a runtime.
