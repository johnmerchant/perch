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
