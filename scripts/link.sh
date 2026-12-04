#!/bin/sh
# `pnpm run link`: build this work tree and register it as the global command.
# Links ~/.local/bin/gitignore-sync (or $GITIGNORE_SYNC_INSTALL_DIR) to the
# release binary cargo built — in target/, or wherever CARGO_TARGET_DIR puts
# it — and gis to that, so `info` reports a linked dev build and
# `self-update` points at git pull instead of a release.
#
# `pnpm run unlink` (--remove) takes the links away again — only links that
# point at this work tree's build, never a real install.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd -P)
dir=${GITIGNORE_SYNC_INSTALL_DIR:-$HOME/.local/bin}

# Where cargo puts this work tree's release binary, as cargo itself says.
target_dir=$(cargo metadata --format-version 1 --no-deps --manifest-path "$root/Cargo.toml" |
  sed -n 's/.*"target_directory":"\([^"\\]*\)".*/\1/p')
if [ -z "$target_dir" ]; then
  echo "error: could not tell where cargo builds this work tree." >&2
  exit 1
fi
bin="$target_dir/release/gitignore-sync"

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

# The executable this build produced, from cargo's own report of it.
built=$(cargo build --release --locked --manifest-path "$root/Cargo.toml" \
  --message-format=json-render-diagnostics |
  sed -n 's/.*"executable":"\([^"\\]*\/gitignore-sync\)".*/\1/p' | tail -n 1)
if [ "$built" != "$bin" ] || [ ! -x "$bin" ]; then
  echo "error: cargo built ${built:-nothing} where $bin was expected. Nothing was linked." >&2
  exit 1
fi
mkdir -p "$dir"
if ! ours && { [ -e "$dir/gitignore-sync" ] || [ -L "$dir/gitignore-sync" ]; }; then
  echo "error: $dir/gitignore-sync is another install. Remove it first, or set GITIGNORE_SYNC_INSTALL_DIR." >&2
  exit 1
fi
ln -sfn "$bin" "$dir/gitignore-sync"
echo "Linked $dir/gitignore-sync -> $bin"

# The short name only where no other gis would be covered or shadowed.
if [ -L "$dir/gis" ] && [ "$(readlink "$dir/gis")" = gitignore-sync ]; then
  : # Ours from an earlier link.
elif [ -e "$dir/gis" ] || [ -L "$dir/gis" ]; then
  echo "alias skipped: $dir/gis is something else."
else
  other=""
  old_ifs=$IFS
  IFS=:
  for entry in $PATH; do
    [ -n "$entry" ] && [ "$entry" != "$dir" ] && [ -f "$entry/gis" ] && [ -x "$entry/gis" ] && other="$entry/gis" && break
  done
  IFS=$old_ifs
  if [ -n "$other" ]; then
    echo "alias skipped: 'gis' is already taken ($other)."
  else
    ln -s gitignore-sync "$dir/gis"
    echo "Linked $dir/gis -> gitignore-sync"
  fi
fi
