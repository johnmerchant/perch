#!/usr/bin/env bash
# Build Perch's package repositories, for GitHub Pages, from release assets:
#
#   PERCH_SIGNING_KEY=<armored secret key> [PERCH_SIGNING_PASSPHRASE=...] \
#     packaging/repos.sh OUT URL RELEASE_DIR...
#
# RELEASE_DIR holds one release's assets each, newest first; URL is where OUT
# will be served. It writes, all signed with the release key:
#
#   OUT/apt/       an APT repository, a suite per distribution (debian13,
#                  ubuntu26.04, ...), with every release given
#   OUT/rpm/<os>/  a dnf/zypper repository per distribution (fc44, lp160,
#                  tw, ...), and perch-<os>.repo to add it
#   OUT/arch/      a pacman repository, "perch"
#   OUT/flatpak/   a Flatpak repository with the newest release, its
#                  runtime from Flathub; perch.flatpakrepo and
#                  dev.johnmerchant.Perch.flatpakref to add it
#   OUT/perch-release-key.asc, and OUT/index.html saying how to use each.
#
# Needs gpg, apt-ftparchive, createrepo_c, repo-add (pacman) and flatpak.
set -euo pipefail

out=$1 url=${2%/}
shift 2
releases=("$@")
[ -n "${PERCH_SIGNING_KEY:-}" ] || { echo "error: PERCH_SIGNING_KEY is not set" >&2; exit 1; }

# The key in a throwaway keyring, its passphrase given to the agent ahead,
# so tools that sign through it (ostree, repo-add) need no prompt.
GNUPGHOME=$(mktemp -d)
export GNUPGHOME
trap 'gpgconf --kill gpg-agent >/dev/null 2>&1 || true; rm -rf "$GNUPGHOME"' EXIT
chmod 700 "$GNUPGHOME"
echo allow-preset-passphrase > "$GNUPGHOME/gpg-agent.conf"
printf '%s\n' "$PERCH_SIGNING_KEY" | gpg --batch --quiet --import
fpr=$(gpg --batch --with-colons --list-secret-keys | awk -F: '/^fpr:/ { print $10; exit }')
if [ -n "${PERCH_SIGNING_PASSPHRASE:-}" ]; then
    preset=$(gpgconf --list-dirs libexecdir)/gpg-preset-passphrase
    for grip in $(gpg --batch --with-colons --with-keygrip --list-secret-keys | awk -F: '/^grp:/ { print $10 }'); do
        printf '%s' "$PERCH_SIGNING_PASSPHRASE" | "$preset" --preset "$grip"
    done
fi
sign() { gpg --batch --yes --local-user "$fpr" "$@"; }

rm -rf "$out"
mkdir -p "$out"
gpg --batch --armor --export "$fpr" > "$out/perch-release-key.asc"

# ---- APT ---------------------------------------------------------------------
# Packages are named perch_<version>.<suite>_amd64.deb (debian13, ...): each
# suite gets its own pool directory.
for r in "${releases[@]}"; do
    for deb in "$r"/*.deb; do
        [ -e "$deb" ] || continue
        suite=$(basename "$deb" | sed -E 's/.*\.([a-z]+[0-9.]*[a-z]*)_amd64\.deb$/\1/')
        mkdir -p "$out/apt/pool/$suite"
        cp "$deb" "$out/apt/pool/$suite/"
    done
done
suites=$(ls "$out/apt/pool" 2>/dev/null || true)
(
    cd "$out/apt"
    for suite in $suites; do
        dir=dists/$suite/main/binary-amd64
        mkdir -p "$dir"
        apt-ftparchive packages "pool/$suite" > "$dir/Packages"
        gzip -9kn "$dir/Packages"
        apt-ftparchive \
            -o APT::FTPArchive::Release::Origin=Perch \
            -o APT::FTPArchive::Release::Label=Perch \
            -o APT::FTPArchive::Release::Suite="$suite" \
            -o APT::FTPArchive::Release::Codename="$suite" \
            -o APT::FTPArchive::Release::Architectures=amd64 \
            -o APT::FTPArchive::Release::Components=main \
            release "dists/$suite" > "dists/$suite/Release"
        sign --clearsign --output "dists/$suite/InRelease" "dists/$suite/Release"
        sign --armor --detach-sign --output "dists/$suite/Release.gpg" "dists/$suite/Release"
    done
)

# ---- RPM ---------------------------------------------------------------------
# perch-<version>-1.<os>.x86_64.rpm; the RPMs carry their own signatures.
for r in "${releases[@]}"; do
    for rpm in "$r"/*.x86_64.rpm; do
        [ -e "$rpm" ] || continue
        os=$(basename "$rpm" | sed -E 's/.*-[0-9]+\.([a-z]+[0-9]*)\.x86_64\.rpm$/\1/')
        mkdir -p "$out/rpm/$os"
        cp "$rpm" "$out/rpm/$os/"
    done
done
for dir in "$out"/rpm/*/; do
    [ -d "$dir" ] || continue
    os=$(basename "$dir")
    createrepo_c --quiet "$dir"
    sign --armor --detach-sign --output "$dir/repodata/repomd.xml.asc" "$dir/repodata/repomd.xml"
    cat > "$out/rpm/perch-$os.repo" <<EOF
