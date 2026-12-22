# Perch

A native desktop client for the [Frigate](https://frigate.video) NVR, built
with Qt 6, Kirigami and Rust ([cxx-qt](https://github.com/KDAB/cxx-qt)), so it
looks and behaves like any other KDE Plasma app: Breeze styling, a sidebar,
KWallet for the password, KNotifications for alerts, and a system tray icon.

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

[docs/features.md](docs/features.md) has the details. Perch doesn't edit
Frigate's configuration or manage its users.

## Installing

Add Perch's package repository to get updates with the rest of the system:
[www.johnmerchant.dev/perch](https://www.johnmerchant.dev/perch/) says how for
APT, dnf, zypper, pacman and Flatpak.

Or download a package from the
[releases](https://github.com/johnmerchant/perch/releases). Each is signed with
`perch-release-key.asc`, fingerprint

    A9E4 314A 5C43 878D 32AF  EBDF C946 D2A0 DA75 CF44

See [docs/packaging.md](docs/packaging.md) for checking signatures and for the
Snap.

## Building

```sh
nix develop      # or `direnv allow`
cargo run
```

[docs/development.md](docs/development.md) covers NixOS, building without Nix,
the code's layout, and testing against a mock Frigate.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
