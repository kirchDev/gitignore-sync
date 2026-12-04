#!/bin/sh
# `pnpm run link`: build this work tree and register it as the global command.
# Links ~/.local/bin/gitignore-sync (or $GITIGNORE_SYNC_INSTALL_DIR) to
# target/release/gitignore-sync, and gis to that, so `info` reports a linked
# dev build and `self-update` points at git pull instead of a release.
#
# `pnpm run unlink` (--remove) takes the links away again — only links that point
# into this work tree, never a real install.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd -P)
dir=${GITIGNORE_SYNC_INSTALL_DIR:-$HOME/.local/bin}
bin="$root/target/release/gitignore-sync"

ours() {
  [ -L "$dir/gitignore-sync" ] && [ "$(readlink "$dir/gitignore-sync")" = "$bin" ]
}

if [ "${1:-}" = --remove ]; then
  if ! ours; then
    echo "$dir/gitignore-sync is not linked from this work tree. Nothing was removed."
    exit 0
  fi
  rm -f -- "$dir/gitignore-sync"
  if [ -L "$dir/gis" ] && [ "$(readlink "$dir/gis")" = gitignore-sync ]; then
    rm -f -- "$dir/gis"
  fi
  echo "Removed the links in $dir."
  exit 0
fi

cargo build --release --locked --manifest-path "$root/Cargo.toml"
mkdir -p "$dir"
if ! ours && { [ -e "$dir/gitignore-sync" ] || [ -L "$dir/gitignore-sync" ]; }; then
  echo "error: $dir/gitignore-sync is another install. Remove it first, or set GITIGNORE_SYNC_INSTALL_DIR." >&2
  exit 1
fi
ln -sfn "$bin" "$dir/gitignore-sync"
if [ ! -e "$dir/gis" ] && [ ! -L "$dir/gis" ]; then
  ln -s gitignore-sync "$dir/gis"
fi
echo "Linked $dir/gitignore-sync -> $bin"
