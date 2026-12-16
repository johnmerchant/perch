#!/bin/sh
# Sign the release assets in DIR with the project's OpenPGP release key:
#
#   PERCH_SIGNING_KEY=<armored secret key> [PERCH_SIGNING_PASSPHRASE=...] \
#     packaging/sign.sh DIR
#
# - RPMs get an embedded signature (rpmsign), which dnf and zypper check
#   once the key is imported.
# - Arch packages get a detached binary .sig beside them, as pacman expects.
# - SHA256SUMS is written over everything, and every file other than a .sig
#   gets a detached, armored .asc, SHA256SUMS included.
# - The public key goes in DIR as perch-release-key.asc.
#
# Every signature is verified before the script exits. Needs gpg, and rpmsign
# and rpmkeys when there are RPMs (on Ubuntu: apt-get install rpm).
set -eu

dir=$1
if [ -z "${PERCH_SIGNING_KEY:-}" ]; then
    echo "error: PERCH_SIGNING_KEY is not set; refusing to publish unsigned packages" >&2
    exit 1
fi

GNUPGHOME=$(mktemp -d)
export GNUPGHOME
trap 'gpgconf --kill gpg-agent >/dev/null 2>&1 || true; rm -rf "$GNUPGHOME"' EXIT
chmod 700 "$GNUPGHOME"

printf '%s\n' "$PERCH_SIGNING_KEY" | gpg --batch --import
fpr=$(gpg --batch --with-colons --list-secret-keys | awk -F: '/^fpr:/ { print $10; exit }')
echo "Signing with $fpr"

pass=$GNUPGHOME/passphrase
printf '%s' "${PERCH_SIGNING_PASSPHRASE:-}" > "$pass"
sign() {
    gpg --batch --yes --pinentry-mode loopback --passphrase-file "$pass" \
        --local-user "$fpr" "$@"
}

cd "$dir"
gpg --batch --armor --export "$fpr" > perch-release-key.asc

# RPMs: embedded signatures.
for rpm in *.rpm; do
    [ -e "$rpm" ] || continue
    rpmsign --addsign \
        --define "_gpg_name $fpr" \
        --define "_gpg_sign_cmd_extra_args --batch --pinentry-mode loopback --passphrase-file $pass" \
        "$rpm"
done

# Arch: detached binary signatures.
for pkg in *.pkg.tar.zst; do
    [ -e "$pkg" ] || continue
    sign --detach-sign --output "$pkg.sig" "$pkg"
done

# Checksums over the final files, then a detached signature for each file.
rm -f SHA256SUMS SHA256SUMS.asc
sha256sum -- * > SHA256SUMS
for f in *; do
    case $f in
        *.sig | *.asc) continue ;;
    esac
    sign --armor --detach-sign --output "$f.asc" "$f"
done

# Check every signature against the exported public key alone.
verify=$(mktemp -d)
gpg --homedir "$verify" --batch --import perch-release-key.asc 2>/dev/null
for s in *.asc *.sig; do
    [ -e "$s" ] || continue
    [ "$s" = perch-release-key.asc ] && continue
    gpg --homedir "$verify" --batch --verify "$s" "${s%.*}" 2>/dev/null ||
        { echo "error: bad signature $s" >&2; exit 1; }
done
if ls ./*.rpm >/dev/null 2>&1; then
    rpmdb=$(mktemp -d)
    rpmkeys --dbpath "$rpmdb" --import perch-release-key.asc
    rpmkeys --dbpath "$rpmdb" --checksig ./*.rpm
    rpmkeys --dbpath "$rpmdb" --checksig ./*.rpm | grep -v -q 'signatures OK' &&
        { echo "error: an RPM signature does not verify" >&2; exit 1; }
    rm -rf "$rpmdb"
fi
rm -rf "$verify"
echo "All signatures verify."
