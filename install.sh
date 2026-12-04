#!/bin/sh
# Install gitignore-sync from a GitHub release.
#
# Take this script from a release tag in the repository, not from a release
# page, whose files anyone with release rights can swap. Download it whole
# before it runs, so a cut-off transfer runs nothing:
#
#   curl -fsSLO https://raw.githubusercontent.com/kirchDev/gitignore-sync/vX.Y.Z/install.sh && sh install.sh
#   sh install.sh --dir /opt/bin --version 0.7.0 --no-alias
#
# Or check it before it runs. The release key is printed in the README:
#
#   cd "$(mktemp -d)"
#   curl -fsSLO https://github.com/kirchDev/gitignore-sync/releases/download/vX.Y.Z/install.sh
#   curl -fsSLO https://github.com/kirchDev/gitignore-sync/releases/download/vX.Y.Z/install.sh.sig
#   minisign -V -P <release key> -m install.sh -x install.sh.sig | grep -Fq 'tag=vX.Y.Z file=install.sh ' && sh install.sh
#
# Before anything is installed, the archive's SHA-256 must match SHA256SUMS,
# and its signature must verify against the release key below. That
# signature's trusted comment must name the release tag, this platform's
# archive and that SHA-256, so an older release's archive cannot pass for a
# newer one. minisign checks the signature. Without minisign, `gh
# attestation verify` checks that the release workflow built the archive
# from the tagged commit. A failed check stops the install, whichever tool
# ran it. With neither tool, the script stops too, unless --skip-signature
# says to go on with the SHA-256 only.
#
# Never runs sudo. If the directory is not writable for you, the script
# names one you own.
#
# Everything runs from `main` on the last line, so a download cut off midway
# runs nothing.

set -eu

REPO="kirchDev/gitignore-sync"
BIN="gitignore-sync"
ALIAS="gis"
WORKFLOW="${REPO}/.github/workflows/release-please.yml"

# The release key. Also in minisign.pub, Cargo.toml and the binary;
# tests/signing.rs fails when they differ.
PUBKEY="RWPLACEHOLDER_REPLACE_WITH_THE_RELEASE_MINISIGN_PUBLIC_KEY"

say() { printf '%s\n' "$*"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

usage() {
  cat <<EOF
Install ${BIN} from ${REPO}'s GitHub releases.

Options:
  --dir DIR          install into DIR (default: ~/.local/bin, or \$GITIGNORE_SYNC_INSTALL_DIR)
  --version X.Y.Z    install this version (default: latest, or \$GITIGNORE_SYNC_VERSION)
  --no-alias         do not create the '${ALIAS}' short name
  --skip-signature   install with the SHA-256 check only, when neither minisign nor gh is installed
  -h, --help         show this help
EOF
}

# X.Y.Z or X.Y.Z-pre, one line, nothing else: the version ends up in URLs,
# paths and the signed comment.
valid_version() {
  printf '%s\n' "$1" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$' &&
    [ "$(printf '%s\n' "$1" | wc -l)" -eq 1 ]
}

# A name is free only if nothing is there, not even a dangling link.
free() { [ ! -e "$1" ] && [ ! -L "$1" ]; }

# $1 as one shell word, for a command the user copies.
quote() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }

# Whether group $1 is shown to hold no one but this user: it exists, lists
# no other member, and is no other account's primary group. Without getent
# that cannot be shown, and the group counts as shared.
group_private() {
  command -v getent >/dev/null 2>&1 || return 1
  entry="$(getent group "$1")" || return 1
  name="$(id -un)"
  for member in $(printf '%s\n' "$entry" | cut -d: -f4 | tr ',' ' '); do
    [ "$member" = "$name" ] || return 1
  done
  others="$(getent passwd | awk -F: -v g="$1" -v me="$(id -u)" '$4 == g && $3 != me { print; exit }')"
  [ -z "$others" ]
}

