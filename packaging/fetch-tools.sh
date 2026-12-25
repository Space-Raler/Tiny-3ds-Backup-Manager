#!/usr/bin/env bash
# Puts the converter tools for one system, with their licenses, into a folder.
# Usage: fetch-tools.sh windows-x64|macos-x64|macos-arm64|linux-x64|linux-arm64 OUTDIR
set -euo pipefail
. "$(dirname "$0")/common.sh"

TARGET=$1
mkdir -p "$2"
OUT=$(cd "$2" && pwd)

ROM_CONVERTO_VERSION=v0.28.0
MAKEROM_TAG=makerom-v0.19.0
MAKEROM_COMMIT=e8f5f529c54ff9b22a2491a480ffa69206bf7b19

exe=""
[ "$TARGET" = windows-x64 ] && exe=.exe

# rom-converto (MIT) handles encrypted dumps
name="rom-converto-cli-$TARGET$exe"
download "https://github.com/DevYukine/rom-converto/releases/download/$ROM_CONVERTO_VERSION/$name" "$name"
cp "$CACHE/$name" "$OUT/rom-converto$exe"
curl -fL --retry 3 -o "$OUT/rom-converto-LICENSE" \
  "https://raw.githubusercontent.com/DevYukine/rom-converto/$ROM_CONVERTO_VERSION/LICENSE"

# makerom (MIT) is the fallback for decrypted files
case "$TARGET" in
  windows-x64) makerom=win_x86_64 ;;
  macos-x64) makerom=macos_x86_64 ;;
  macos-arm64) makerom=macos_arm64 ;;
  linux-*) makerom="" ;; # built from source, to match the system libraries
  *) echo "Unknown system: $TARGET" >&2; exit 1 ;;
esac
if [ -z "$makerom" ]; then
  CTR="$ROOT/target/project_ctr-$MAKEROM_COMMIT"
  if [ ! -d "$CTR/.git" ]; then
    git init -q "$CTR"
    git -C "$CTR" remote add origin https://github.com/3DSGuy/Project_CTR.git
  fi
  git -C "$CTR" fetch -q --depth 1 origin "$MAKEROM_COMMIT"
  git -C "$CTR" checkout -q "$MAKEROM_COMMIT"
  make -C "$CTR/makerom" deps
  make -C "$CTR/makerom"
  cp "$CTR/makerom/bin/makerom" "$OUT/makerom"
else
  name="$MAKEROM_TAG-$makerom.zip"
  download "https://github.com/3DSGuy/Project_CTR/releases/download/$MAKEROM_TAG/$name" "$name"
  if command -v unzip >/dev/null; then unzip -o -q "$CACHE/$name" -d "$OUT"; else "${SYSTEMROOT:?}/System32/tar.exe" -xf "$CACHE/$name" -C "$OUT"; fi
fi
curl -fL --retry 3 -o "$OUT/makerom-LICENSE" \
  "https://raw.githubusercontent.com/3DSGuy/Project_CTR/$MAKEROM_COMMIT/makerom/LICENSE"

chmod 755 "$OUT/rom-converto$exe" "$OUT/makerom$exe"
