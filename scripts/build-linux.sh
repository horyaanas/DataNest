#!/usr/bin/env bash
# Build/test the headless Rust workspace and the frontend on Linux.
# For environments where node_modules cannot use symlinks (some Android/FUSE
# setups), set DATANEST_UI_WORKDIR to a writable internal directory and this
# script mirrors ui/ there, builds, and copies dist/ back.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [ -n "${DATANEST_UI_WORKDIR:-}" ]; then
  WORK="$DATANEST_UI_WORKDIR"
  mkdir -p "$WORK"
  rsync -a --delete --exclude node_modules --exclude dist "$ROOT/ui/" "$WORK/"
  if [ ! -d "$WORK/node_modules" ]; then
    (cd "$WORK" && npm install --no-bin-links --no-audit --no-fund)
    chmod +x "$WORK"/node_modules/@esbuild/*/bin/esbuild 2>/dev/null || true
  fi
  (cd "$WORK" && node node_modules/typescript/bin/tsc --noEmit && node node_modules/vite/bin/vite.js build)
  rm -rf "$ROOT/ui/dist"
  cp -r "$WORK/dist" "$ROOT/ui/dist"
else
  (cd "$ROOT/ui" && [ -d node_modules ] || npm install && npm run build)
fi

cargo test --workspace
echo "Frontend dist: $ROOT/ui/dist"
