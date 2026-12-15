#!/bin/sh
# Builds dist/leek-launcher-<version>-x86_64.AppImage in an old container, so
# that it runs on distributions older than this one. Needs podman.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
work=${LEEK_PACKAGE_DIR:-$root/target/packaging}/appimage
image=localhost/leek-launcher-appimage

mkdir -p "$work" "$root/dist"
podman build -t "$image" -f "$root/packaging/appimage.Containerfile" "$root/packaging"
# label=disable instead of :z, which would relabel the checkout for SELinux
podman run --rm --security-opt label=disable \
    -v "$root:/src:ro" -v "$work:/work" -v "$root/dist:/out" \
    "$image" sh /src/packaging/appimage-inside.sh