# Prints the directory, $1 itself (as `pwd -P` resolves it) or an ancestor,
# through which someone other than this user could swap what $1 holds, and
# succeeds; fails when there is none. Exposed: owned by another user than
# you or root, writable by everyone, or writable by a group not shown to be
# yours alone (group_private). An ancestor with the sticky bit is fine:
# others cannot rename what is not theirs. A directory it cannot look at is
# printed too.
exposed() {
  me="$(id -u)"
  if ! path="$(cd "$1" 2>/dev/null && pwd -P)"; then
    printf '%s\n' "$1"
    return 0
  fi
  depth=0
  while :; do
    if ! line="$(ls -ldn "$path" 2>/dev/null)"; then
      printf '%s\n' "$path"
      return 0
    fi
    perms="$(printf '%s\n' "$line" | awk '{ print $1 }')"
    uid="$(printf '%s\n' "$line" | awk '{ print $3 }')"
    gid="$(printf '%s\n' "$line" | awk '{ print $4 }')"
    open=0
    [ "$(printf '%s' "$perms" | cut -c9)" = w ] && open=1
    if [ "$(printf '%s' "$perms" | cut -c6)" = w ] && ! group_private "$gid"; then
      open=1
    fi
    case "$(printf '%s' "$perms" | cut -c10)" in
    t | T) [ "$depth" -gt 0 ] && open=0 ;;
    esac
    if { [ "$uid" != "$me" ] && [ "$uid" != 0 ]; } || [ "$open" = 1 ]; then
      printf '%s\n' "$path"
      return 0
    fi
    [ "$path" = / ] && return 1
    path="$(dirname "$path")"
    depth=$((depth + 1))
  done
}

