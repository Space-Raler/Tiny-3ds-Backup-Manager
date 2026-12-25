#!/bin/sh
# Builds Tiny3DSBackupManager and packs it into a .deb in ./dist
set -eu
cd "$(dirname "$0")"

cargo build --release
BIN=target/release/Tiny3DSBackupManager
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
ARCH=$(dpkg --print-architecture)

# makerom (3DSGuy/Project_CTR, MIT) is built from source and shipped in the package
MAKEROM_COMMIT=e8f5f529c54ff9b22a2491a480ffa69206bf7b19 # makerom-v0.19.0
CTR="target/project_ctr-$MAKEROM_COMMIT"
if [ ! -d "$CTR/.git" ]; then
  git init -q "$CTR"
  git -C "$CTR" remote add origin https://github.com/3DSGuy/Project_CTR.git
fi
git -C "$CTR" fetch -q --depth 1 origin "$MAKEROM_COMMIT"
git -C "$CTR" checkout -q "$MAKEROM_COMMIT"
make -C "$CTR/makerom" deps
make -C "$CTR/makerom"

# save3ds_fuse (wwylele/save3ds) is used by custom-install, built without FUSE
SAVE3DS_COMMIT=4627a45ab239780951bed2331933facfdf7d5392
SAVE3DS="$PWD/target/save3ds"
# --cap-lints hides warnings from upstream code
RUSTFLAGS="--cap-lints=allow" cargo install --locked --git https://github.com/wwylele/save3ds --rev "$SAVE3DS_COMMIT" \
  --no-default-features --root "$SAVE3DS" save3ds_fuse

PKG=$(mktemp -d)
trap 'rm -rf "$PKG"' EXIT
chmod 755 "$PKG"
install -Dm755 "$BIN" "$PKG/usr/bin/tiny3dsbackupmanager"
install -Dm644 crates/gui/assets/icon-256x256.png \
  "$PKG/usr/share/icons/hicolor/256x256/apps/tiny3dsbackupmanager.png"
install -Dm644 COPYING "$PKG/usr/share/doc/tiny3dsbackupmanager/copyright"

install -Dm755 "$CTR/makerom/bin/makerom" "$PKG/usr/lib/tiny3dsbackupmanager/makerom"
install -Dm644 "$CTR/makerom/LICENSE" "$PKG/usr/share/doc/tiny3dsbackupmanager/makerom-LICENSE"

install -Dm755 "$SAVE3DS/bin/save3ds_fuse" "$PKG/usr/lib/tiny3dsbackupmanager/save3ds_fuse"

mkdir -p "$PKG/usr/share/applications" "$PKG/DEBIAN"
cat > "$PKG/usr/share/applications/tiny3dsbackupmanager.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Tiny3DSBackupManager
Comment=3DS backup and homebrew manager
Exec=tiny3dsbackupmanager
Icon=tiny3dsbackupmanager
Terminal=false
Categories=Game;Utility;
StartupWMClass=tiny3dsbackupmanager
DESKTOP

# work out which system libraries the program links to
mkdir "$PKG/debian"
touch "$PKG/debian/control"
DEPS=$( (cd "$PKG" && dpkg-shlibdeps -O usr/bin/tiny3dsbackupmanager usr/lib/tiny3dsbackupmanager/makerom 2>/dev/null) | sed -n 's/^shlibs:Depends=//p') || DEPS=""
rm -rf "$PKG/debian"

cat > "$PKG/DEBIAN/control" <<CONTROL
Package: tiny3dsbackupmanager
Version: $VERSION
Architecture: $ARCH
Maintainer: space-raler <space-raler@users.noreply.github.com>
Depends: ${DEPS:-libc6}, python3, python3-venv
Recommends: libvulkan1, libxkbcommon0, libwayland-client0
Section: games
Priority: optional
Homepage: https://github.com/space-raler
Description: 3DS backup and homebrew manager
 Based on code by Manuel Quarneti, modified by space-raler. GPL-3.0-only.
CONTROL

mkdir -p dist
OUT="dist/tiny3dsbackupmanager_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$PKG" "$OUT"
echo "Done: $OUT"
