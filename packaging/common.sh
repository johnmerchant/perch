PERCH_MIN_RUST=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)

perch_version() {
    sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1
}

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

PERCH_OPENSUSE_MIRRORS="https://mirrorcache-us.opensuse.org https://mirrorcache-eu.opensuse.org https://ftp.gwdg.de/pub/opensuse https://provo-mirror.opensuse.org"

keep_services_from_undoing_a_change_of_mirror() {
    for service in /etc/zypp/services.d/*.service; do
        [ -e "$service" ] || continue
        zypper --non-interactive modifyservice --no-refresh "$(basename "$service" .service)"
    done
}

disable_the_codecs_repository() {
    for repo in /etc/zypp/repos.d/*openh264*.repo; do
        [ -e "$repo" ] && sed -i 's/^enabled=1/enabled=0/' "$repo"
    done
}

zypper_refresh() {
    keep_services_from_undoing_a_change_of_mirror
    disable_the_codecs_repository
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
