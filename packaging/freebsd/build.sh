#!/bin/sh
set -eu

src=$(cd "$(dirname "$0")/../.." && pwd)
cd "$src"

needed_to_run="\
dbus \
qt6-base \
qt6-declarative \
qt6-multimedia \
qt6-svg \
qt6-imageformats \
kf6-kirigami \
kirigami-addons-qt6 \
kf6-qqc2-desktop-style \
kf6-knotifications"
adds_sharing_and_corner_popups="kf6-purpose plasma6-layer-shell-qt"

export ASSUME_ALWAYS_YES=yes
pkg update
# shellcheck disable=SC2086
pkg install -y rust pkgconf desktop-file-utils AppStream $needed_to_run
for name in $adds_sharing_and_corner_popups; do
    pkg install -y "$name" || echo "FreeBSD has no $name package at the moment; going on without it"
done

export LANG=C.UTF-8
export QMAKE="${QMAKE:-/usr/local/bin/qmake6}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/perch-target-freebsd}"
cargo build --release --locked
QT_QPA_PLATFORM=offscreen cargo test --locked

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
stage=$work/stage
sh packaging/install.sh "$stage" /usr/local "$CARGO_TARGET_DIR/release/perch"
strip "$stage/usr/local/bin/perch"

desktop-file-validate "$stage/usr/local/share/applications/dev.johnmerchant.Perch.desktop"
appstreamcli validate --no-net "$stage/usr/local/share/metainfo/dev.johnmerchant.Perch.metainfo.xml"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)

{
    cat <<MANIFEST
name: perch
version: "$version"
origin: multimedia/perch
comment: "Desktop client for the Frigate NVR"
desc: "Perch is a native desktop client for the Frigate network video recorder, built with Qt, Kirigami and Rust."
maintainer: "john@johnmerchant.dev"
www: "https://github.com/johnmerchant/perch"
prefix: /usr/local
categories: [multimedia]
licenselogic: single
licenses: [GPLv3+]
MANIFEST
    echo 'deps: {'
    for name in $needed_to_run; do
        pkg query '  "%n": {origin: "%o", version: "%v"}' "$name"
    done
    echo '}'
} > "$work/manifest"
(cd "$stage/usr/local" && find . -type f | sed 's|^\./||' | sort) > "$work/plist"

mkdir -p dist
pkg create -M "$work/manifest" -p "$work/plist" -r "$stage" -o dist

if [ "${PERCH_SMOKE_TEST:-1}" != 0 ]; then
    pkg add -f "dist/perch-$version.pkg"
    packaging/smoke-test.sh
fi
