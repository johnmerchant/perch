#!/bin/sh
# Write the AUR's PKGBUILD and .SRCINFO for a release tag into dist/aur/, with
# pkgver set and the checksum of GitHub's tarball for the tag filled in. Run
# in an archlinux container (makepkg writes .SRCINFO) after the tag is pushed:
#
#   podman run --rm -v "$PWD:/src" -w /src archlinux:latest packaging/arch/aur.sh v0.1.0
set -eu

tag=$1
version=${tag#v}
src=$(cd "$(dirname "$0")/../.." && pwd)
cd "$src"

pacman -Sy --noconfirm --needed base-devel sudo curl
id builder >/dev/null 2>&1 || useradd -m builder

out=dist/aur
mkdir -p "$out"
tarball=$(mktemp)
curl -sSfL -o "$tarball" "https://github.com/johnmerchant/perch/archive/$tag.tar.gz"
sum=$(sha256sum "$tarball" | cut -d' ' -f1)
rm -f "$tarball"
sed -e "s/^pkgver=.*/pkgver=$version/" \
    -e "s/^sha256sums=.*/sha256sums=('$sum')/" \
    packaging/arch/PKGBUILD > "$out/PKGBUILD"
chown -R builder "$out"
srcinfo=$(cd "$out" && sudo -u builder makepkg --printsrcinfo)
printf '%s\n' "$srcinfo" > "$out/.SRCINFO"
cat "$out/.SRCINFO"
