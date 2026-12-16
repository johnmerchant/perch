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

install -Dm644 "$src/data/applications/org.perch.Perch.desktop" \
    "$root/share/applications/org.perch.Perch.desktop"
install -Dm644 "$src/data/knotifications6/perch.notifyrc" \
    "$root/share/knotifications6/perch.notifyrc"
install -Dm644 "$src/data/metainfo/org.perch.Perch.metainfo.xml" \
    "$root/share/metainfo/org.perch.Perch.metainfo.xml"

# Every icon under data/icons (the app icon, the alert icon, and any symbolic
# or sized variants added later).
(cd "$src/data/icons" && find . -type f) | while read -r icon; do
    install -Dm644 "$src/data/icons/$icon" "$root/share/icons/$icon"
done

# The Plasma tray applet, once it exists.
if [ -d "$src/plasmoid/package" ]; then
    (cd "$src/plasmoid/package" && find . -type f) | while read -r f; do
        install -Dm644 "$src/plasmoid/package/$f" \
            "$root/share/plasma/plasmoids/org.perch.tray/$f"
    done
fi

install -Dm644 "$src/LICENSE" "$root/share/licenses/perch/LICENSE"
