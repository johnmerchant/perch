#!/bin/sh
set -eu

src=$(cd "$(dirname "$0")/../.." && pwd)
cd "$src"
. packaging/common.sh
version=$(perch_version)

pacman -Syu --noconfirm --needed base-devel sudo
as_makepkg_refuses_root=builder
id $as_makepkg_refuses_root >/dev/null 2>&1 || useradd -m $as_makepkg_refuses_root
echo 'builder ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/builder

work=$(mktemp -d)
instead_of_githubs_tarball=$work/perch-$version.tar.gz
sed "s/^pkgver=.*/pkgver=$version/" packaging/arch/PKGBUILD > "$work/PKGBUILD"
tar --exclude=./target --exclude=./dist --exclude=./.git --exclude=./result \
    --transform "s,^\.,perch-$version," \
    -czf "$instead_of_githubs_tarball" .
chown -R builder "$work"

(cd "$work" && sudo -u builder makepkg --syncdeps --noconfirm --skipchecksums)

mkdir -p dist
cp "$work"/*.pkg.tar.zst dist/
ls -l dist/*.pkg.tar.zst

if [ "${PERCH_SMOKE_TEST:-1}" = 1 ]; then
    pacman -U --noconfirm dist/perch-*.pkg.tar.zst
    pacman -S --noconfirm --needed dbus
    packaging/smoke-test.sh
fi
