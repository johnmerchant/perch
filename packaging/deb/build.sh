#!/bin/sh
set -eu

src=$(cd "$(dirname "$0")/../.." && pwd)
cd "$src"
. packaging/common.sh

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
    build-essential lld pkg-config ca-certificates curl file \
    dpkg-dev desktop-file-utils appstream \
    libdbus-1-dev libssl-dev \
    qt6-base-dev qt6-base-private-dev qt6-base-dev-tools qmake6 \
    qt6-declarative-dev qt6-declarative-private-dev \
    qt6-multimedia-dev qt6-svg-dev
apt-get install -y --no-install-recommends cargo rustc || true
ensure_rust

loaded_at_run_time="\
qml6-module-org-kde-kirigami, \
qml6-module-org-kde-kirigamiaddons-formcard, \
qml6-module-org-kde-kirigamiaddons-datetime, \
qml6-module-org-kde-desktop, \
qml6-module-org-kde-notifications, \
qml6-module-qt-labs-platform, \
qml6-module-qtcore, \
qml6-module-qtmultimedia, \
qml6-module-qtquick, \
qml6-module-qtquick-controls, \
qml6-module-qtquick-dialogs, \
qml6-module-qtquick-effects, \
qml6-module-qtquick-layouts, \
qml6-module-qtquick-shapes, \
qml6-module-qtquick-templates, \
qml6-module-qtquick-window, \
qml6-module-qtqml-models, \
qml6-module-qtqml-workerscript, \
qt6-image-formats-plugins, \
qt6-svg-plugins"

# shellcheck disable=SC1091
. /etc/os-release
suite=${VERSION_CODENAME:-unknown}
version=$(perch_version)
arch=$(dpkg --print-architecture)
version_or_testing=${VERSION_ID:-testing}
debversion="$version-1~$ID$version_or_testing"

export QMAKE="${QMAKE:-$(command -v qmake6 || echo /usr/lib/qt6/bin/qmake)}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/perch-target-$suite}"
cargo build --release --locked

stage=$(mktemp -d)
pkg=$stage/perch
sh packaging/install.sh "$pkg" /usr "$CARGO_TARGET_DIR/release/perch"

rm -rf "$pkg/usr/share/licenses"
mkdir -p "$pkg/usr/share/doc/perch"
cat > "$pkg/usr/share/doc/perch/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: perch
Source: https://github.com/johnmerchant/perch

Files: *
Copyright: John Merchant <john@johnmerchant.dev>
License: GPL-3.0-or-later
 On Debian systems, the full text of the GNU General Public License
 version 3 can be found in the file /usr/share/common-licenses/GPL-3.
EOF

desktop-file-validate "$pkg/usr/share/applications/dev.johnmerchant.Perch.desktop"
appstreamcli validate --no-net "$pkg/usr/share/metainfo/dev.johnmerchant.Perch.metainfo.xml"

minimal_control_for_shlibdeps=$stage/debian/control
mkdir -p "$stage/debian"
printf 'Source: perch\n\nPackage: perch\nArchitecture: any\n' > "$minimal_control_for_shlibdeps"
shlibs=$(cd "$stage" && dpkg-shlibdeps -O "perch/usr/bin/perch" | sed -n 's/^shlibs:Depends=//p')

strip "$pkg/usr/bin/perch"
size=$(du -sk "$pkg/usr" | cut -f1)
mkdir -p "$pkg/DEBIAN"
cat > "$pkg/DEBIAN/control" <<EOF
Package: perch
Version: $debversion
Architecture: $arch
Maintainer: John Merchant <john@johnmerchant.dev>
Installed-Size: $size
Depends: $shlibs, $loaded_at_run_time
Recommends: kwallet6 | gnome-keyring, qml6-module-org-kde-purpose, qml6-module-org-kde-layershell
Section: video
Priority: optional
Homepage: https://github.com/johnmerchant/perch
Description: Desktop client for the Frigate NVR
 Perch is a native desktop client for the Frigate network video recorder,
 built with Qt, Kirigami and Rust: live cameras, review items, tracked
 objects, recordings, exports and system status, with a tray icon and
 desktop notifications for alerts.
EOF

mkdir -p dist
out=dist/perch_${debversion}_${arch}.deb
dpkg-deb --root-owner-group --build "$pkg" "$out"
dpkg-deb --info "$out"

if [ "${PERCH_SMOKE_TEST:-1}" = 1 ]; then
    apt-get install -y --no-install-recommends "./$out" qml-qt6 dbus
    packaging/smoke-test.sh
fi
