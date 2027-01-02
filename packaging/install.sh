#!/bin/sh
set -eu
umask 022

if [ $# -lt 2 ]; then
    echo "usage: $0 DESTDIR PREFIX [BINARY]  (DESTDIR may be \"\")" >&2
    exit 2
fi

destdir=$1
prefix=$2
src=$(cd "$(dirname "$0")/.." && pwd)
binary=${3:-$src/target/release/perch}
root=$destdir$prefix

install_file() {
    mkdir -p "$(dirname "$3")"
    install -m "$1" "$2" "$3"
}

install_file 755 "$binary" "$root/bin/perch"

install_file 644 "$src/data/applications/dev.johnmerchant.Perch.desktop" \
    "$root/share/applications/dev.johnmerchant.Perch.desktop"
install_file 644 "$src/data/knotifications6/perch.notifyrc" \
    "$root/share/knotifications6/perch.notifyrc"
install_file 644 "$src/data/metainfo/dev.johnmerchant.Perch.metainfo.xml" \
    "$root/share/metainfo/dev.johnmerchant.Perch.metainfo.xml"
install_file 644 "$src/data/krunner/dbusplugins/dev.johnmerchant.Perch.desktop" \
    "$root/share/krunner/dbusplugins/dev.johnmerchant.Perch.desktop"

(cd "$src/data/icons" && find . -type f) | while read -r icon; do
    install_file 644 "$src/data/icons/$icon" "$root/share/icons/$icon"
done

copy_tree() {
    (cd "$1" && find . -type f) | while read -r f; do
        install_file 644 "$1/$f" "$2/$f"
    done
}
plasma_part() {
    source_dir=$src/plasmoid/$1
    part=$root/share/plasma/$2
    copy_tree "$source_dir" "$part"
    copy_tree "$src/plasmoid/shared" "$part/contents/ui"
    absolute_as_plasmashell_may_lack_it_on_path=$prefix/bin/perch
    run_by_plasmashell=${PERCH_RUN_BY_PLASMASHELL:-$absolute_as_plasmashell_may_lack_it_on_path}
    sed -i.orig "s|\"@PERCH@\"|\"$run_by_plasmashell\"|g" "$part/contents/ui/PerchApp.qml"
    rm "$part/contents/ui/PerchApp.qml.orig"
    if grep -rq '"@PERCH@"' "$part"; then
        echo "error: @PERCH@ left in $2" >&2
        exit 1
    fi
}
plasma_part package plasmoids/dev.johnmerchant.perch.tray
plasma_part cameras plasmoids/dev.johnmerchant.perch.cameras
plasma_part wallpaper wallpapers/dev.johnmerchant.perch.wallpaper

install_file 644 "$src/LICENSE" "$root/share/licenses/perch/LICENSE"
