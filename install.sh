#!/bin/sh
# Install gitignore-sync from a GitHub release.
#
#   curl -fsSL https://github.com/kirchDev/gitignore-sync/releases/latest/download/install.sh | sh
#   curl -fsSL …/install.sh | sh -s -- --dir /opt/bin --version 0.7.0 --no-alias
#
# Every download is checked twice before anything is installed: its SHA-256
# against the release's SHA256SUMS (a broken or truncated download), and its
# signature against the release key below (a release whose archive and
# SHA256SUMS were swapped together). minisign checks the signature; without
# it, `gh attestation verify` checks the build provenance instead. With
# neither, the script stops: a checksum from the same place as the archive
# proves nothing about who built it. `--skip-signature` overrides that, and
# says so.
#
# Never runs sudo. A directory you cannot write to is reported with the
# command to run yourself.

set -eu

REPO="kirchDev/gitignore-sync"
BIN="gitignore-sync"
ALIAS="gis"

# The release key. Also in minisign.pub, Cargo.toml and the binary;
# tests/signing.rs fails when they differ.
PUBKEY="RWPLACEHOLDER_REPLACE_WITH_THE_RELEASE_MINISIGN_PUBLIC_KEY"

dir="${GITIGNORE_SYNC_INSTALL_DIR:-${HOME}/.local/bin}"
version="${GITIGNORE_SYNC_VERSION:-latest}"
alias_wanted=1
skip_signature=0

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
  --skip-signature   install without a signature check when neither minisign nor gh is available
  -h, --help         show this help
EOF
}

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

version="${version#v}"
case "$PUBKEY" in
*PLACEHOLDER*) die "this install.sh carries no release key yet. Download a release's own install.sh." ;;
esac

# --- platform -----------------------------------------------------------------

os="$(uname -s)"
arch="$(uname -m)"
case "$os" in
Linux) os_part="unknown-linux-musl" ;;
Darwin) os_part="apple-darwin" ;;
*) die "no ${BIN} binary for ${os}. Use 'cargo install ${BIN}' or 'npm install -g @kirchdev/${BIN}'." ;;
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

if [ -n "${GITIGNORE_SYNC_RELEASE_URL:-}" ]; then
  base="${GITIGNORE_SYNC_RELEASE_URL%/}"
elif [ "$version" = "latest" ]; then
  base="https://github.com/${REPO}/releases/latest/download"
else
  base="https://github.com/${REPO}/releases/download/v${version}"
fi

# --- tools --------------------------------------------------------------------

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

# --- download and verify --------------------------------------------------------

tmp="$(mktemp -d 2>/dev/null || mktemp -d -t gitignore-sync)"
trap 'rm -rf "$tmp"' EXIT INT TERM

say "download  ${archive}"
fetch "${base}/${archive}" "${tmp}/${archive}" || die "could not download ${base}/${archive}"
fetch "${base}/SHA256SUMS" "${tmp}/SHA256SUMS" || die "could not download ${base}/SHA256SUMS"

expected="$(awk -v f="$archive" '$2 == f || $2 == "*" f { print $1 }' "${tmp}/SHA256SUMS")"
[ -n "$expected" ] || die "SHA256SUMS lists no ${archive}."
actual="$(sha256 "${tmp}/${archive}")"
[ "$expected" = "$actual" ] || die "SHA-256 mismatch for ${archive}. Nothing was installed."

if command -v minisign >/dev/null 2>&1; then
  fetch "${base}/${archive}.sig" "${tmp}/${archive}.sig" || die "could not download ${archive}.sig"
  minisign -Vq -P "$PUBKEY" -m "${tmp}/${archive}" -x "${tmp}/${archive}.sig" ||
    die "${archive} is not signed by the ${BIN} release key. Nothing was installed. Please report it: https://github.com/${REPO}/security"
  say "verify    sha256 ok, signature ok (minisign)"
elif command -v gh >/dev/null 2>&1 && gh attestation verify "${tmp}/${archive}" --repo "$REPO" >/dev/null 2>&1; then
  say "verify    sha256 ok, provenance ok (gh attestation)"
elif [ "$skip_signature" = 1 ]; then
  warn "no signature check: minisign is missing and gh could not verify the attestation. Only the SHA-256 was checked."
  say "verify    sha256 ok, signature NOT checked (--skip-signature)"
else
  die "cannot check the signature: install minisign (brew install minisign, apt install minisign) or log in to gh (gh auth login), then run this again. --skip-signature installs with the SHA-256 check only."
fi

tar -xzf "${tmp}/${archive}" -C "$tmp" "$BIN" || die "could not unpack ${archive}"
chmod 755 "${tmp}/${BIN}"

# --- install --------------------------------------------------------------------

if ! mkdir -p "$dir" 2>/dev/null || [ ! -w "$dir" ]; then
  die "${dir} is not writable for you, and this script never runs sudo. Run it yourself:
  curl -fsSL https://github.com/${REPO}/releases/latest/download/install.sh | sudo sh -s -- --dir ${dir}"
fi

# Copy beside the target, then rename: the swap is atomic, so a running
# gitignore-sync and a symlink pointing at this path never see half a file.
staged="${dir}/.${BIN}.$$"
cp "${tmp}/${BIN}" "$staged"
chmod 755 "$staged"
mv -f "$staged" "${dir}/${BIN}"
say "install   ${dir}/${BIN}"

if [ "$alias_wanted" = 1 ]; then
  existing="$(command -v "$ALIAS" 2>/dev/null || true)"
  if [ -L "${dir}/${ALIAS}" ] && [ "$(readlink "${dir}/${ALIAS}")" = "$BIN" ]; then
    : # Ours from an earlier install; it already points at the new binary.
  elif [ -z "$existing" ] && [ ! -e "${dir}/${ALIAS}" ]; then
    ln -s "$BIN" "${dir}/${ALIAS}"
    say "alias     ${dir}/${ALIAS} -> ${BIN}"
  else
    say "alias     skipped: '${ALIAS}' is already taken (${existing:-${dir}/${ALIAS}})"
  fi
fi

case ":${PATH}:" in
*":${dir}:"*) ;;
*) warn "${dir} is not on your PATH. Add it, e.g.: export PATH=\"${dir}:\$PATH\"" ;;
esac

installed="$("${dir}/${BIN}" --version 2>/dev/null)" || die "${dir}/${BIN} does not run on this machine."
say "installed ${BIN} ${installed}"
