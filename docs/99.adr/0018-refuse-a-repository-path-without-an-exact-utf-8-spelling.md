---
title: Refuse a repository path without an exact UTF-8 spelling
description: A repository path that is not valid UTF-8 is refused before anything is read or written, because its lossy spelling can name a different directory; a recursive walk still passes through such directories by their raw path.
status: accepted
date: 2026-12-06
---

# ADR-0018 — Refuse a repository path without an exact UTF-8 spelling

## Context

On Unix a path is a string of bytes, not of text. gitignore-sync handles paths
as text throughout, a design it took over from its JavaScript predecessor
([ADR-0011](/adr/0011-ship-one-native-rust-binary-instead-of-node-single-executables)),
and turned invalid bytes into U+FFFD on the way. That is harmless in a message.
In a path that is opened it names another file: run inside `pkg-\xFF`, `add`
rewrote the `.gitignore` of a sibling directory actually named `pkg-\u{FFFD}`
and exited 0.

## Decision

- A repository path with no exact UTF-8 spelling is refused before anything is
  read or written. The error names it with its invalid bytes escaped.
- What counts is where the path ends up: the canonical target of the
  `.gitignore` is checked, so a link with a valid name does not get around the
  rule.
- Recursive walks are the exception. They descend into such a directory by its
  raw path, so the files below it can be reported instead of silently missed.
- Inside the program, paths stay text. Conversions that only end up in a
  message may stay lossy.

## Consequences

- No command can act on a directory other than the one it was given.
- A repository in a directory with such a name cannot be managed until the
  directory is renamed.
- Every new place that turns a path from the system into text has to refuse or
  skip an invalid one. Converting it lossily brings the bug back.

## Alternatives considered

- **Carry raw paths through the whole program.** Rejected: every path helper,
  message and printed command would need a second, byte-safe form, for names
  that hardly occur in repositories.
- **Keep the lossy conversion.** Rejected: it writes to the wrong repository
  without an error.
