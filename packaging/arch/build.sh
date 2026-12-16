#!/bin/sh
# Build the Arch package in a fresh archlinux container, as root:
#
#   podman run --rm -v "$PWD:/src" -w /src archlinux:latest packaging/arch/build.sh
#
# Builds the AUR PKGBUILD against the working tree (not the GitHub tarball)
# and writes dist/perch-VERSION-1-ARCH.pkg.tar.zst.
set -eu

src=$(cd "$(dirname "$0")/../.." && pwd)
cd "$src"
. packaging/common.sh
version=$(perch_version)

pacman -Syu --noconfirm --needed base-devel sudo
# makepkg refuses to run as root.
id builder >/dev/null 2>&1 || useradd -m builder
echo 'builder ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/builder

work=$(mktemp -d)
sed "s/^pkgver=.*/pkgver=$version/" packaging/arch/PKGBUILD > "$work/PKGBUILD"
# makepkg uses a source file that is already there instead of downloading
# it; give it the working tree under the GitHub tarball's name.
tar --exclude=./target --exclude=./dist --exclude=./.git --exclude=./result \
    --transform "s,^\.,perch-$version," \
    -czf "$work/perch-$version.tar.gz" .
chown -R builder "$work"

(cd "$work" && sudo -u builder makepkg --syncdeps --noconfirm --skipchecksums)

mkdir -p dist
cp "$work"/*.pkg.tar.zst dist/
ls -l dist/*.pkg.tar.zst

# Install it as a user would, which checks the dependency names resolve, then
# check it loads.
if [ "${PERCH_SMOKE_TEST:-1}" = 1 ]; then
    pacman -U --noconfirm dist/perch-*.pkg.tar.zst
    pacman -S --noconfirm --needed dbus
    packaging/smoke-test.sh
fi
