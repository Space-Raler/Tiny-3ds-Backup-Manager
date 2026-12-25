#!/usr/bin/env bash
# Builds the Linux packages into ./dist
# Usage: linux.sh [deb] [rpm] [tar] [appimage]   (default: all four)
set -euo pipefail
. "$(dirname "$0")/common.sh"
cd "$ROOT"

FORMATS=${*:-deb rpm tar appimage}
case "$(uname -m)" in
  x86_64) ARCH=x86_64 DEB_ARCH=amd64 TOOLS=linux-x64 ;;
  aarch64) ARCH=aarch64 DEB_ARCH=arm64 TOOLS=linux-arm64 ;;
  *) echo "Unsupported processor: $(uname -m)" >&2; exit 1 ;;
esac

cargo build --release --locked
BIN=target/release/Tiny3DSBackupManager

# a fresh folder under target/, removed by the next build
mkdir -p target/packaging
WORK=$(mktemp -d "$ROOT/target/packaging/linux.XXXXXX")
chmod 755 "$WORK"
bash packaging/fetch-tools.sh "$TOOLS" "$WORK/tools"

# save3ds_fuse is used by custom-install, built without FUSE
SAVE3DS_COMMIT=4627a45ab239780951bed2331933facfdf7d5392
RUSTFLAGS="--cap-lints=allow" cargo install --locked --git https://github.com/wwylele/save3ds \
  --rev "$SAVE3DS_COMMIT" --no-default-features --root "$ROOT/target/save3ds" save3ds_fuse

# one tree that every format is made from
TREE="$WORK/tree"
LIB="$TREE/usr/lib/tiny3dsbackupmanager"
DOC="$TREE/usr/share/doc/tiny3dsbackupmanager"
install -Dm755 "$BIN" "$TREE/usr/bin/tiny3dsbackupmanager"
install -Dm755 "$WORK/tools/rom-converto" "$LIB/rom-converto"
install -Dm755 "$WORK/tools/makerom" "$LIB/makerom"
install -Dm755 target/save3ds/bin/save3ds_fuse "$LIB/save3ds_fuse"
install -Dm644 COPYING "$DOC/copyright"
install -Dm644 "$WORK/tools/rom-converto-LICENSE" "$DOC/rom-converto-LICENSE"
install -Dm644 "$WORK/tools/makerom-LICENSE" "$DOC/makerom-LICENSE"
install -Dm644 crates/gui/assets/icon-256x256.png \
  "$TREE/usr/share/icons/hicolor/256x256/apps/tiny3dsbackupmanager.png"
mkdir -p "$TREE/usr/share/applications"
cat > "$TREE/usr/share/applications/tiny3dsbackupmanager.desktop" <<DESKTOP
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

mkdir -p dist
NAME=Tiny3DSBackupManager-$VERSION-linux-$ARCH

build_deb() {
  local pkg="$WORK/deb"
  cp -a "$TREE" "$pkg"
  mkdir -p "$pkg/DEBIAN" "$pkg/debian"
  touch "$pkg/debian/control"
  # the system libraries the programs link to
  local deps
  deps=$( (cd "$pkg" && dpkg-shlibdeps -O usr/bin/tiny3dsbackupmanager \
    usr/lib/tiny3dsbackupmanager/* 2>/dev/null) | sed -n 's/^shlibs:Depends=//p') || deps=""
  mv "$pkg/debian" "$WORK/debian-scratch"
  cat > "$pkg/DEBIAN/control" <<CONTROL
Package: tiny3dsbackupmanager
Version: $VERSION
Architecture: $DEB_ARCH
Maintainer: space-raler <space-raler@users.noreply.github.com>
Depends: ${deps:-libc6}, python3, python3-venv
Recommends: libvulkan1, libxkbcommon0, libwayland-client0
Section: games
Priority: optional
Homepage: https://github.com/space-raler
Description: 3DS backup and homebrew manager
 Based on code by Manuel Quarneti, modified by space-raler. GPL-3.0-only.
CONTROL
  dpkg-deb --root-owner-group --build "$pkg" "dist/tiny3dsbackupmanager_${VERSION}_${DEB_ARCH}.deb"
}

build_rpm() {
  cat > "$WORK/package.spec" <<SPEC
Name: tiny3dsbackupmanager
Version: $VERSION
Release: 1
Summary: 3DS backup and homebrew manager
License: GPL-3.0-only AND MIT
URL: https://github.com/space-raler
Requires: python3

%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

%description
Based on code by Manuel Quarneti, modified by space-raler.

%install
cp -a "$TREE/." %{buildroot}/

%files
/usr/bin/tiny3dsbackupmanager
/usr/lib/tiny3dsbackupmanager
/usr/share/doc/tiny3dsbackupmanager
/usr/share/applications/tiny3dsbackupmanager.desktop
/usr/share/icons/hicolor/256x256/apps/tiny3dsbackupmanager.png
SPEC
  rpmbuild -bb --define "_topdir $WORK/rpm" "$WORK/package.spec"
  cp "$WORK"/rpm/RPMS/*/*.rpm "dist/$NAME.rpm"
}

# unpack anywhere and run bin/tiny3dsbackupmanager (Arch, Gentoo and the rest)
build_tar() {
  cp -a "$TREE/usr" "$WORK/$NAME"
  tar -C "$WORK" -czf "dist/$NAME.tar.gz" "$NAME"
}

build_appimage() {
  local tool="appimagetool-$ARCH.AppImage" dir="$WORK/AppDir"
  download "https://github.com/AppImage/appimagetool/releases/download/1.9.1/$tool" "$tool"
  chmod 755 "$CACHE/$tool"
  cp -a "$TREE" "$dir"
  ln -s usr/bin/tiny3dsbackupmanager "$dir/AppRun"
  cp "$dir/usr/share/applications/tiny3dsbackupmanager.desktop" "$dir/"
  cp "$dir/usr/share/icons/hicolor/256x256/apps/tiny3dsbackupmanager.png" "$dir/"
  # --appimage-extract-and-run: build machines often have no FUSE
  ARCH=$ARCH "$CACHE/$tool" --appimage-extract-and-run "$dir" "dist/$NAME.AppImage"
}

for format in $FORMATS; do
  case "$format" in
    deb | rpm | tar | appimage) "build_$format" ;;
    *) echo "Unknown format: $format" >&2; exit 1 ;;
  esac
done
ls -l dist
