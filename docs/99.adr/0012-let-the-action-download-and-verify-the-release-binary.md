---
title: Let the action download and verify the release binary
description: The GitHub Action stays composite but runs the signed release binary — checked against SHA256SUMS and its build provenance on every run — instead of npx.
status: accepted
date: 2026-12-04
---

# ADR-0012 — Let the action download and verify the release binary

> **Supersedes** [ADR-0008](/adr/0008-ship-the-ci-gate-as-a-composite-action)

## Context

ADR-0008 made the action a composite wrapper around `npx`, so it needed
Node and the npm registry on every run. With [ADR-0011](/adr/0011-ship-one-native-rust-binary-instead-of-node-single-executables)
the npm package became a launcher for a binary that the GitHub release
already carries, so the registry and Node would only be a detour to the same
file. A CI gate also runs with the repository's token on every pull request,
which makes the code it executes worth checking, not just fetching.

## Decision

- `action.yml` stays a composite action with the `directory` and `version`
  inputs, a `status` output and a job summary. It no longer uses Node, so
  the `node-version` input is gone; a `token` input, the workflow's own by
  default, serves the GitHub API calls that resolve, download and verify.
- It resolves the version, downloads the platform archive from the GitHub
  release and, on every run, checks the archive against the release's
  `SHA256SUMS` and its build provenance attestation: built by this
  repository's release workflow from the tagged commit. Only then does it
  unpack and run `check`.
- It caches the archive, keyed by its digest, never the unpacked binary, so
  a cache hit is verified exactly like a fresh download.
- Releases from before the first binary are refused with a pointer to the
  action tag that still runs `npx`.

## Consequences

- The gate starts without setting up Node and runs what the release
  attests, not what a registry happens to serve.
- It depends on the GitHub API and the `gh` CLI being on the runner; Windows
  runners get a clear refusal because no Windows binary exists.
- The action trusts the provenance chain of
  [ADR-0014](/adr/0014-sign-releases-and-attest-their-provenance), not the
  minisign key; a runner already has `gh` for that check.
- Pinning the `version` input keeps a new release from turning a green
  pipeline red on its own, as before.

## Alternatives considered

- **Keep `npx`.** Rejected: Node and the registry for a binary already on
  the release.
- **A Docker action.** Rejected: Linux runners only, and an image to pull on
  every job.
- **`cargo install` in the job.** Rejected: a compile on every run.
