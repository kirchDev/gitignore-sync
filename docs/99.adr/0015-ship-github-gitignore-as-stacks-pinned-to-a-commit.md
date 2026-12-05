---
title: Ship github/gitignore as stacks, pinned to a commit
description: The github/gitignore templates ship as stacks from a vendored copy pinned to one commit; the curated stacks come first, and a line two declared stacks share is rendered once, by the first in registry order.
status: accepted
date: 2026-12-05
---

# ADR-0015 — Ship github/gitignore as stacks, pinned to a commit

> **Partly supersedes** [ADR-0006](/adr/0006-give-each-line-one-stack-and-keep-core-to-ds-store):
> a line may now live in two stacks and is rendered once; `core` still holds
> `.DS_Store` alone.
>
> **Partly supersedes** [ADR-0009](/adr/0009-accept-stacks-on-the-word-of-the-tool-that-writes-the-files):
> github/gitignore becomes a source; the curated stacks still ship only on an
> audit or their tool's word.

## Context

Growing only on an audit or a tool's own word left whole ecosystems without a
stack: C, C++, .NET, CMake, Unity, Unreal, Godot and most languages without a
scaffold got `core` and the machine stacks, nothing for what their toolchain
writes. [github/gitignore](https://github.com/github/gitignore) covers that
ground — 316 templates under CC0, maintained, with a history a commit can pin.
Its templates overlap: 511 of its 4229 distinct lines appear in more than one
(`*.o` in 29), which ADR-0006's one-line-one-stack rule cannot absorb without
rewriting them.

## Decision

- **github/gitignore is an accepted source.** Order of sources: the tool's own
  word, then the estate, then github/gitignore. A curated stack keeps its name
  and template where github/gitignore has one for the same thing
  (`Global/VisualStudioCode` is `vscode`).
- **Pinned and vendored.** `pnpm templates:import` copies a clone at one
  commit into `templates/github/` — byte for byte as git stores them, read
  from the commit's tree rather than the checkout, links as their relative
  upstream target, with its CC0 licence and the repository and commit — and writes `templates/imported.json`, which the
  binary embeds. Neither is edited by hand. A template that changed on a later
  import is a new version
  ([ADR-0005](/adr/0005-version-templates-append-only-behind-a-lock)).
- **Imported verbatim, minus ballast.** Every pattern line as written; comments
  stay in the copy. Generic patterns (`*.log`, `**/*.log`, `*.bak`, `*.tmp`),
  files meant to be committed (`composer.lock`, also anchored) and bare editor
  directories are on the import script's exclusion list, each with its reason,
  and so is a `!.vscode/` exception for any file but `extensions.json`,
  `settings.json` and `mcp.json`. Of a line a template repeats, the last copy
  is kept, since git takes the last match. `Java` is not imported, `Maven` is.
- **Names:** lowercase kebab-case of the template's last path segment, symbols
  spelled out (`C++` → `cpp`, `UnrealEngine` → `unreal-engine`). A brand
  keeps the spelling its project uses, from a hand-kept list in the import
  script (`WordPress` → `wordpress`, `TeX` → `tex`, `GitHubPages` →
  `github-pages`), so splitting at the capitals only separates genuine words.
  A shipped
  name never changes, and stays reserved once its path is gone upstream. A new
  template whose name one of ours, a shipped one or a second new template
  holds is qualified with its parent directory, and the next one up while that
  is taken; the import fails rather than emit a name twice.
- **A shared line renders once, in registry order.** The curated stacks come
  first, the imported ones follow by name. A line goes to the first declared
  stack in that order that carries it, whatever order the header names them
  in. Of a line a template repeats, the last copy is the one placed. Nothing
  marks the skipped line in the file; `list` shows per stack which
  lines an earlier block covers. A block whose every line is covered stays,
  empty, so header and blocks still match one to one. Rescue follows the same
  order: a line in a block that an earlier block took was never this block's
  and moves to the free zone like any hand-written line.
- **Detection grows in waves.** Only stacks with a fingerprint are proposed;
  the rest are declared through `add` or `edit`, like `python`'s fingerprint
  misses. `init` keeps proposing only what it recognises.
- Among the curated stacks a line still has one owner, and `core` still holds
  `.DS_Store` alone.

## Consequences

- Several hundred stacks are selectable; `edit` groups them by family and
  `list` prints them by family with their source and commit.
- Dropping a stack hands its shared lines to the next declared one on the
  next `sync`; the empty block refills when the stack that covered it goes.
- A repository that already ignores a line a newly declared stack also
  carries sees it absorbed from the free zone, as with any stack.
- Imported blocks are long and keep upstream's spellings, so they differ from
  the curated house style; equivalent spellings two blocks bring together
  (`node_modules`, `node_modules/`) are reported like any others, never
  merged, and never fail `check`
  ([ADR-0004](/adr/0004-rescue-hand-written-lines-and-report-equivalent-spellings)).
- `audit` and the discovery skip list stay on the curated stacks: an
  imported template would otherwise cover what a new curated stack is
  measured for, and name directories like `lib/` as build output. An
  imported block found in a measured file counts as input, like hand-written
  lines.

## Alternatives considered

- **Fixed ownership at import**, assigning each shared line to one stack or a
  group stack such as `native`. Rejected: it rewrites the templates, so they
  stop being a verbatim, re-importable copy.
- **A comment in place of a skipped line** (`# *.o: already in c`). Rejected:
  `reconcile` would have to recognise it to keep a second `sync` a no-op, and
  `list` can show the same without touching the file.
- **Grow only on each tool's word.** Rejected: slow, and it leaves C, C++ and
  most languages without a scaffold uncovered.
- **Mirror gitignore.io.** Rejected: its template source is no longer public,
  so it cannot be pinned, and its combined variants duplicate one another.
