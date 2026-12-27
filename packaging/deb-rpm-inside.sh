#!/bin/sh
# Run by build-deb-rpm.sh inside the container; /src is the checkout.
set -eu
export CARGO_HOME=/work/cargo CARGO_TARGET_DIR=/work/target
cd /src
# the launcher then updates by installing the new package, see src/update.rs
LEEK_LAUNCHER_PACKAGED=package cargo build --release --locked

stage=/work/deb-rpm
rm -rf "$stage"
mkdir -p "$stage"
install -m755 "$CARGO_TARGET_DIR/release/leek-launcher" "$stage/leek-launcher"
cp LICENSE packaging/io.github.iSkuffed.LeekLauncher.* packaging/nfpm.yaml "$stage/"

export VERSION=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n1)
cd "$stage"
for format in deb rpm; do
    nfpm package --config nfpm.yaml --packager "$format" \
        --target "/out/leek-launcher-$VERSION-x86_64.$format"
done
