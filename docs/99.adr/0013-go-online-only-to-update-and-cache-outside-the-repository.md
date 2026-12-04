---
title: Go online only to update, and cache outside the repository
description: The binary contacts GitHub only for self-update and a once-a-day background lookup for the update notice; templates never come from the network, and the only cache lives in the user's cache directory.
status: accepted
date: 2026-12-04
---

# ADR-0013 — Go online only to update, and cache outside the repository

## Context

gitignore-sync never touched the network: templates ship with the binary
(ADR-0005), and `check` is a CI gate that must give the same answer offline
as online. A standalone binary changes one thing — no package manager tells
its owner that it is outdated, and an outdated binary renders older template
versions into every repository it touches. Replacing itself, and telling
people when to, needs to know the latest release.

## Decision

- The binary goes online for two things only: `self-update`, which the user
  runs, and a background lookup that keeps the update notice current.
- The lookup is a detached copy of the binary, started at most once a day,
  after the command's own output. No command waits for the network, and the
  answer is shown on a later run.
- It never runs in CI, without a terminal, for machine-readable output, or
  for an install the user cannot update; an environment variable turns it
  off entirely.
- It talks to GitHub's release hosts only, over HTTPS for every hop; other
  hosts are reachable only when named explicitly as a mirror.
- What it learns lives in the user's cache directory, never in a
  repository. An ordinary command reads that cache; when a lookup is due, it
  writes only a lock it never waits for and a marker of the attempt there,
  so that one lookup starts per day, not one per run.
- Templates are never fetched.

## Consequences

- `init`, `sync` and `check` behave the same with or without a network, so
  the gate stays deterministic.
- GitHub learns that a copy of the tool runs on a machine, once a day at
  most; that is the price of the notice, and the opt-out exists for it.
- A notice may be up to a day late, and a machine that is never online never
  sees one.
- The repository is never touched by the update path, so a lookup can never
  show up as a diff.
- The detached lookup is never waited for. Under a PID 1 that reaps no
  orphans, as in some containers, it stays a zombie until the container
  ends. Its deadline bounds the network, not the file system: a cache
  directory on a hung mount can still hold a command up.

## Alternatives considered

- **No notice, only `self-update`.** Rejected: an outdated binary keeps
  writing old template versions, and nothing would ever say so.
- **Look up on every run.** Rejected: it makes every command wait on the
  network and makes CI logs depend on GitHub.
- **Fetch templates from the network.** Rejected: it would decouple the
  templates from the version that renders them, which ADR-0005 rests on.
