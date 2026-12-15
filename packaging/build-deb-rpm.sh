#!/bin/sh
# Builds dist/leek-launcher-<version>-x86_64.deb and .rpm in the AppImage's
# Ubuntu 22.04 container, so both run wherever glibc is 2.35 or newer. Needs
# podman. The binary is not the AppImage's: it leaves updating to the package
# manager (LEEK_LAUNCHER_PACKAGED, see src/update.rs). It shares the AppImage's
# cargo cache and target folder, so the crates are compiled once; cargo
# rebuilds only the launcher itself when the variable changes.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
work=${LEEK_PACKAGE_DIR:-$root/target/packaging}/appimage
image=localhost/leek-launcher-appimage

mkdir -p "$work" "$root/dist"
podman build -t "$image" -f "$root/packaging/appimage.Containerfile" "$root/packaging"
# label=disable instead of :z, which would relabel the checkout for SELinux
podman run --rm --security-opt label=disable \
    -v "$root:/src:ro" -v "$work:/work" -v "$root/dist:/out" \
    "$image" sh /src/packaging/deb-rpm-inside.sh
