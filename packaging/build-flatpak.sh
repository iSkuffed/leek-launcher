#!/bin/sh
# Builds dist/leek-launcher-<version>-x86_64.flatpak. Needs flatpak and
# flatpak-builder; the runtime, SDK and Rust extension come from Flathub.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
work=${LEEK_PACKAGE_DIR:-$root/target/packaging}/flatpak
id=io.github.iSkuffed.LeekLauncher
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$root/Cargo.toml" | head -n1)

for ref in org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 \
    org.freedesktop.Sdk.Extension.rust-stable//25.08; do
    flatpak info "$ref" >/dev/null 2>&1 && continue
    flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
    flatpak install --user -y flathub "$ref"
done

mkdir -p "$work" "$root/dist"
flatpak-builder --force-clean --state-dir="$work/state" --repo="$work/repo" \
    "$work/build" "$root/packaging/$id.yml"
flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$root/dist/leek-launcher-$version-x86_64.flatpak" "$id"
