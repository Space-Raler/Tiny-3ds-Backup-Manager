#!/usr/bin/env bash
# Builds the portable .exe into ./dist. Run in Git Bash on Windows.
set -euo pipefail
. "$(dirname "$0")/common.sh"
cd "$ROOT"

mkdir -p target/packaging
WORK=$(mktemp -d "$ROOT/target/packaging/windows.XXXXXX")
bash packaging/fetch-tools.sh windows-x64 "$WORK/tools"
cp COPYING "$WORK/tools/COPYING"

# the tools go inside the .exe, and the C runtime too, so nothing needs installing
TINY3DS_EMBED_TOOLS="target/packaging/$(basename "$WORK")/tools" \
  RUSTFLAGS="-C target-feature=+crt-static" \
  cargo build --release --locked

mkdir -p dist
# "portable" in the name keeps the settings in a folder next to the program
cp target/release/Tiny3DSBackupManager.exe \
  "dist/Tiny3DSBackupManager-$VERSION-windows-x64-portable.exe"