[perch]
name=Perch
baseurl=$url/rpm/$os
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$url/perch-release-key.asc
EOF
done

# ---- Arch --------------------------------------------------------------------
mkdir -p "$out/arch/x86_64"
for r in "${releases[@]}"; do
    for pkg in "$r"/*.pkg.tar.zst; do
        [ -e "$pkg" ] || continue
        cp "$pkg" "$pkg.sig" "$out/arch/x86_64/"
    done
done
if ls "$out"/arch/x86_64/*.pkg.tar.zst >/dev/null 2>&1; then
    (
        cd "$out/arch/x86_64"
        # Newest first in RELEASE_DIR, so add oldest first: the last wins.
        mapfile -t pkgs < <(ls -1 ./*.pkg.tar.zst | sort -V)
        repo-add --quiet perch.db.tar.gz "${pkgs[@]}"
        # Pages serves no symlinks: real files under the names pacman asks for.
        for f in perch.db perch.files; do rm -f "$f"; cp "$f.tar.gz" "$f"; done
        for f in perch.db perch.db.tar.gz perch.files perch.files.tar.gz; do
            sign --detach-sign --output "$f.sig" "$f"
        done
    )
fi

# ---- Flatpak -----------------------------------------------------------------
newest=${releases[0]}
if [ -e "$newest/dev.johnmerchant.Perch.flatpak" ]; then
    repo=$out/flatpak/repo
    mkdir -p "$repo"
    ostree init --mode=archive-z2 --repo="$repo"
    flatpak build-import-bundle --gpg-sign="$fpr" --gpg-homedir="$GNUPGHOME" \
        "$repo" "$newest/dev.johnmerchant.Perch.flatpak"
    flatpak build-update-repo --gpg-sign="$fpr" --gpg-homedir="$GNUPGHOME" \
        --title="Perch" --default-branch=master --generate-static-deltas --prune "$repo"
    key=$(gpg --batch --export "$fpr" | base64 -w0)
    cat > "$out/flatpak/perch.flatpakrepo" <<EOF
[Flatpak Repo]
Title=Perch
Url=$url/flatpak/repo/
Homepage=https://github.com/johnmerchant/perch
Comment=Perch, a KDE client for the Frigate NVR
Icon=https://raw.githubusercontent.com/johnmerchant/perch/main/data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch.svg
GPGKey=$key
EOF
    cat > "$out/flatpak/dev.johnmerchant.Perch.flatpakref" <<EOF
[Flatpak Ref]
Name=dev.johnmerchant.Perch
Branch=master
Title=Perch
Url=$url/flatpak/repo/
SuggestRemoteName=perch
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
IsRuntime=false
GPGKey=$key
EOF
fi

# ---- How to use them ---------------------------------------------------------
cat > "$out/index.html" <<EOF
<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>Perch packages</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>body{font:16px/1.5 system-ui,sans-serif;max-width:46em;margin:2em auto;padding:0 1em}
pre{background:#f3f3f3;padding:.8em;overflow-x:auto}code{font-size:.92em}</style></head>
<body>
<h1>Perch packages</h1>
<p>Package repositories for <a href="https://github.com/johnmerchant/perch">Perch</a>,
a KDE client for the Frigate NVR, signed with
<a href="perch-release-key.asc">Perch's release key</a> (<code>$fpr</code>).</p>

<h2>Flatpak</h2>
<pre><code>flatpak install $url/flatpak/dev.johnmerchant.Perch.flatpakref</code></pre>
<p>Or add the repository: <code>flatpak remote-add perch $url/flatpak/perch.flatpakrepo</code>.
Its runtime comes from Flathub.</p>

<h2>Debian and Ubuntu</h2>
<pre><code>curl -fsSL $url/perch-release-key.asc | sudo gpg --dearmor -o /usr/share/keyrings/perch.gpg
echo "deb [signed-by=/usr/share/keyrings/perch.gpg] $url/apt SUITE main" | sudo tee /etc/apt/sources.list.d/perch.list
sudo apt update &amp;&amp; sudo apt install perch</code></pre>
<p>SUITE is one of: $(echo $suites | sed 's/ /, /g').</p>

<h2>Fedora</h2>
<pre><code>sudo dnf config-manager addrepo --from-repofile=$url/rpm/perch-fc44.repo
sudo dnf install perch</code></pre>
<p>Use <code>fc45</code> on Fedora 45.</p>

<h2>AlmaLinux, Rocky Linux and RHEL 10</h2>
<pre><code>sudo dnf install epel-release   # on RHEL: the EPEL release RPM from Fedora
sudo dnf config-manager --add-repo $url/rpm/perch-el10.repo
sudo dnf install perch</code></pre>

<h2>openSUSE</h2>
<pre><code>sudo zypper addrepo $url/rpm/perch-tw.repo
sudo zypper install perch</code></pre>
<p>Use <code>lp160</code> or <code>lp161</code> on Leap 16.0 or 16.1.</p>

<h2>Arch Linux</h2>
<pre><code>curl -fsSL $url/perch-release-key.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key $fpr
printf '[perch]\nServer = $url/arch/\$arch\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Sy perch</code></pre>
</body></html>
EOF
echo "Repositories in $out"
