#!/bin/sh
# Run by build-appimage.sh inside the container; /src is the checkout.
set -eu
id=io.github.iSkuffed.LeekLauncher
export CARGO_HOME=/work/cargo CARGO_TARGET_DIR=/work/target
cd /src
cargo build --release --locked

app=/work/AppDir
rm -rf "$app"
install -Dm755 "$CARGO_TARGET_DIR/release/leek-launcher" "$app/usr/bin/leek-launcher"
install -Dm644 -t "$app/usr/share/applications" "packaging/$id.desktop"
install -Dm644 "packaging/$id.metainfo.xml" "$app/usr/share/metainfo/$id.appdata.xml"
install -Dm644 -t "$app/usr/share/icons/hicolor/512x512/apps" "packaging/$id.png"
install -Dm644 -t "$app/usr/share/licenses/$id" LICENSE
cp "packaging/$id.desktop" "packaging/$id.png" "$app/"
ln -s "$id.png" "$app/.DirIcon"
ln -s usr/bin/leek-launcher "$app/AppRun"

version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n1)
# the name the self-updater looks for in a release
out=/out/leek-launcher-$version-x86_64.AppImage
mksquashfs "$app" /work/app.squashfs -root-owned -noappend -comp zstd -quiet
cat /opt/runtime /work/app.squashfs >"$out"
chmod 755 "$out"
