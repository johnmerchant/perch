#!/bin/sh
set -eu

here=$(cd "$(dirname "$0")" && pwd)
pinned_rev=${FLATPAK_BUILDER_TOOLS_REV:-9d86d336a39b9af38b86f114b6ce5820fe260f91}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

curl -sSfL -o "$tmp/flatpak-cargo-generator.py" \
    "https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/$pinned_rev/cargo/flatpak-cargo-generator.py"
python3 -I "$tmp/flatpak-cargo-generator.py" "$here/../../Cargo.lock" \
    -o "$here/cargo-sources.json"
