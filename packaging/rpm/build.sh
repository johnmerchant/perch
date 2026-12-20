#!/bin/sh
# Build the Perch RPM in a fresh Fedora or openSUSE container, as root:
#
#   podman run --rm -v "$PWD:/src" -w /src fedora:43 packaging/rpm/build.sh
#
# Installs the build dependencies, makes the source tarball from the working
# tree, and leaves the binary and source RPMs in dist/.
set -eu

src=$(cd "$(dirname "$0")/../.." && pwd)
cd "$src"
. packaging/common.sh

version=$(perch_version)
top=$(mktemp -d)
mkdir -p "$top/SOURCES" "$top/SPECS" dist

# pkg_install and zypper_refresh (common.sh) retry, and move to another
# openSUSE mirror when its download servers are down.
if command -v zypper >/dev/null; then
    zypper_refresh
    # Tumbleweed's image and its repositories can be a snapshot apart (either
    # way round), and then the -devel packages conflict with the libraries
    # installed: move the image to the repositories' snapshot first.
    if grep -q '^ID="\{0,1\}opensuse-tumbleweed' /etc/os-release; then
        for wait in 10 30 0; do
            zypper --non-interactive dist-upgrade --no-recommends --allow-downgrade && break
            [ "$wait" = 0 ] && exit 1
            sleep "$wait"
        done
    fi
    pkg_install rpm-build tar gzip curl
    # zypper has no builddep for a local spec; install the BuildRequires
    # rpmspec reads out of it.
    deps=$(rpmspec -q --buildrequires packaging/rpm/perch.spec)
    # shellcheck disable=SC2086
    pkg_install $deps
    pkg_install cargo rust || true
else
    # Enterprise Linux (AlmaLinux, Rocky, RHEL): KDE Frameworks are in EPEL,
    # Qt's private headers in CRB.
    if [ -n "$(rpm --eval '%{?rhel}')" ] && [ -z "$(rpm --eval '%{?fedora}')" ]; then
        pkg_install epel-release 'dnf-command(config-manager)'
        dnf config-manager --set-enabled crb
    fi
    pkg_install rpm-build 'dnf-command(builddep)' tar gzip curl
    dnf -y --setopt=retries=10 builddep packaging/rpm/perch.spec ||
        { sleep 30; dnf -y --setopt=retries=10 builddep packaging/rpm/perch.spec; }
    pkg_install cargo rust || true
fi

ensure_rust

# The tarball holds the working tree as it is (so local, uncommitted changes
# build too), without build output.
tar --exclude=./target --exclude=./dist --exclude=./.git --exclude=./result \
    --transform "s,^\.,perch-$version," \
    -czf "$top/SOURCES/perch-$version.tar.gz" .

# Fedora tags its releases (.fc45); openSUSE does not, so give its RPMs a
# tag of their own and Tumbleweed and Leap builds don't share a file name.
dist=$(rpm --eval '%{?dist}')
# One repository per Enterprise Linux major release: .el10, not .el10_1.
rhel=$(rpm --eval '%{?rhel}')
if [ -n "$rhel" ] && [ -z "$(rpm --eval '%{?fedora}')" ]; then
    dist=.el$rhel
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

# Install it as a user would, which checks the dependency names resolve, then
# check it loads.
if [ "${PERCH_SMOKE_TEST:-1}" = 1 ]; then
    rpm=$(find "$top/RPMS" -name 'perch-*.rpm' | head -n1)
    if command -v zypper >/dev/null; then
        zypper --non-interactive install --allow-unsigned-rpm "$rpm" qt6-declarative-tools dbus-1
    else
        dnf -y install "$rpm" qt6-qtdeclarative-devel dbus-daemon
    fi
    packaging/smoke-test.sh
fi
