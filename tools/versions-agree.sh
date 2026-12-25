#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

status=0
same() {
    local what=$1 want=$2 got=$3
    [ "$got" = "$want" ] && return
    echo "error: $what is '$got', but should be '$want'"
    status=1
}
first() { sed -n -E "s/$1/\\1/p" "$2" | head -n1; }

version=$(first '^version = "(.*)"' Cargo.toml)
metainfo=data/metainfo/dev.johnmerchant.Perch.metainfo.xml
spec=packaging/rpm/perch.spec
same "Cargo.lock's perch" "$version" "$(grep -A1 '^name = "perch"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')"
same "the newest release in $metainfo" "$version" "$(first '.*<release version="([^"]*)".*' "$metainfo")"
same "the default version in $spec" "$version" "$(first '^Version:.*!\?perch_version:([^}]*)\}.*' "$spec")"
same "the newest %changelog entry in $spec" "$version-1" "$(first '^\* .* - (.*)$' "$spec")"
same "pkgver in packaging/arch/PKGBUILD" "$version" "$(first '^pkgver=(.*)' packaging/arch/PKGBUILD)"

flatpak=packaging/flatpak/dev.johnmerchant.Perch.yml
same "the KDE runtime of CI's Flatpak image" "$(first "^runtime-version: '(.*)'" "$flatpak")" \
    "$(first '.*flatpak-github-actions:kde-(.*)$' .github/workflows/ci.yml)"

major_minor() { first "^$1 = [^\"]*\"([^\"]*)\".*" "$2"; }
for crate in serde_json tiny_http tungstenite; do
    same "$crate in tools/mock-frigate" "$(major_minor $crate Cargo.toml)" "$(major_minor $crate tools/mock-frigate/Cargo.toml)"
done

[ "$status" -eq 0 ] && echo "Versions agree: $version."
exit "$status"
