#!/bin/sh
# Builds, in dist/, the Windows installer, the zip the self-updater takes and
# SHA256SUMS-windows. Needs cargo-xwin, zip, and Inno Setup 6 or newer: set ISCC to its
# ISCC.exe. Away from Windows it runs under Wine ($WINE, default "wine").
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
: "${ISCC:?set ISCC to the path of Inno Setup\'s ISCC.exe}"
wine=${WINE:-wine}
target=${CARGO_TARGET_DIR:-$root/target}
stage=${LEEK_PACKAGE_DIR:-$target/packaging}/windows
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n1)
name=leek-launcher-$version-windows-x86_64

# the C runtime goes inside the exe, so a fresh PC needs nothing installed first; the
# remap and pdbaltpath keep the builder's home folder, so their name, out of the exe
RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$HOME=build -C link-arg=/PDBALTPATH:%_PDB%" \
    cargo xwin build --release --locked --target x86_64-pc-windows-msvc

rm -rf "$stage"
mkdir -p "$stage/leek-launcher" "$root/dist"
cp "$target/x86_64-pc-windows-msvc/release/leek-launcher.exe" "$stage/leek-launcher/"
cp LICENSE "$stage/leek-launcher/LICENSE.txt"
rm -f "$root/dist/$name.zip"
# the names the self-updater looks for, in the zip and in a release
(cd "$stage" && zip -q "$root/dist/$name.zip" leek-launcher/leek-launcher.exe leek-launcher/LICENSE.txt)

"$wine" "$ISCC" /Qp "/DVersion=$version" \
    "/DSource=$("$wine" winepath -w "$stage/leek-launcher")" \
    "/O$("$wine" winepath -w "$root/dist")" \
    "$("$wine" winepath -w "$root/packaging/leek-launcher.iss")"

(cd "$root/dist" && sha256sum "$name.zip" "$name-setup.exe" >SHA256SUMS-windows)
