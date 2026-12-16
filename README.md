# Perch

A native desktop client for the [Frigate](https://frigate.video) NVR, built
with Qt 6, Kirigami and Rust ([cxx-qt](https://github.com/KDAB/cxx-qt)), so it
looks and behaves like any other KDE Plasma app.

## Status

Early scaffold. What works:

- Connect to a Frigate server, logging in if it asks (Frigate's
  authenticated port, 8971, or a proxy in front of it). The address and
  username are remembered; the password can be kept in KWallet (or any
  Secret Service store), and perch logs in with it on startup.
- Camera grid with snapshots refreshed every few seconds.
- Camera view with a near-live picture (latest snapshot each second) and the
  camera's recent events; selecting an event with a clip downloads and plays it.

Next up:

- Real live video (go2rtc RTSP/MSE restream) instead of polled snapshots.
- Review items, event filtering (label, zone, date), and the timeline.
- Notifications for new detections through KNotifications.

## Building

The Nix flake provides everything:

```sh
nix develop      # or `direnv allow`
cargo run
```

or `nix build` / `nix run`.

Without Nix you need Rust, Qt 6 (Base, Declarative, Multimedia) and Kirigami 6.
cxx-qt finds Qt through `qmake`; set `QMAKE` if the right one isn't first on
`PATH`.

## Layout

- `src/frigate.rs`: blocking client for Frigate's HTTP API.
- `src/client_object.rs`: the `FrigateClient` QML element, which runs API calls
  on a background thread and updates its properties on the Qt thread.
- `src/qml_auth.rs`, `cpp/auth_nam.cpp`: a network access manager for the QML
  engine that adds the login token to requests for Frigate (and only Frigate),
  so camera images load.
- `qml/`: the Kirigami UI.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
