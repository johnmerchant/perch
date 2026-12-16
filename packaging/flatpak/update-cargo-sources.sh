#!/bin/sh
# Regenerate cargo-sources.json from Cargo.lock, for the Flatpak's offline
# build. Run it after any change to Cargo.lock; CI fails while they differ.
#
# Needs Python 3 with aiohttp and tomlkit (in Nix:
#   nix shell --impure --expr 'with import (builtins.getFlake "nixpkgs") {};
#     python3.withPackages (p: [p.aiohttp p.tomlkit])'
# ).
set -eu

here=$(cd "$(dirname "$0")" && pwd)
# Pinned so the output only changes when Cargo.lock does.
rev=${FLATPAK_BUILDER_TOOLS_REV:-9d86d336a39b9af38b86f114b6ce5820fe260f91}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

curl -sSfL -o "$tmp/flatpak-cargo-generator.py" \
    "https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/$rev/cargo/flatpak-cargo-generator.py"
python3 -I "$tmp/flatpak-cargo-generator.py" "$here/../../Cargo.lock" \
    -o "$here/cargo-sources.json"
