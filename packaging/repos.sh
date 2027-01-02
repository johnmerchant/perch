#!/usr/bin/env bash
set -euo pipefail

usage="usage: PERCH_SIGNING_KEY=<armored secret key> [PERCH_SIGNING_PASSPHRASE=...] repos.sh OUT URL NEWEST_RELEASE_DIR [OLDER_RELEASE_DIR...]"
[ $# -ge 3 ] || { echo "$usage" >&2; exit 2; }
out=$1 url=${2%/}
shift 2
newest_first=("$@")
[ -n "${PERCH_SIGNING_KEY:-}" ] || { echo "error: PERCH_SIGNING_KEY is not set" >&2; exit 1; }

GNUPGHOME=$(mktemp -d)
export GNUPGHOME
trap 'gpgconf --kill gpg-agent >/dev/null 2>&1 || true; rm -rf "$GNUPGHOME"' EXIT
chmod 700 "$GNUPGHOME"
echo allow-preset-passphrase > "$GNUPGHOME/gpg-agent.conf"
printf '%s\n' "$PERCH_SIGNING_KEY" | gpg --batch --quiet --import
fpr=$(gpg --batch --with-colons --list-secret-keys | awk -F: '/^fpr:/ { print $10; exit }')
give_the_agent_the_passphrase_so_nothing_prompts() {
    preset=$(gpgconf --list-dirs libexecdir)/gpg-preset-passphrase
    for grip in $(gpg --batch --with-colons --with-keygrip --list-secret-keys | awk -F: '/^grp:/ { print $10 }'); do
        printf '%s' "$PERCH_SIGNING_PASSPHRASE" | "$preset" --preset "$grip"
    done
}
[ -z "${PERCH_SIGNING_PASSPHRASE:-}" ] || give_the_agent_the_passphrase_so_nothing_prompts
sign() { gpg --batch --yes --local-user "$fpr" "$@"; }

rm -rf "$out"
mkdir -p "$out"
gpg --batch --armor --export "$fpr" > "$out/perch-release-key.asc"

echo "== APT"
for r in "${newest_first[@]}"; do
    for deb in "$r"/*.deb; do
        [ -e "$deb" ] || continue
        suite=$(basename "$deb" | sed -E 's/.*\.([a-z]+[0-9.]*[a-z]*)_(amd64|arm64)\.deb$/\1/')
        mkdir -p "$out/apt/pool/$suite"
        cp "$deb" "$out/apt/pool/$suite/"
    done
done
suites=$(ls "$out/apt/pool" 2>/dev/null || true)
(
    cd "$out/apt"
    for suite in $suites; do
        architectures=()
        for arch in amd64 arm64; do
            compgen -G "pool/$suite/*_$arch.deb" >/dev/null || continue
            architectures+=("$arch")
            dir=dists/$suite/main/binary-$arch
            mkdir -p "$dir"
            apt-ftparchive --arch "$arch" packages "pool/$suite" > "$dir/Packages"
            gzip -9kn "$dir/Packages"
        done
        apt-ftparchive \
            -o APT::FTPArchive::Release::Origin=Perch \
            -o APT::FTPArchive::Release::Label=Perch \
            -o APT::FTPArchive::Release::Suite="$suite" \
            -o APT::FTPArchive::Release::Codename="$suite" \
            -o APT::FTPArchive::Release::Architectures="${architectures[*]}" \
            -o APT::FTPArchive::Release::Components=main \
            release "dists/$suite" > "dists/$suite/Release"
        sign --clearsign --output "dists/$suite/InRelease" "dists/$suite/Release"
        sign --armor --detach-sign --output "dists/$suite/Release.gpg" "dists/$suite/Release"
    done
)

echo "== RPM"
for r in "${newest_first[@]}"; do
    for rpm in "$r"/*.x86_64.rpm "$r"/*.aarch64.rpm; do
        [ -e "$rpm" ] || continue
        os=$(basename "$rpm" | sed -E 's/.*-[0-9]+\.([a-z]+[0-9]*)\.(x86_64|aarch64)\.rpm$/\1/')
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

echo "== Arch"
mkdir -p "$out/arch/x86_64"
for r in "${newest_first[@]}"; do
    for pkg in "$r"/*.pkg.tar.zst; do
        [ -e "$pkg" ] || continue
        cp "$pkg" "$pkg.sig" "$out/arch/x86_64/"
    done
done
if ls "$out"/arch/x86_64/*.pkg.tar.zst >/dev/null 2>&1; then
    (
        cd "$out/arch/x86_64"
        mapfile -t oldest_first < <(ls -1 ./*.pkg.tar.zst | sort -V)
        repo-add --quiet perch.db.tar.gz "${oldest_first[@]}"
        replace_symlink_that_pages_would_not_serve() { rm -f "$1"; cp "$1.tar.gz" "$1"; }
        for f in perch.db perch.files; do replace_symlink_that_pages_would_not_serve "$f"; done
        for f in perch.db perch.db.tar.gz perch.files perch.files.tar.gz; do
            sign --detach-sign --output "$f.sig" "$f"
        done
    )
fi

echo "== Flatpak"
newest=${newest_first[0]}
bundles=("$newest"/dev.johnmerchant.Perch*.flatpak)
if [ -e "${bundles[0]}" ]; then
    repo=$out/flatpak/repo
    mkdir -p "$repo"
    ostree init --mode=archive-z2 --repo="$repo"
    for bundle in "${bundles[@]}"; do
        flatpak build-import-bundle --gpg-sign="$fpr" --gpg-homedir="$GNUPGHOME" "$repo" "$bundle"
    done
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

echo "== How to use them"
newest_tag=$(basename "$newest")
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
<a href="perch-release-key.asc">Perch's release key</a> (<code>$fpr</code>).
The Flatpak, APT and RPM repositories are for x86_64 and ARM64 (aarch64); Arch Linux is x86_64 only.</p>

<h2>Nix and NixOS</h2>
<p>Perch has a Nix flake for x86_64 and aarch64 Linux. Try it without installing:</p>
<pre><code>nix run github:johnmerchant/perch</code></pre>
<p>Install it into your profile:</p>
<pre><code>nix profile install github:johnmerchant/perch</code></pre>
<p>On NixOS or with home-manager, add the flake input and install the package:</p>
<pre><code>{
  inputs.perch.url = "github:johnmerchant/perch";

  outputs = { self, nixpkgs, perch, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [{
        services.desktopManager.plasma6.enable = true;
        environment.systemPackages = [ perch.packages.x86_64-linux.perch ];
      }];
    };
  };
}</code></pre>
<p>With home-manager, put <code>perch.packages.x86_64-linux.perch</code> in <code>home.packages</code> instead.
Use <code>aarch64-linux</code> on ARM, and append a release tag such as <code>/$newest_tag</code> to pin one.</p>

<h2>Flatpak</h2>
<p>For x86_64 and ARM64.</p>
<pre><code>flatpak install $url/flatpak/dev.johnmerchant.Perch.flatpakref</code></pre>
<p>Or add the repository: <code>flatpak remote-add perch $url/flatpak/perch.flatpakrepo</code>.
Its runtime comes from Flathub.</p>
<p>A Flatpak can't add to the Plasma desktop itself. For the tray applet, widget and wallpaper, copy them out of it,
then log out and in. Do it again after an update that changes them:</p>
<pre><code>mkdir -p ~/.local/share
cp -r "\$(flatpak info --show-location dev.johnmerchant.Perch)/files/share/plasma" ~/.local/share/</code></pre>
<p>Plasma uses these copies instead of any other package's. If you later install Perch another way, delete them,
then log out and in:</p>
<pre><code>rm -rf ~/.local/share/plasma/plasmoids/dev.johnmerchant.perch.{tray,cameras} \\
  ~/.local/share/plasma/wallpapers/dev.johnmerchant.perch.wallpaper</code></pre>

<h2>Debian and Ubuntu</h2>
<p>For x86_64 (amd64) and ARM64.</p>
<pre><code>curl -fsSL $url/perch-release-key.asc | sudo gpg --dearmor -o /usr/share/keyrings/perch.gpg
echo "deb [signed-by=/usr/share/keyrings/perch.gpg] $url/apt SUITE main" | sudo tee /etc/apt/sources.list.d/perch.list
sudo apt update &amp;&amp; sudo apt install perch</code></pre>
<p>SUITE is one of: $(echo $suites | sed 's/ /, /g').</p>

<h2>Fedora</h2>
<p>For x86_64 and ARM64 (aarch64).</p>
<pre><code>sudo dnf config-manager addrepo --from-repofile=$url/rpm/perch-fc44.repo
sudo dnf install perch</code></pre>
<p>Use <code>fc45</code> on Fedora 45.</p>

<h2>AlmaLinux, Rocky Linux and RHEL 10</h2>
<p>For x86_64 and ARM64 (aarch64).</p>
<pre><code>sudo dnf install epel-release   # on RHEL: the EPEL release RPM from Fedora
sudo dnf config-manager --add-repo $url/rpm/perch-el10.repo
sudo dnf install perch</code></pre>

<h2>openSUSE</h2>
<p>For x86_64 and ARM64 (aarch64).</p>
<pre><code>sudo zypper addrepo $url/rpm/perch-tw.repo
sudo zypper install perch</code></pre>
<p>Use <code>lp160</code> or <code>lp161</code> on Leap 16.0 or 16.1.</p>

<h2>Arch Linux</h2>
<p>For x86_64 only.</p>
<pre><code>curl -fsSL $url/perch-release-key.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key $fpr
printf '[perch]\nServer = $url/arch/\$arch\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Sy perch</code></pre>

<h2>FreeBSD</h2>
<p>There is no package repository for FreeBSD yet, but Perch builds on FreeBSD 14 and 15 (tested on x86_64). As root:</p>
<pre><code>pkg install git
git clone --branch $newest_tag https://github.com/johnmerchant/perch
cd perch
sh packaging/freebsd/build.sh</code></pre>
<p>This installs what Perch needs with <code>pkg</code>, builds and tests it, then installs it as a package, which is also left in
<code>dist</code>. To update, build a newer release the same way. Gamepads do not work on FreeBSD yet.</p>
</body></html>
EOF
echo "Repositories in $out"
