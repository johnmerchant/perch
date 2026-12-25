#!/bin/sh
set -eu

src=$(cd "$(dirname "$0")/../.." && pwd)
cd "$src"
. packaging/common.sh

version=$(perch_version)
top=$(mktemp -d)
mkdir -p "$top/SOURCES" "$top/SPECS" dist

move_tumbleweed_to_its_repositories_snapshot() {
    grep -q '^ID="\{0,1\}opensuse-tumbleweed' /etc/os-release || return 0
    for wait in 10 30 0; do
        zypper --non-interactive dist-upgrade --no-recommends --allow-downgrade && break
        [ "$wait" = 0 ] && exit 1
        sleep "$wait"
    done
}

on_enterprise_linux() { [ -n "$(rpm --eval '%{?rhel}')" ] && [ -z "$(rpm --eval '%{?fedora}')" ]; }

enable_epel_for_kde_and_crb_for_qt_private_headers() {
    pkg_install epel-release 'dnf-command(config-manager)'
    dnf config-manager --set-enabled crb
}

if command -v zypper >/dev/null; then
    zypper_refresh
    move_tumbleweed_to_its_repositories_snapshot
    pkg_install rpm-build tar gzip curl
    build_requires=$(rpmspec -q --buildrequires packaging/rpm/perch.spec)
    # shellcheck disable=SC2086
    pkg_install $build_requires
    pkg_install cargo rust || true
else
    if on_enterprise_linux; then
        enable_epel_for_kde_and_crb_for_qt_private_headers
    fi
    pkg_install rpm-build 'dnf-command(builddep)' tar gzip curl
    dnf -y --setopt=retries=10 builddep packaging/rpm/perch.spec ||
        { sleep 30; dnf -y --setopt=retries=10 builddep packaging/rpm/perch.spec; }
    pkg_install cargo rust || true
fi

ensure_rust

tar --exclude=./target --exclude=./dist --exclude=./.git --exclude=./result \
    --transform "s,^\.,perch-$version," \
    -czf "$top/SOURCES/perch-$version.tar.gz" .

dist=$(rpm --eval '%{?dist}')
if on_enterprise_linux; then
    el_major_only=$(rpm --eval '%{?rhel}')
    dist=.el$el_major_only
fi
if [ -z "$dist" ]; then
    # shellcheck disable=SC1091
    . /etc/os-release
    case $ID in
        opensuse-tumbleweed) dist=.tw ;;
        opensuse-leap) dist=.lp$(echo "$VERSION_ID" | tr -d .) ;;
        *) dist=.$(echo "$ID$VERSION_ID" | tr -cd 'a-z0-9') ;;
    esac
fi

rpmbuild -ba packaging/rpm/perch.spec \
    --define "_topdir $top" \
    --define "perch_version $version" \
    --define "dist $dist"

find "$top/RPMS" "$top/SRPMS" -name '*.rpm' -exec cp {} dist/ \;
ls -l dist/*.rpm

if [ "${PERCH_SMOKE_TEST:-1}" = 1 ]; then
    rpm=$(find "$top/RPMS" -name 'perch-*.rpm' | head -n1)
    if command -v zypper >/dev/null; then
        zypper --non-interactive install --allow-unsigned-rpm "$rpm" qt6-declarative-tools dbus-1
    else
        dnf -y install "$rpm" qt6-qtdeclarative-devel dbus-daemon
    fi
    packaging/smoke-test.sh
fi
