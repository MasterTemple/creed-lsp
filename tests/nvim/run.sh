#!/usr/bin/env bash
# Tests the plugin in headless Neovim with a debug build of creed-lsp: the features, and (if
# blink.cmp is installed; PLUGINS is the folder it's in) its completion menu, at the same time
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
PLUGINS=${PLUGINS:-$HOME/.local/share/nvim/lazy}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
cargo build -q --manifest-path "$REPO/Cargo.toml" --target-dir "$REPO/target"

run() {
  local name=$1 dir="$WORK/$1"
  mkdir -p "$dir/ws/.git"
  printf 'See 2lcf 1:1 and WLC 197.\nWLC108\n' > "$dir/ws/open.md"
  printf 'WCF 1\nLBCF 1689 1.1-3\n' > "$dir/ws/other.txt"
  if ! (cd "$dir/ws" && REPO="$REPO" PLUGINS="$PLUGINS" WORK="$dir" \
    XDG_STATE_HOME="$dir/state" XDG_DATA_HOME="$dir/data" XDG_CONFIG_HOME="$dir/config" XDG_CACHE_HOME="$dir/cache" \
    timeout 60 nvim --clean --headless -c "luafile $REPO/tests/nvim/$name.lua" > "$dir/log" 2>&1); then
    echo "FAIL ($name)"
    cat "$dir/out.txt" "$dir/log" 2>/dev/null || true
    return 1
  fi
  echo "ok ($name)"
}

run features & pids=($!)
if [[ -d "$PLUGINS/blink.cmp" ]]; then
  run blink & pids+=($!)
else
  echo "skipped (blink): not found in $PLUGINS"
fi
status=0
for pid in "${pids[@]}"; do wait "$pid" || status=1; done
exit $status
