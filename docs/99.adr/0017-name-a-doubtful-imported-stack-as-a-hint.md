---
title: Name a doubtful imported stack as a hint
description: Detection gains a third source, hint, for an imported stack whose sign other tools share or whose template ignores files projects commit. It is named and taken only when someone picks it.
status: accepted
date: 2026-12-07
---

# ADR-0017 — Name a doubtful imported stack as a hint

> **Partly supersedes** [ADR-0003](/adr/0003-detect-only-at-init-and-gate-unconfirmed-writes-on-committed-evidence):
> there are two fingerprint tables and three sources, and the proposal leaves
> the third one out. Only `repo` signals still write the header unconfirmed.

## Context

The stacks imported from github/gitignore
([ADR-0015](/adr/0015-ship-github-gitignore-as-stacks-pinned-to-a-commit)) need
fingerprints, or `init` finds next to none of them. Their templates were
written to be copied by hand and trimmed, not applied unasked: `dart` ignores
`*.js`, `cpp` and `cmake` every `Makefile`, `c` a Go module's `go.mod`,
`visual-studio` the `*.meta` files of a Unity project. Other stacks have no
sign of their own: `.pde` is a Processing and an Arduino sketch.

The evidence is committed, so `machine` is the wrong word for it. As `repo`, it
would let `init --yes` hide files from the next commit without anyone noticing.

## Decision

- A third source, `hint`, for an imported stack whose sign is shared with other
  tools or whose template ignores files projects commit.
- `init` and `sync --detect` name a hint; where nothing is asked, with the
  command that adds it. It is in no proposal, and the pick marks it `possible`
  instead of `detected`.
- An imported stack is `repo` only where its sign is the tool's own and its
  template hides nothing on the list of commonly committed files in
  `tests/detect.rs`. A manifest counts by what it depends on, not by a word in
  it.
- The imported stacks' fingerprints are a table of their own,
  `src/fingerprints.rs`. There is still one detection pass.

## Consequences

- `init --yes` finds fewer stacks than `init` names: a C or Kotlin repository
  needs an `add`.
- A template that stops hiding such files upstream can become `repo`; one that
  starts to fails the test.

## Alternatives considered

- **Trim the templates until each is safe.** Rejected as the rule: it would make
  every import a fork to maintain. Single lines stay possible through the
  import's exclusion list, as for Maven's wrapper jar.
- **No fingerprint for a doubtful stack.** Rejected: most people would never
  learn that the stack exists.
- **Propose it like a `machine` signal.** Rejected: one Enter takes the whole
  proposal.
