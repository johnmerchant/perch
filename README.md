# Perch

A native desktop client for the [Frigate](https://frigate.video) NVR, built
with Qt 6, Kirigami and Rust ([cxx-qt](https://github.com/KDAB/cxx-qt)), so it
looks and behaves like any other KDE Plasma app: Breeze styling, a sidebar,
KWallet for the password, KNotifications for alerts, and a system tray icon.

## What it does

- **Live**: every camera in a grid (snapshots or live video), and a camera
  view with low-latency live video from go2rtc, the camera's switches
  (detection, recording, snapshots, audio, alerts, detections), PTZ controls
  where the camera has them, and its recent activity.
- **Review**: alerts and detections by day, filtered by camera, with
  unreviewed counts; play an item, mark it reviewed (or not), save its clip,
  export it, or delete it.
- **Explore**: tracked objects by camera, object and time, or by description
  when Frigate has semantic search; snapshot, clip, details and AI
  descriptions; keep forever, set a sub-label, delete.
- **History**: a day's recordings on a timeline of motion and review items,
  playing straight through and jumping between events.
- **Exports**: start an export from History or a review item; play, save,
  rename and delete exports.
- **System**: version and updates, detectors, GPUs, per-camera rates,
  storage, service logs, and restarting Frigate.
- **Tray and notifications**: a tray icon that shows when alerts await
  review, with a popup of every camera's latest picture and recent alerts;
  desktop notifications with a thumbnail for new alerts (and, if wanted,
  detections), per camera, which open the item or mark it reviewed. They
  can be paused from the tray. Closing the window keeps Perch in the tray,
  and it can start with the session.

Logging in works against Frigate's authenticated port (8971) or a proxy in
front of it. The address and username are remembered; the password can be
kept in KWallet (or any Secret Service store), and Perch logs in again with
it when the session expires.

Not done: Frigate's configuration editor, face and license plate libraries,
user management, and two-way audio.

### Playback sources

Recorded video plays from Frigate's VOD (HLS) endpoints when they work, and
falls back to the MP4 clip endpoints otherwise. If seeking in History is slow
on your server, check that `/vod/` answers through your proxy.

## Building

The Nix flake provides everything:

```sh
nix develop      # or `direnv allow`
cargo run
```

or `nix build` / `nix run`.

Qt loads the desktop's own plugins (the Plasma style and platform theme), so
Perch must be built against the same Qt as the desktop. On NixOS, make the
flake follow the system's nixpkgs:

```nix
inputs.perch.url = "github:johnmerchant/perch";
inputs.perch.inputs.nixpkgs.follows = "nixpkgs";
```

Without Nix you need Rust, Qt 6 (Base, Declarative, Multimedia, SVG),
Kirigami, Kirigami Addons, qqc2-desktop-style, KNotifications and
layer-shell-qt. cxx-qt finds Qt through `qmake`; set `QMAKE` if the right one
isn't first on `PATH`.

## Layout

- `src/session.rs`: the logged-in session: HTTP, downloads and websockets to
  Frigate, logging in again when the token expires.
- `src/events.rs`: Frigate's event websocket (reviews, camera state, stats).
- `src/proxy.rs`: a local HTTP server, private to the app, that streams
  recordings and go2rtc's live MSE video to Qt Multimedia.
- `src/client_object.rs`: the `FrigateClient` QML element, which runs all of
  the above off the Qt thread.
- `src/instance.rs`: one instance per user; launching again raises it.
- `cpp/`: the application setup, and a network access manager that adds the
  login token to the QML engine's requests for Frigate (and only Frigate).
- `qml/`: the Kirigami UI. `App.qml` holds the shared state; `Main.qml` the
  window, navigation, tray and notifications. Files stay in one directory:
  cxx-qt names compiled QML by file name.
- `data/`: desktop file, icons, and the KNotifications event file.

## Testing hooks

For screenshots and headless checks (for example under
`kwin_wayland --virtual`):

- `PERCH_PAGE` opens a page once connected: a section (`review[:detection]`,
  `explore`, `history`, `exports`, `system[:cameras|storage|logs]`,
  `settings`, `about`), `camera[:name]`, `history[:name]`, `playback`,
  `event`, `popup` (the tray popup), `datepicker`, `export`, `fullscreen`,
  `livevideo`, `signout`, or `notify` (sends the latest alert as a
  notification). `livevideo` and `signout` change saved settings, so run
  them with a scratch `XDG_CONFIG_HOME`.
- `PERCH_SCREENSHOT=file.png` saves the window after
  `PERCH_SCREENSHOT_DELAY` milliseconds and quits; other open windows go
  beside it as `file-1.png` and so on.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
