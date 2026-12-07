---
title: Publish to Homebrew through the shared tap
description: Homebrew users install the signed release binaries from kirchDev/homebrew-tap; the release verifies them and writes their checksums into the formula, and self-update leaves such a copy to brew.
status: accepted
date: 2026-12-07
---

# ADR-0019 — Publish to Homebrew through the shared tap

## Context

Many macOS and some Linux users manage their tools with Homebrew. A copy
installed there belongs to Homebrew, and replacing its file would leave
Homebrew's records wrong. Homebrew checks a download against the SHA-256 in
the formula and knows nothing of our signatures (ADR-0014).

## Decision

- The formula lives in `kirchDev/homebrew-tap`, the tap kirchDev's tools
  share, and installs the release binaries.
- After a release is public, its workflow verifies the archives against the
  release key and only then commits their checksums to the tap.
- `self-update` recognises a copy in Homebrew's Cellar and runs `brew`. It
  never replaces a file there.
- The latest version still comes from the GitHub release, not from the tap.

## Consequences

- A formula can only name archives the release key signed, unless someone
  with write access to the tap changes it by hand.
- The release needs write access to a second repository, limited to the
  tap's contents.
- The tap follows a release by some minutes. In between, `self-update` finds
  that `brew` installed nothing newer, says so and fails.

## Alternatives considered

- **homebrew-core.** Rejected: no tap to maintain, but its own acceptance
  rules and review decide when a release reaches users.
- **Look up the version in the tap.** Rejected: it would close the gap of
  some minutes, and add a second source the binary has to reach (ADR-0013).
- **Build from source in the formula.** Rejected: it needs a Rust toolchain
  on every machine and installs something other than the signed binary.
