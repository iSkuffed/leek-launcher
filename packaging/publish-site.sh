#!/bin/sh
# Puts site/, the packages in dist/ and latest.json (what the launcher's updater
# reads, see src/update.rs) together in dist/site, checks them and deploys them.
# With --check it stops before deploying. Needs minisign, jq and npx.
set -eu
cd "$(dirname "$0")/.."
url=https://leek-launcher.leeklauncher.workers.dev
key=$(sed -n 's/^const PUBLIC_KEY: &str = "\(.*\)";/\1/p' src/update.rs)
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n1)
name=leek-launcher-$version
out=dist/site
rm -rf "$out"
mkdir -p "$out"
cp -r site/. "$out/"
mkdir "$out/downloads"
for file in "$name-x86_64.AppImage" "$name-x86_64.deb" "$name-x86_64.rpm" "$name-x86_64.flatpak" \
    "$name-windows-x86_64.zip" "$name-windows-x86_64-setup.exe" \
    SHA256SUMS SHA256SUMS.minisig SHA256SUMS-windows SHA256SUMS-windows.minisig; do
    cp "dist/$file" "$out/downloads/"
done
(
    cd "$out/downloads"
    for sums in SHA256SUMS SHA256SUMS-windows; do
        minisign -Vqm "$sums" -P "$key"
        sha256sum --check --quiet "$sums"
    done
    # every package is on a signed list
    for file in leek-launcher-*; do
        grep -qF "  $file" SHA256SUMS SHA256SUMS-windows || { echo "no checksum for $file" >&2; exit 1; }
    done
)
# every download the page offers is there
grep -o 'href="downloads/[^"]*"' site/index.html | cut -d'"' -f2 | while read -r file; do
    test -f "$out/$file" || { echo "the page links to a missing $file" >&2; exit 1; }
done
ls "$out/downloads" | jq -R . | jq -s --arg v "$version" --arg u "$url" \
    '{tag_name: "v\($v)", html_url: "\($u)/#downloads", assets: map({name: ., browser_download_url: "\($u)/downloads/\(.)"})}' \
    >"$out/latest.json"
[ "${1:-}" = --check ] && exit
npx -y wrangler deploy --name leek-launcher --assets "$out" --compatibility-date 2026-12-01
