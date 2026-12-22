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

# The Plasma tray applet, with the app's installed path in place of @PERCH@:
# plasmashell's PATH need not have it.
applet=$root/share/plasma/plasmoids/dev.johnmerchant.perch.tray
(cd "$src/plasmoid/package" && find . -type f) | while read -r f; do
    install -Dm644 "$src/plasmoid/package/$f" "$applet/$f"
done
sed -i "s|\"@PERCH@\"|\"$prefix/bin/perch\"|g" "$applet/contents/ui/main.qml"
grep -q '"@PERCH@"' "$applet/contents/ui/main.qml" &&
    { echo "error: @PERCH@ left in the applet" >&2; exit 1; }

install -Dm644 "$src/LICENSE" "$root/share/licenses/perch/LICENSE"
