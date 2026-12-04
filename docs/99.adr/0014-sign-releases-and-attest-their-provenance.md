---
title: Sign releases and attest their provenance
description: Every release archive is signed with the project's minisign key, the signature binds product, tag, file and digest, and the builds carry GitHub provenance attestations; nothing installs or replaces a binary before one of these verifies.
status: accepted
date: 2026-12-04
---

# ADR-0014 — Sign releases and attest their provenance

## Context

Every install path now downloads and runs a binary: the install script,
`self-update` replacing a binary in place, `cargo binstall`, the npm
platform packages and the CI action. A checksum published next to an archive
proves only that the two were uploaded together; anyone who can change a
release can change both. A signature that verifies for one file could also
be replayed against another, or an older release served under a newer tag.

## Decision

- The project holds one minisign key pair. The public key is committed and
  compiled into the binary; the install script, the binstall metadata and the
  README carry the same key, and a test keeps them equal. The secret key
  lives only in the secret store and is read only by the release job's
  signing step.
- Every archive and the `SHA256SUMS` file are signed. The signature's
  trusted comment binds the product, the tag, the file name and the SHA-256,
  and a verifier refuses a valid signature whose comment names anything
  else.
- The release workflow additionally attests the build provenance of each
  archive with GitHub's attestations, which the action of
  [ADR-0012](/adr/0012-let-the-action-download-and-verify-the-release-binary)
  verifies.
- A release stays a draft until its signed archives are attached; only then
  is it published, and only from verified archives are the npm packages
  built. While the signing key is missing, the release job fails instead of
  publishing anything unsigned.
- Nothing writes, replaces or runs a downloaded binary before its signature
  verifies. The one deliberate exception is `install.sh --skip-signature`,
  for a machine with neither `minisign` nor `gh`: it installs on the SHA-256
  alone and says so on every run.

## Consequences

- A compromised release page alone cannot make anyone install a foreign
  binary; that also needs the secret key.
- Losing the secret key means no further verifiable release; rotating it
  needs one release signed with the old key that carries the new one.
- Two mechanisms coexist: minisign for clients without `gh`, attestations
  for CI, where `gh` is already present.
- Setting up the key and its secret is a manual step before the first
  release.

## Alternatives considered

- **Checksums only.** Rejected: they detect corruption, not substitution.
- **GPG.** Rejected: a keyring and a heavy verifier for what one small
  public key does.
- **Attestations only.** Rejected: verifying them needs `gh`, an account
  and the network, which an install script and an offline self-update do not
  have.
