# Packaging

Perch is built and packaged by GitHub Actions
([`.github/workflows/ci.yml`](../.github/workflows/ci.yml)). Every push and
pull request runs the checks and builds every package; a `v*` tag also
publishes them as a GitHub release.

- [What Perch needs](#what-perch-needs)
- [Distribution support](#distribution-support)
- [How each package is built](#how-each-package-is-built)
- [Signing](#signing)
- [Cutting a release](#cutting-a-release)
- [Submitting to Flathub and the AUR](#submitting-to-flathub-and-the-aur)

## What Perch needs

| | Minimum | Why |
|---|---|---|
| Rust | 1.88 | The oldest that builds every crate in `Cargo.lock` (`time`, `cookie_store`, the ICU crates and `cxx-gen` declare `rust-version = 1.88`). Perch's own code needs 1.82 (`Option::is_none_or`). |
| Qt | 6.5 | `import QtCore` for `Settings` (App.qml). Kirigami and Kirigami Addons ask for 6.5 as well. cxx-qt-lib 0.10 builds with any Qt 6. |
| KDE Frameworks | 6.5 | Kirigami Addons 1.6 requires it; `Kirigami.Units.cornerRadius` needs 6.2. |
| Kirigami Addons | 1.6 | `FormCard.FormPlaceholderMessageDelegate` first shipped in 1.6.0. `FormCardDialog` needs 1.1; `DateAndTime.DatePopup` has existed since 0.2. |

The Qt and KDE floors come from reading the code's imports and the upstream
history of each type it uses. They hold at the type level only: every package
build runs `packaging/smoke-test.sh`, which checks that each type resolves
and that the app starts. Start-up only reaches the connect page, though, so
the properties used on later pages aren't checked against old versions.
The oldest stack built and started is Debian 13 (Qt 6.8, KF 6.13, Kirigami
Addons 1.7).

**Build tools:** a C++17 compiler, `pkg-config`, the D-Bus and OpenSSL
headers (`libdbus-1-dev libssl-dev` / `dbus-devel openssl-devel`), and
**`lld`**. cxx-qt links with lld, gold or mold if it finds one. GNU `ld.bfd`
fails with `DSO missing from command line` for `libQt6Network`, so every
package lists `lld`.

**System libraries, linked dynamically:** where a distribution ships a
library Perch needs, Perch links the distribution's copy rather than
building one in, so its security updates reach Perch. Qt and KDE Frameworks,
OpenSSL (all TLS: HTTPS, the WebSocket and the secret store's encryption,
through `native-tls` and keyring's `crypto-openssl`) and libdbus. Only
Rust crates are compiled in, since Rust has no stable ABI to link against.

**Qt modules (linked):** Core, Gui, Qml, Quick, QuickControls2, Network,
Widgets, Multimedia and Svg, with their `.prl` files. cxx-qt finds Qt by
running `qmake`. Set `QMAKE` to the Qt 6 one (`qmake6`, or
`/usr/lib/qt6/bin/qmake`) when it isn't first on `PATH`; every build script
here sets it.

**Loaded at run time:** none of these are linked, so each package has to
depend on them by name:

- Kirigami
- Kirigami Addons (`formcard`, `dateandtime`)
- qqc2-desktop-style (`org.kde.desktop`)
- KNotifications' QML module (`org.kde.notification`)
- `Qt.labs.platform` (the tray icon)
- QtMultimedia with its FFmpeg backend
- the Qt image formats plugins (webp thumbnails)
- the Qt SVG plugins

## Distribution support

Versions as of December 2026.

| Distribution | Qt | KF | Kirigami Addons | Package |
|---|---|---|---|---|
| Ubuntu 26.10 | 6.11.2 | 6.29 | 1.13.1 | `.deb` |
| Ubuntu 26.04 LTS | 6.10.2 | 6.24 | 1.11.0 | `.deb` |
| Ubuntu 24.04 LTS | 6.4.2 | — | — | **Flatpak only** |
| Debian testing | newest | newest | newest | `.deb` (`debiantesting`) |
| Debian 13 (trixie, stable) | 6.8.2 | 6.13 | 1.7.0 | `.deb` |
| Debian 12 (bookworm, LTS) | 6.4.2 | — | — | **Flatpak only** |
| Fedora 45 | 6.12.1 | 6.33 | 1.16.1 | `.rpm` |
| Fedora 44 | 6.11.3 | 6.33 | 1.16.1 | `.rpm` |
| openSUSE Tumbleweed | 6.12.1 | 6.33 | 1.16.2 | `.rpm` |
| openSUSE Leap 16.1 | 6.11.0 | 6.25 | 1.12.0 | `.rpm` |
| openSUSE Leap 16.0 | 6.9.1 | 6.16 | 1.9.0 | `.rpm` |
| AlmaLinux, Rocky, RHEL 10 (with EPEL) | 6.10.1 | 6.30 | 1.13.1 | `.rpm` (`.el10`) |
| Arch Linux | 6.12.1 | 6.33 | 1.16.2 | `.pkg.tar.zst`, AUR `PKGBUILD` |
| Any distribution with snapd | KDE neon SDK | | | Snap (`core24`, `kde-neon-6`) |
| Any distribution with Flatpak | 6.11.3 | 6.32 | 1.16.2 | Flatpak (KDE runtime 6.11) |

**Gaps:**

- **Ubuntu 24.04 and Debian 12** ship Qt 6.4 and no KDE Frameworks 6 at all.
  They have Kirigami 2 for Qt 5 only, and Kirigami Addons 0.11 and 0.7. The
  QML modules Perch imports don't exist there, and Qt 6.4 is older than the
  6.5 floor. Use the Flatpak.
- **Debian 13** packages Rust 1.85, older than the 1.88 the lock needs.
  **Ubuntu 26.04** ships 1.93, which is fine. The build scripts use the
  distribution's Rust when it is new enough and otherwise install a stable
  toolchain with rustup. Rust is only needed to build: the package depends on
  nothing from it.
- **Fedora's FFmpeg** (`ffmpeg-free`) leaves out patent-encumbered codecs.
  H.264 decoding goes through Cisco's openh264, which Fedora installs, and
  HEVC isn't available at all. A camera that records HEVC needs RPM Fusion's
  `ffmpeg-libs`, or the Flatpak, whose freedesktop runtime has a
  `codecs-extra` extension. Fedora's Mesa also leaves H.264 and HEVC out of
  hardware decoding; RPM Fusion's `mesa-va-drivers-freeworld` puts them
  back. openSUSE's own FFmpeg and Mesa leave out the same codecs; Packman's
  have them. Perch asks Qt which codecs it can decode, offers go2rtc only
  those, and says what to install when a camera needs one that's missing
  (in its live view and in Settings). Video playback on Fedora wasn't
  tested.
- **Enterprise Linux 10** gets KDE Frameworks from EPEL and Qt's private
  headers from CRB; the build script turns both on, and users need EPEL
  enabled to install.
- **Debian testing** moves under the package, so its `.deb` is rebuilt with
  each release and may need a new release when testing changes a library.
- **The Snap** is built and smoke-tested in CI and attached to releases, but
  isn't on the Snap Store yet (see Cutting a release), so it doesn't update
  itself.
- **No AppImage.** Built from Nix, it has to carry Mesa and LLVM (over
  800 MB); built the usual way, it needs an old distribution with KDE
  Frameworks 6, which doesn't exist. The Flatpak covers the same ground.
- Packages are built for **x86_64** only. The scripts work on aarch64, but CI
  doesn't run there.

## How each package is built

Every package installs its files with one shared script,
[`packaging/install.sh`](../packaging/install.sh) `DESTDIR PREFIX [BINARY]`:

- `bin/perch`
- the desktop file
- the KNotifications event file
- the AppStream metainfo
- every icon under `data/icons/`
- the KRunner source, `share/krunner/dbusplugins/dev.johnmerchant.Perch.desktop`
- the licence
- the Plasma tray applet (`plasmoid/package/`), desktop widget
  (`plasmoid/cameras/`) and wallpaper (`plasmoid/wallpaper/`), each with the QML they share (`plasmoid/shared/`),
  to `share/plasma/plasmoids/dev.johnmerchant.perch.tray/` and
  `.../dev.johnmerchant.perch.cameras/`, and
  `share/plasma/wallpapers/dev.johnmerchant.perch.wallpaper/`

To add or move an installed file, change `install.sh` only. The RPM spec's
`%files` list is the one exception: it names the files and must be kept in
step with `install.sh`.

The build scripts run as root in a fresh container of the target
distribution. Each one installs its own build dependencies and writes to
`dist/`. To build locally, run the same commands as CI:

```sh
podman run --rm -v "$PWD:/src" -w /src debian:trixie packaging/deb/build.sh
podman run --rm -v "$PWD:/src" -w /src fedora:45 packaging/rpm/build.sh
podman run --rm -v "$PWD:/src" -w /src opensuse/tumbleweed packaging/rpm/build.sh
podman run --rm -v "$PWD:/src" -w /src archlinux packaging/arch/build.sh
```

### Debian and Ubuntu: `packaging/deb/build.sh`

1. Builds with cargo.
2. Stages the files with `install.sh`.
3. Writes the control file: library dependencies from `dpkg-shlibdeps`, plus a
   fixed list of the QML module packages.
4. Packs the result with `dpkg-deb`.

The version carries the distribution (`0.1.0-1~ubuntu26.04`), so one release
holds a `.deb` for each distribution without name clashes. There's no
`debian/` directory: the package is a binary-only `.deb`, not one meant for
the Debian archive.

### Fedora and openSUSE: `packaging/rpm/perch.spec`

- One spec covers both, using `%if 0%{?suse_version}` for the package names.
- `build.sh` installs the `BuildRequires`, makes the source tarball from the
  working tree, and runs `rpmbuild`.
- Fedora's RPMs carry its `.fcNN` tag. openSUSE's carry `.tw` or `.lp161`, so
  Tumbleweed and Leap builds don't clash.
- `%check` validates the desktop file and the metainfo.
- Cargo downloads crates during `%build`, so this spec needs network access.
  It won't build as-is in Koji, OBS or mock, which build offline. Those would
  need the crates vendored into a second source tarball.

### Arch: `packaging/arch/PKGBUILD`

This is the AUR `PKGBUILD`, following the Arch Rust package guidelines. In CI,
`build.sh` builds it against the working tree: it hands makepkg the tree as
the source tarball. On a tag, `aur.sh` writes a copy with `pkgver` and the
checksum of GitHub's tarball for that tag, plus its `.SRCINFO`. Both are
release assets.

### Flatpak: `packaging/flatpak/dev.johnmerchant.Perch.yml`

- App id `dev.johnmerchant.Perch`, on the KDE runtime 6.11 (`org.kde.Platform`),
  built with the `rust-stable` SDK extension. The SDK has only `ld.bfd`, so the
  `llvm22` extension supplies `lld`; its qmake is `/usr/bin/qmake`.
- The runtime already has Kirigami, Kirigami Addons, qqc2-desktop-style,
  KNotifications, the webp plugin and Qt Multimedia's FFmpeg backend. Perch
  is the only module.
- [`cargo-sources.json`](../packaging/flatpak/cargo-sources.json) lists every
  crate in `Cargo.lock`, so cargo builds offline. Regenerate it with
  `packaging/flatpak/update-cargo-sources.sh` whenever `Cargo.lock` changes.
  CI fails while the two differ.
- The manifest sets the desktop file's icon to `dev.johnmerchant.Perch`, because
  Flatpak only exports icons named after the app.

The sandbox permissions:

| Permission | For |
|---|---|
| `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc`, `--device=dri` | the window and GPU video decoding |
| `--share=network` | Frigate; also the single-instance socket (below) |
| `--device=input` | a gamepad, to move PTZ cameras (below) |
| `--socket=pulseaudio` | camera audio; also the microphone, for two-way talk (below) |
| `--talk-name=org.freedesktop.secrets` | the password, in KWallet or any Secret Service store |
| `--talk-name=org.freedesktop.Notifications` | alerts |
| `--talk-name=org.kde.StatusNotifierWatcher` | the tray icon |
| `--filesystem=xdg-download` | saving clips and exports |

The task manager needs no permission. The number on the icon is a broadcast
signal, which the sandbox lets out. The media player's name,
`org.mpris.MediaPlayer2.dev.johnmerchant.Perch`, is one Flatpak lets every
app own that is named after it.

**Gamepads:** Perch reads the kernel's joystick devices, `/dev/input/js*`,
and only while a PTZ camera's page is in front and the setting is on. No
package needs a udev rule or a group: systemd's `70-uaccess.rules` lets the
user at the screen read joysticks, and no other input device.
`--device=input` (Flatpak 1.15.6 or later) shows the sandbox all of
`/dev/input`, but those same permissions still apply, so keyboards and mice
stay unreadable. The kernel's `joydev` module, which makes the devices, loads
by itself when a gamepad is plugged in.

**Microphone:** Flatpak has no permission for playing sound alone:
`--socket=pulseaudio`, which camera audio needs, also lets an app record.
Perch opens the microphone only for two-way talk, which is off until turned on
in Settings, and only while the talk button is held and the camera is
connected.

**KRunner:** Flatpak exports `share/krunner/dbusplugins`, and lets an app own
bus names below its id, so `dev.johnmerchant.Perch.KRunner` needs no
permission.

**Single instance:** `src/instance.rs` binds an abstract Unix socket,
`dev.johnmerchant.Perch-<uid>`. Abstract sockets belong to the network namespace,
and `--share=network` keeps the sandbox in the host's. Every copy of Perch,
sandboxed or not, therefore sees the same socket: a second launch raises the
first, as it does outside Flatpak. Without `--share=network`, each sandbox
would get its own namespace and its own socket.

To build it locally, in the same image CI uses:

```sh
podman run --rm --privileged -v "$PWD:/src" -w /src \
  ghcr.io/flathub-infra/flatpak-github-actions:kde-6.11 sh -c '
    flatpak-builder --disable-rofiles-fuse --install-deps-from=flathub \
      --force-clean --repo=/tmp/repo /tmp/build packaging/flatpak/dev.johnmerchant.Perch.yml &&
    flatpak build-bundle /tmp/repo dist/dev.johnmerchant.Perch.flatpak dev.johnmerchant.Perch \
      --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo'
```

With flatpak-builder on the host:

```sh
flatpak-builder --user --install --install-deps-from=flathub --force-clean \
  build-dir packaging/flatpak/dev.johnmerchant.Perch.yml
```

Install a bundle with `flatpak install --user dev.johnmerchant.Perch.flatpak`; it
fetches the KDE runtime from Flathub.

### Snap: `snap/snapcraft.yaml`

- `core24`, strict confinement, with the `kde-neon-6` extension: Qt, KDE
  Frameworks, Kirigami Addons, qqc2-desktop-style and Qt Multimedia come from
  the `kf6-core24` content snap at run time, and from the
  `kde-qt6-core24-sdk` and `kf6-core24-sdk` snaps at build time. Perch is the
  only part. Rust comes from rustup, as the archive's is too old.
- Qt Multimedia's FFmpeg backend in `kf6-core24` needs FFmpeg 7's
  libraries, which the runtime leaves out: they come from the `ffmpeg-2404`
  content snap (plug `ffmpeg-2404`, on `LD_LIBRARY_PATH`). Without them Qt
  quietly falls back to GStreamer, so the CI smoke test checks that FFmpeg's
  backend is the one loaded.
- The SDK's Qt binaries find their libraries only through
  `LD_LIBRARY_PATH`, but cxx-qt runs qmake, moc, rcc, qmlcachegen and
  qmltyperegistrar with an empty environment. The build gives cxx-qt a qmake
  wrapper that keeps the variable, and that answers the tool-directory
  queries (`QT_HOST_LIBEXECS` and the rest) with a directory of wrappers
  that keep it too.
- Plugs: `network` (Frigate), `home` (saving clips and exports),
  `password-manager-service` (the password, in KWallet or any Secret Service
  store); the extension adds the desktop, Wayland, X11, OpenGL and audio
  ones. `password-manager-service` isn't connected automatically: run
  `sudo snap connect perch:password-manager-service` once, or Perch can't
  keep the password. Nor are `joystick` (moving PTZ cameras with a gamepad)
  and `audio-record` (the microphone, for two-way talk):
  `sudo snap connect perch:joystick`, `sudo snap connect perch:audio-record`.
- Slot: `mpris`, to be a media player (`org.mpris.MediaPlayer2.perch`) while
  a recording is open. The number on the task manager's icon goes through
  the extension's `unity7` plug.
- **Single instance:** strict confinement only allows abstract sockets named
  under the snap, so in a snap `src/instance.rs` binds
  `snap.perch.perch-<uid>` instead. A snap and an unconfined Perch don't see
  each other's socket.

- **No KRunner results:** a strictly confined snap can neither install a
  KRunner source nor own a name on the session bus without the store's
  leave, so that setting is hidden in the Snap.

CI builds it with `snapcore/action-build`, installs it on the runner with
`snap install --dangerous`, and runs the smoke test against `/snap/bin/perch`
(the type check uses the runtime's own `qml` tool, inside the snap). A snap
starts in a scope of the user's systemd, so the test uses the runner user's
session bus (`SMOKE_DBUS=session`) rather than a private one.

To build it locally: `snapcraft pack` (it builds in an LXD or Multipass VM).
Install the result with `sudo snap install --dangerous perch_*.snap`, and
`sudo snap install` any of `kf6-core24`, `ffmpeg-2404`, `mesa-2404` and
`gtk-common-themes` that `snap connections perch` shows unconnected.

### The smoke test

At the end, each package build script:

1. Installs the package it just built, as a user would, so a wrong dependency
   name fails the build.
2. Runs [`packaging/smoke-test.sh`](../packaging/smoke-test.sh), without a
   display or a Frigate server.

The smoke test does two things:

1. With Qt's `qml` tool, it compiles every Kirigami, Kirigami Addons,
   notification, tray, multimedia and dialog type the UI uses, against the
   distribution's versions.
2. It starts Perch offscreen and waits for the screenshot hook to save the
   window.

Set `PERCH_SMOKE_TEST=0` to skip both.

### The other CI jobs

- **check:** `cargo fmt --check`, `cargo clippy -- -D warnings` and
  `cargo test`, all in the flake's dev shell.
- **nix:** `nix build`.
- **cargo-sources:** checks that the Flatpak's crate list matches `Cargo.lock`.

## Signing

Every release asset is signed twice:

- **Sigstore build provenance.** The release job attests each package and
  `SHA256SUMS` with `actions/attest-build-provenance`. This needs no key.
  Anyone can check that a file was built by this repository's workflow from
  the tagged commit:

  ```sh
  gh attestation verify perch_0.2.0-1~debian13_amd64.deb --repo johnmerchant/perch
  ```

- **The OpenPGP release key**, by
  [`packaging/sign.sh`](../packaging/sign.sh):
  - RPMs carry an embedded signature.
  - Arch packages get a detached `.sig`, as pacman expects.
  - Every file gets a detached `.asc`, including `SHA256SUMS`.
  - The public key is published with each release as `perch-release-key.asc`.
  - The script verifies every signature before the release is created.
  - If the key isn't configured, the release job fails rather than publish
    unsigned packages.

### Setting up the release key (once)

1. Make a signing-only key and keep the secret key safe offline:

   ```sh
   gpg --quick-gen-key "Perch release signing <john@johnmerchant.dev>" ed25519 sign 3y
   gpg --armor --export-secret-keys <fingerprint> > perch-release-secret.asc
   ```

2. Store it in the repository's Actions secrets:

   ```sh
   gh secret set PERCH_SIGNING_KEY < perch-release-secret.asc
   gh secret set PERCH_SIGNING_PASSPHRASE    # leave unset if the key has none
   ```

3. Delete the exported file, and publish the fingerprint somewhere users can
   check it, such as the README.

Better still, put the secrets on a protected `release` environment that only
`v*` tags may use, and add `environment: release` to the release job.

### Verifying a download

```sh
gpg --import perch-release-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS && sha256sum --check --ignore-missing SHA256SUMS
sudo rpm --import perch-release-key.asc && rpm --checksig perch-0.2.0-1.fc45.x86_64.rpm
pacman-key --add perch-release-key.asc   # then pacman -U checks the .sig
```

## Cutting a release

1. Bump `version` in `Cargo.toml`, and run `cargo update -p perch` so
   `Cargo.lock` follows.
2. Run `packaging/flatpak/update-cargo-sources.sh`. It doesn't change unless
   the dependencies changed, but CI checks it.
3. In `data/metainfo/dev.johnmerchant.Perch.metainfo.xml`, add a `<release>` with the
   version, the date and a short description.
4. Add an entry to the `%changelog` in `packaging/rpm/perch.spec`.
5. Merge to `main` and wait for CI to pass.
6. Tag and push:

   ```sh
   git tag -a v0.2.0 -m "Perch 0.2.0"
   git push origin v0.2.0
   ```

On the tag, CI builds everything again. A final job checks that the tag
matches `Cargo.toml`, then creates the release with generated notes. The
release assets are:

- every `.deb`, `.rpm` and `.pkg.tar.zst`
- `dev.johnmerchant.Perch.flatpak`
- `perch_<version>_amd64.snap`
- the AUR `PKGBUILD` and `SRCINFO`
- the Flatpak manifest and `cargo-sources.json`
- `SHA256SUMS`
- the signatures (`.asc`, `.sig`) and `perch-release-key.asc`

Each package also gets a provenance attestation on GitHub; see
[Signing](#signing).

The Snap goes on the release but not on the Snap Store. Publishing it there
needs the owner to set up, once: a Snapcraft account that registers the name
`perch` (`snapcraft register perch`), and that account's credentials
(`snapcraft export-login`) as a repository secret, for a publishing step
(`snapcore/action-publish`) after the release job. Until then nothing is
published.

If a build fails, fix it, delete the tag (`git push --delete origin v0.2.0`),
and tag again.

## Package repositories

After the release, the `repos` job (`.github/workflows/repos.yml`) rebuilds
Perch's package repositories and publishes them on GitHub Pages, at
<https://www.johnmerchant.dev/perch/>. [`packaging/repos.sh`](../packaging/repos.sh)
builds them from the last five releases' packages:

- `apt/`: a suite per distribution (`debian13`, `ubuntu26.04`, ...), with a
  signed `InRelease`.
- `rpm/<os>/`: a dnf or zypper repository per distribution, with signed
  `repomd.xml`, and `rpm/perch-<os>.repo` to add it. The RPMs keep their own
  signatures.
- `arch/x86_64/`: the pacman repository `perch`, database signed.
- `flatpak/`: an OSTree repository with the newest release only, signed,
  with `perch.flatpakrepo` and `dev.johnmerchant.Perch.flatpakref`. Its
  runtime comes from Flathub.
- `index.html`, which says how to add each.

Everything is signed with the release key. To rebuild them without a
release, run the workflow by hand (`gh workflow run repos.yml`). To try the
script locally, sign with a throwaway key:

```sh
PERCH_SIGNING_KEY="$(cat test-key.asc)" PERCH_SIGNING_PASSPHRASE=... \
  nix shell nixpkgs#apt nixpkgs#createrepo_c nixpkgs#pacman nixpkgs#flatpak \
    nixpkgs#ostree nixpkgs#gnupg --command \
  packaging/repos.sh site http://127.0.0.1:8099 release-dir/
```

## Submitting to Flathub and the AUR

**Flathub** ([requirements](https://docs.flathub.org/docs/for-app-authors/requirements)):

- Its generative AI policy says manifests "must not contain AI-generated or
  AI-assisted content", and AI tools "must not open or automate Flathub
  submission pull requests, or generate their commit messages,
  descriptions, review comments, or replies". AI-generated code in the app
  must be disclosed. The manifest here was written with AI help, so a
  submission needs a manifest written by hand, and a pull request opened
  by hand, against the `new-pr` branch of `flathub/flathub`.
- Flathub generally does not accept apps with little history of releases
  and use.
- The app id `dev.johnmerchant.Perch` is verified, after acceptance, by
  serving a token from the Flathub developer portal at
  `https://johnmerchant.dev/.well-known/org.flathub.VerifiedApps.txt`.
- The metainfo needs screenshots; a `type: dir` source is never accepted,
  only a git tag with its commit; `cargo-sources.json` goes in the
  submission.

**AUR:** it needs an AUR account with an SSH public key in its profile. Clone
`ssh://aur@aur.archlinux.org/perch.git` (an empty repository claims the
name), copy in the release's `PKGBUILD`, rename `SRCINFO` to `.SRCINFO`, and
commit and push both.

## Installing the Snap

The Snap isn't on the Snap Store yet. Install it from a release with
`sudo snap install --dangerous perch_*_amd64.snap`, then let it use the
desktop's secret store with `sudo snap connect perch:password-manager-service`.
It doesn't update itself.
