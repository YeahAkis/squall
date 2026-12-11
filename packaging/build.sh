#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

export VERSION="${VERSION:-$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)}"
label="${LABEL:-$VERSION}"
target="${CARGO_TARGET_DIR:-target}"
dist="$target/dist"

cargo build --release --locked

rm -rf "$dist" "$target/stage"
mkdir -p "$dist" "$target/stage"
cp "$target/release/squall" assets/squall.desktop assets/logo.svg assets/logo.png \
  assets/io.github.yeahakis.squall.metainfo.xml LICENSE "$target/stage/"

sed "s|@stage@|$target/stage|g" packaging/nfpm.yaml > "$target/nfpm.yaml"
nfpm package -f "$target/nfpm.yaml" -p deb -t "$dist/squall-$label-amd64.deb"
nfpm package -f "$target/nfpm.yaml" -p rpm -t "$dist/squall-$label-x86_64.rpm"
nfpm package -f "$target/nfpm.yaml" -p archlinux -t "$dist/squall-$label-x86_64.pkg.tar.zst"

tarball="$target/tar/squall-$label"
rm -rf "$target/tar"
mkdir -p "$tarball"
cp "$target/stage/"* "$tarball/"
tar -C "$target/tar" -czf "$dist/squall-$label-x86_64.tar.gz" "squall-$label"

appdir="$target/AppDir"
rm -rf "$appdir"
install -Dm755 "$target/release/squall" "$appdir/usr/bin/squall"
install -Dm644 assets/squall.desktop "$appdir/usr/share/applications/squall.desktop"
install -Dm644 assets/logo.png "$appdir/usr/share/icons/hicolor/512x512/apps/squall.png"
install -Dm644 assets/io.github.yeahakis.squall.metainfo.xml "$appdir/usr/share/metainfo/io.github.yeahakis.squall.metainfo.xml"
cp assets/squall.desktop "$appdir/squall.desktop"
cp assets/logo.png "$appdir/squall.png"
ln -s usr/bin/squall "$appdir/AppRun"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 appimagetool --no-appstream "$appdir" "$dist/squall-$label-x86_64.AppImage"

ls -lh "$dist"
