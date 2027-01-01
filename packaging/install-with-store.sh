#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
. packaging/common.sh

store=${1:?usage: $0 none|gnome-keyring|kwallet6}
if command -v apt-get >/dev/null; then
    case $store in
        none) packages=() ;;
        kwallet6) packages=(kwallet6 libqca-qt6-plugins) ;;
        *) packages=("$store") ;;
    esac
    export DEBIAN_FRONTEND=noninteractive
    apt-get update
    apt-get install -y --no-install-recommends ./dist/*.deb dbus dbus-daemon python3 "${packages[@]}"
else
    case $store in
        none) packages=() ;;
        kwallet6) packages=(kf6-kwallet) ;;
        *) packages=("$store") ;;
    esac
    dnf -y --setopt=retries=10 --setopt=install_weak_deps=False install \
        ./dist/*."$(uname -m)".rpm dbus-daemon python3 "${packages[@]}"
fi

if [ "$store" = none ] && { command -v gnome-keyring-daemon || command -v ksecretd || command -v kwalletd6; }; then
    echo "a password store came along with Perch" >&2
    exit 1
fi
