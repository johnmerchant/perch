# Perch

[![CI](https://github.com/johnmerchant/perch/actions/workflows/ci.yml/badge.svg)](https://github.com/johnmerchant/perch/actions/workflows/ci.yml)
[![Security](https://github.com/johnmerchant/perch/actions/workflows/security.yml/badge.svg)](https://github.com/johnmerchant/perch/actions/workflows/security.yml)
[![Release](https://img.shields.io/github/v/release/johnmerchant/perch)](https://github.com/johnmerchant/perch/releases/latest)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](https://github.com/johnmerchant/perch/blob/main/LICENSE)

A native desktop client for the [Frigate](https://frigate.video) NVR, built
with Qt 6, Kirigami and Rust ([cxx-qt](https://github.com/KDAB/cxx-qt)), so it
looks and behaves like any other KDE Plasma app:
[Breeze](https://invent.kde.org/plasma/breeze) styling, a
[Kirigami](https://invent.kde.org/frameworks/kirigami) sidebar,
[KWallet](https://invent.kde.org/frameworks/kwallet) for the password,
[KNotifications](https://invent.kde.org/frameworks/knotifications) for alerts,
and a [Plasma system tray](https://invent.kde.org/plasma/plasma-workspace)
icon.

![The live grid: three cameras showing test patterns](docs/screenshots/live.png)

<p>
<img src="docs/screenshots/review.png" alt="Review: a grid of alerts to go through" width="49%">
<img src="docs/screenshots/camera.png" alt="A camera with its switches and PTZ controls" width="49%">
<img src="docs/screenshots/history.png" alt="History: every camera on one timeline" width="49%">
<img src="docs/screenshots/ask.png" alt="Ask: Frigate's AI answering a question" width="49%">
</p>

The screenshots show test patterns from Perch's mock Frigate
(`tools/mock-frigate`), not real cameras.

## What it does

- **Live**: every camera in a grid, as snapshots or low-latency video, with
  zoom, PTZ and pop-out windows.
- **Review and Explore**: alerts, detections and tracked objects, with
  filters, clips and Frigate's semantic search.
- **History**: every camera on one timeline, scrubbed and played together;
  motion search and exports.
- **People and Movement**: Frigate's face library, and the paths objects took.
- **Ask**: Frigate's AI chat, titles and summaries.
- **System**: the server's and each camera's health, storage and logs.
- **On the desktop**: a Plasma tray applet, widget and wallpaper, notifications with thumbnails,
  KDE's Share menu, and several servers with home and away addresses.

Most extras are off until you turn them on in Settings, which explains each.
Perch doesn't edit Frigate's configuration or manage its users.

## Installing

Add Perch's package repository to get updates with the rest of the system:
[www.johnmerchant.dev/perch](https://www.johnmerchant.dev/perch/) says how for
APT, dnf, zypper, pacman and Flatpak. The Flatpak's tray applet, widget and
wallpaper need one more command, given there.

Or download a package from the
[releases](https://github.com/johnmerchant/perch/releases). Each is signed with
`perch-release-key.asc`, fingerprint

    A9E4 314A 5C43 878D 32AF  EBDF C946 D2A0 DA75 CF44

Check a download with `gpg --verify SHA256SUMS.asc SHA256SUMS`, then
`sha256sum --check --ignore-missing SHA256SUMS`.

The Snap is not in the Snap Store. Install it with `--dangerous`, then run
`sudo snap connect perch:password-manager-service` so it can keep your
password; `perch:joystick` and `perch:audio-record` allow a gamepad and
two-way talk.

## Building

```sh
nix develop      # or `direnv allow`
cargo run
```

Perch must be built with the desktop's own Qt: on NixOS, make the flake's
`nixpkgs` follow the system's. Without Nix, the packages it needs are listed
in `packaging/`.

## Contributing

Logic goes in Rust and is tested; QML only shows it. The rules are checks, not
documents: there are no comments, no agent instructions and no Markdown but
this. Say it with a name, a type or a test, and put history in the commit.

```sh
git config core.hooksPath .githooks   # tools/check.sh before each commit
cargo test
tools/page-check.sh                   # every page, against a mock Frigate
```

To release, bump the version (`tools/versions-agree.sh` says where), describe
it in `data/metainfo`, merge, and push a `v` tag.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
