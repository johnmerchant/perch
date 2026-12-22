#!/bin/sh
# Install a built Perch into DESTDIR/PREFIX. Every package (deb, rpm, Arch,
# openSUSE, Flatpak) calls this, so the list of installed files lives here
# and nowhere else.
#
#   packaging/install.sh DESTDIR PREFIX [BINARY]
#
# DESTDIR may be empty ("") to install straight into PREFIX, as flatpak-builder
# does. BINARY defaults to target/release/perch, relative to the source root.
set -eu

if [ $# -lt 2 ]; then
    echo "usage: $0 DESTDIR PREFIX [BINARY]" >&2
    exit 2
fi

destdir=$1
prefix=$2
src=$(cd "$(dirname "$0")/.." && pwd)
binary=${3:-$src/target/release/perch}
root=$destdir$prefix

install -Dm755 "$binary" "$root/bin/perch"

install -Dm644 "$src/data/applications/dev.johnmerchant.Perch.desktop" \
    "$root/share/applications/dev.johnmerchant.Perch.desktop"
install -Dm644 "$src/data/knotifications6/perch.notifyrc" \
    "$root/share/knotifications6/perch.notifyrc"
install -Dm644 "$src/data/metainfo/dev.johnmerchant.Perch.metainfo.xml" \
    "$root/share/metainfo/dev.johnmerchant.Perch.metainfo.xml"
# Perch's results in KRunner.
install -Dm644 "$src/data/krunner/dbusplugins/dev.johnmerchant.Perch.desktop" \
    "$root/share/krunner/dbusplugins/dev.johnmerchant.Perch.desktop"

# Every icon under data/icons (the app icon, the alert icon, and any symbolic
# or sized variants added later).
(cd "$src/data/icons" && find . -type f) | while read -r icon; do
    install -Dm644 "$src/data/icons/$icon" "$root/share/icons/$icon"
done

# Perch's Plasma parts, each with the QML they share (plasmoid/shared), and
# with the app's installed path in place of @PERCH@: plasmashell's PATH need
# not have it.
copy_tree() {
    (cd "$1" && find . -type f) | while read -r f; do
        install -Dm644 "$1/$f" "$2/$f"
    done
}
plasma_part() { # its directory in plasmoid/, then where Plasma looks for it
    part=$root/share/plasma/$2
    copy_tree "$src/plasmoid/$1" "$part"
    copy_tree "$src/plasmoid/shared" "$part/contents/ui"
    sed -i "s|\"@PERCH@\"|\"$prefix/bin/perch\"|g" "$part/contents/ui/PerchApp.qml"
    if grep -rq '"@PERCH@"' "$part"; then
        echo "error: @PERCH@ left in $2" >&2
        exit 1
    fi
}
plasma_part package plasmoids/dev.johnmerchant.perch.tray
plasma_part cameras plasmoids/dev.johnmerchant.perch.cameras
plasma_part wallpaper wallpapers/dev.johnmerchant.perch.wallpaper

install -Dm644 "$src/LICENSE" "$root/share/licenses/perch/LICENSE"
