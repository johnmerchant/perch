# Helpers shared by the package build scripts. Source it from the repo root.

# Rust 1.88 is the oldest that builds the locked dependencies (Cargo.lock).
PERCH_MIN_RUST=1.88

perch_version() {
    sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1
}

# Use the distribution's Rust if it is new enough; otherwise install a stable
# toolchain with rustup. Rust is only needed to build: the package itself
# depends on nothing from it.
ensure_rust() {
    if command -v rustc >/dev/null && command -v cargo >/dev/null; then
        have=$(rustc --version | cut -d' ' -f2)
        if [ "$(printf '%s\n%s\n' "$PERCH_MIN_RUST" "$have" | sort -V | head -n1)" = "$PERCH_MIN_RUST" ]; then
            echo "Using the distribution's Rust $have"
            return
        fi
        echo "The distribution's Rust $have is older than $PERCH_MIN_RUST; using rustup"
    fi
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
        sh -s -- -y --profile minimal --default-toolchain stable
    PATH=$HOME/.cargo/bin:$PATH
    export PATH
    rustc --version
}

# Refresh zypper's repositories, riding out openSUSE's download servers
# being slow or down: retry with backoff, then move the repositories to
# other official mirrors in turn. (zypper skips a repository it cannot
# refresh and carries on, so a later install fails for no clear reason.)
PERCH_OPENSUSE_MIRRORS="https://mirrorcache-us.opensuse.org https://mirrorcache-eu.opensuse.org https://ftp.gwdg.de/pub/opensuse https://provo-mirror.opensuse.org"

zypper_refresh() {
    # Leap 16 makes its repositories from a service that rewrites them on
    # every refresh, which would undo a change of mirror: keep them as they
    # are. The codecs repository (openh264) is not needed to build.
    for service in /etc/zypp/services.d/*.service; do
        [ -e "$service" ] || continue
        zypper --non-interactive modifyservice --no-refresh "$(basename "$service" .service)"
    done
    for repo in /etc/zypp/repos.d/*openh264*.repo; do
        [ -e "$repo" ] && sed -i 's/^enabled=1/enabled=0/' "$repo"
    done
    for wait in 10 30 60; do
        zypper --non-interactive --gpg-auto-import-keys refresh && return
        echo "zypper refresh failed; trying again in ${wait}s"
        sleep "$wait"
    done
    for mirror in $PERCH_OPENSUSE_MIRRORS; do
        echo "openSUSE's servers are not answering; using $mirror"
        sed -i -E "s#^baseurl=https?://[^/]*(cdn|download)\.opensuse\.org(/[^?]*)?#baseurl=$mirror\2#; s#^baseurl=https?://(mirrorcache-(us|eu)\.opensuse\.org|ftp\.gwdg\.de/pub/opensuse|provo-mirror\.opensuse\.org)#baseurl=$mirror#" \
            /etc/zypp/repos.d/*.repo
        zypper --non-interactive --gpg-auto-import-keys refresh && return
    done
    echo "no openSUSE mirror answered" >&2
    return 1
}

# zypper or dnf install, retrying a failed download.
pkg_install() {
    for wait in 10 30 60 0; do
        if command -v zypper >/dev/null; then
            zypper --non-interactive install --no-recommends "$@" && return
        else
            dnf -y --setopt=retries=10 install "$@" && return
        fi
        [ "$wait" = 0 ] && return 1
        echo "install failed; trying again in ${wait}s"
        sleep "$wait"
    done
}
