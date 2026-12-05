---
title: Let check and sync name the stack a template version hands a line to
description: When a declared stack's newest version gives up a line another stack now carries, check and sync name that stack — only where its committed marker is present and the header does not declare it — and never write or fail on it.
status: accepted
date: 2026-12-05
---

# ADR-0016 — Let check and sync name the stack a template version hands a line to

> **Partly supersedes** [ADR-0003](/adr/0003-detect-only-at-init-and-gate-unconfirmed-writes-on-committed-evidence):
> `check` and `sync` may now name a stack a template version hands a line to;
> they still never write the header from detection.

## Context

`agents@v3` ignored `.tituskirch-skills.local.json`, the TitusKirch skills'
never-committed config, although the skills are not an agent and `init` had
no way to tell a repository uses them. The line belongs to a stack of its
own, `tituskirch-skills`, recognised by the committed `.tituskirch-skills.json`
(46 of the 52 cloned repositories). A line lives in one stack
([ADR-0006](/adr/0006-give-each-line-one-stack-and-keep-core-to-ds-store)), so
`agents@v4` drops it.

`sync` renders from the header alone. A repository moving from `agents@v3` to
`agents@v4` would therefore stop ignoring the file unless someone also
declares the new stack — and nothing would tell them.

## Decision

- Where a declared stack gives up a line — present in the version its block's
  marker names or any later one, absent from the newest — that another stack's
  newest version carries, `check` and `sync` name that stack and the command
  that adds it (`gitignore-sync add tituskirch-skills`). Every handover
  between the marker and the newest counts, so a block on `agents@v3` hears of
  v4's even after a v5 ships, while one on v4 does not. A block already on the
  newest version counts the newest transition: the hint stands while
  `agents@v4` is newest.
- When the directory is not the one the command ran in, the command carries
  it as `--dir=<path>`: absolute, resolved the way the command resolves it
  (`..` lexically, then symlinks), shell-quoted, and in the `=` form so a
  directory starting with `-` is never read as a flag. A path that is not
  valid UTF-8 has no lossless spelling, and a lossy one can name another
  directory: then the hint names the stack and says why, and prints no
  command.
- Only when that stack's committed marker is in the repository and the header
  does not declare it. The marker is a `repo` fingerprint's own file, checked
  by name — for `tituskirch-skills` a file, never a directory of that name; a
  pattern fingerprint never counts, because matching it walks the
  tree.
- The hint never writes and never fails: `sync` still renders from the header
  alone, and `check` exits 0 on the hint alone.
- The rule is general, not a special case; `agents@v4` handing
  `.tituskirch-skills.local.json` to `tituskirch-skills` is its only instance
  today.

## Consequences

- A repository upgrading past `agents@v3` hears which stack to add, on its
  next `check` or `sync`, as long as it still has not declared it.
- "Only `init` detects" gains one narrow exception: naming, never writing.
  Adding a file still never rewrites a `.gitignore`.
- Updating gitignore-sync turns no consumer's CI red through the hint; a stale
  block fails `check` as it always has, until the next `sync`.

## Alternatives considered

- **Keep the line in `agents@v4` for one release, drop it later.** Rejected:
  it only postpones the same silent loss to the later version.
- **Leave the line in `agents` and give the new stack nothing yet.** Rejected:
  the line stays with a stack whose tool did not write it, and `init` still
  cannot recognise the skills.
- **Let `sync` add the stack itself.** Rejected: that is detecting on every
  `sync`, which ADR-0003 rules out for good reason.