main() {
  dir="${GITIGNORE_SYNC_INSTALL_DIR:-${HOME}/.local/bin}"
  version="${GITIGNORE_SYNC_VERSION:-latest}"
  alias_wanted=1
  skip_signature=0

  while [ $# -gt 0 ]; do
    case "$1" in
    --dir)
      [ $# -ge 2 ] || die "--dir needs a directory"
      dir="$2"
      shift 2
      ;;
    --dir=*)
      dir="${1#--dir=}"
      shift
      ;;
    --version)
      [ $# -ge 2 ] || die "--version needs a version"
      version="$2"
      shift 2
      ;;
    --version=*)
      version="${1#--version=}"
      shift
      ;;
    --no-alias)
      alias_wanted=0
      shift
      ;;
    --skip-signature)
      skip_signature=1
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *) die "unknown option: $1 (see --help)" ;;
    esac
  done

  case "$PUBKEY" in
  *PLACEHOLDER*) die "this install.sh carries no release key yet. Take it from a release tag." ;;
  esac

  # --- platform ---------------------------------------------------------------

  os="$(uname -s)"
  arch="$(uname -m)"
  case "$os" in
  Linux) os_part="unknown-linux-musl" ;;
  Darwin) os_part="apple-darwin" ;;
  *) die "no ${BIN} binary for ${os}. Use 'cargo install ${BIN}' instead." ;;
  esac
  case "$arch" in
  x86_64 | amd64) arch_part="x86_64" ;;
  aarch64 | arm64) arch_part="aarch64" ;;
  *) die "no ${BIN} binary for ${arch}." ;;
  esac
  # A shell running under Rosetta reports x86_64 on an Apple silicon Mac.
  if [ "$os" = "Darwin" ] && [ "$arch_part" = "x86_64" ] &&
    [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = "1" ]; then
    arch_part="aarch64"
  fi
  target="${arch_part}-${os_part}"
  archive="${BIN}-${target}.tar.gz"

  # --- tools ------------------------------------------------------------------

  if command -v curl >/dev/null 2>&1; then
    fetch() { curl --proto '=https,http' --tlsv1.2 -fsSL -o "$2" "$1"; }
  elif command -v wget >/dev/null 2>&1; then
    fetch() { wget -q -O "$2" "$1"; }
  else
    die "neither curl nor wget is installed."
  fi

  if command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$1" | cut -d ' ' -f 1; }
  elif command -v shasum >/dev/null 2>&1; then
    sha256() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
  else
    die "neither sha256sum nor shasum is installed."
  fi

  # Which check will run, decided before anything is downloaded.
  if command -v minisign >/dev/null 2>&1; then
    checker=minisign
  elif command -v gh >/dev/null 2>&1; then
    checker=gh
  elif [ "$skip_signature" = 1 ]; then
    checker=none
  else
    die "cannot check the signature: install minisign (brew install minisign, apt install minisign) or gh, then run this again. --skip-signature installs with the SHA-256 check only."
  fi

  tmp="$(mktemp -d 2>/dev/null || mktemp -d -t gitignore-sync)"
  trap 'rm -rf "$tmp"' EXIT INT TERM

  # --- version ----------------------------------------------------------------

  # `latest` is resolved once, to the tag every later step names.
  version="${version#v}"
  if [ "$version" = "latest" ]; then
    api="${GITIGNORE_SYNC_API_URL:-https://api.github.com/repos/${REPO}}"
    fetch "${api%/}/releases/latest" "${tmp}/latest.json" ||
      die "could not ask ${api%/}/releases/latest for the latest release."
    version="$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"v\{0,1\}\([^"]*\)".*/\1/p' "${tmp}/latest.json" | head -n 1)"
  fi
  valid_version "$version" || die "not a release version: '${version}'. Use X.Y.Z."
  tag="v${version}"
  say "release   ${tag}"

  base="${GITIGNORE_SYNC_RELEASE_URL:-https://github.com/${REPO}/releases/download}"
  base="${base%/}/${tag}"

  # --- download and verify ----------------------------------------------------

  say "download  ${archive}"
  fetch "${base}/${archive}" "${tmp}/${archive}" || die "could not download ${base}/${archive}"
  fetch "${base}/SHA256SUMS" "${tmp}/SHA256SUMS" || die "could not download ${base}/SHA256SUMS"

  expected="$(awk -v f="$archive" '$2 == f || $2 == "*" f { print $1 }' "${tmp}/SHA256SUMS")"
  [ -n "$expected" ] || die "SHA256SUMS lists no ${archive}."
  [ "$(printf '%s\n' "$expected" | wc -l)" -eq 1 ] || die "SHA256SUMS lists ${archive} more than once."
  actual="$(sha256 "${tmp}/${archive}")"
  [ "$expected" = "$actual" ] || die "SHA-256 mismatch for ${archive}. Nothing was installed."

  case "$checker" in
  minisign)
    fetch "${base}/${archive}.sig" "${tmp}/${archive}.sig" || die "could not download ${archive}.sig"
    minisign -Vq -P "$PUBKEY" -m "${tmp}/${archive}" -x "${tmp}/${archive}.sig" ||
      die "${archive} is not signed by the ${BIN} release key. Nothing was installed. Please report it: https://github.com/${REPO}/security"
    # minisign has just verified the trusted comment with the file.
    signed="$(sed -n 's/^trusted comment: //p' "${tmp}/${archive}.sig")"
    [ "$signed" = "gitignore-sync tag=${tag} file=${archive} sha256=${actual}" ] ||
      die "${archive} is signed for another release ('${signed}'), not ${tag}. Nothing was installed. Please report it: https://github.com/${REPO}/security"
    say "verify    sha256 ok, signature ok (minisign, ${tag})"
    ;;
  gh)
    commit="$(gh api "repos/${REPO}/commits/${tag}" --jq .sha 2>/dev/null)" ||
      die "gh could not look up ${tag}. Log in with 'gh auth login', or install minisign."
    gh attestation verify "${tmp}/${archive}" --repo "$REPO" \
      --signer-workflow "$WORKFLOW" --source-digest "$commit" \
      --deny-self-hosted-runners --format json \
      --jq "[.[].verificationResult.statement.subject[] | select(.name == \"${archive}\" and .digest.sha256 == \"${actual}\")] | length" \
      >"${tmp}/attested" 2>/dev/null ||
      die "gh could not confirm that ${REPO}'s release workflow built ${archive} from ${tag}. Nothing was installed. If you are not logged in, run 'gh auth login', or install minisign."
    # The attestation covers all four archives of the release: it must name
    # this one, so another platform's archive cannot pass for it.
    [ "$(cat "${tmp}/attested")" -ge 1 ] 2>/dev/null ||
      die "the attestation does not name ${archive} with this SHA-256. Nothing was installed. Please report it: https://github.com/${REPO}/security"
    say "verify    sha256 ok, provenance ok (gh attestation, ${tag})"
    ;;
  none)
    warn "no signature check: neither minisign nor gh is installed. Only the SHA-256 was checked."
    say "verify    sha256 ok, signature NOT checked (--skip-signature)"
    ;;
  esac

  mkdir "${tmp}/unpacked"
  tar -xzf "${tmp}/${archive}" -C "${tmp}/unpacked" "$BIN" || die "could not unpack ${archive}"

  # --- install ----------------------------------------------------------------

  if ! (umask 022 && mkdir -p "$dir") 2>/dev/null || [ ! -w "$dir" ]; then
    die "${dir} is not writable for you, and this script never runs sudo. Install into a directory you own instead:
  sh install.sh --dir \"\$HOME/.local/bin\""
  fi
  # Anyone who may write the directory, or rename it, could swap the binary.
  if open="$(exposed "$dir")"; then
    die "${open} can be written by other users. Install into a directory only you can write to."
  fi
  # From here on the path that was checked, never links in the one given.
  given="$dir"
  dir="$(cd "$dir" && pwd -P)" || die "could not resolve ${dir}"
  # mv would move the binary into a directory of that name instead.
  if [ -d "${dir}/${BIN}" ]; then
    die "${dir}/${BIN} is a directory. Nothing was installed."
  fi

  # Prepared in a private directory beside the target, run once, then renamed
  # over it: the swap is atomic, and nothing another user placed at a
  # predictable name is ever written through.
  stage="$(mktemp -d "${dir}/.${BIN}.XXXXXX")"
  trap 'rm -rf "$tmp" "$stage"' EXIT INT TERM
  cp "${tmp}/unpacked/${BIN}" "${stage}/${BIN}"
  chmod 755 "${stage}/${BIN}"
  ran="$("${stage}/${BIN}" --version 2>/dev/null)" || die "${archive} does not run on this machine. Nothing was installed."
  [ "$ran" = "$version" ] || die "${archive} reports version ${ran}, not ${version}. Nothing was installed."
  [ -d "${dir}/${BIN}" ] && die "${dir}/${BIN} is a directory. Nothing was installed."
  mv -f "${stage}/${BIN}" "${dir}/${BIN}"
  # What runs under the name is what was checked, or the install failed.
  if [ ! -f "${dir}/${BIN}" ] || [ "$("${dir}/${BIN}" --version 2>/dev/null)" != "$version" ]; then
    die "${dir}/${BIN} does not run as ${BIN} ${version} after the install."
  fi
  say "install   ${dir}/${BIN}"

  if [ "$alias_wanted" = 1 ]; then
    existing="$(command -v "$ALIAS" 2>/dev/null || true)"
    if [ -L "${dir}/${ALIAS}" ] && [ "$(readlink "${dir}/${ALIAS}")" = "$BIN" ]; then
      : # Ours from an earlier install; it already points at the new binary.
    elif [ -z "$existing" ] && free "${dir}/${ALIAS}"; then
      ln -s "$BIN" "${dir}/${ALIAS}"
      say "alias     ${dir}/${ALIAS} -> ${BIN}"
    else
      say "alias     skipped: '${ALIAS}' is already taken (${existing:-${dir}/${ALIAS}})"
    fi
  fi

  case ":${PATH}:" in
  *":${dir}:"* | *":${given}:"*) ;;
  *) warn "${given} is not on your PATH. Add it, e.g.: export PATH=$(quote "$given"):\"\$PATH\"" ;;
  esac

  say "installed ${BIN} ${version}"
}

main "$@"
