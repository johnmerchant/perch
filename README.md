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

- **Live**: every camera in a grid (snapshots or live video), or one of
  Frigate's camera groups; each tile shows whether the camera is streaming
  and its latest activity ("Person · 2 min ago"), kept current from
  Frigate's event socket. A red dot marks live video; a snapshot has a
  badge saying how often it is taken, and motion an amber badge. Drag tiles to arrange
  each group, make a panoramic camera wide (two columns), and pick the
  number of columns.
  A camera view with low-latency live video from go2rtc, digital zoom and
  pan (Ctrl and the wheel or a pinch, up to 8×; +, − and 0 on the
  keyboard), brightness, contrast and saturation kept per camera, the
  camera's switches (detection, recording, snapshots, audio, alerts,
  detections), PTZ controls where the camera has them, and its recent
  activity. Open any camera in a window of its own, as many as you like.
- **Review**: a grid of alerts and detections, filtered by camera, day,
  object and zone, with unreviewed counts; hover one for what happened; play an item, mark it reviewed (or not), save its clip,
  export it, or delete it.
- **Explore**: the latest tracked objects of each kind, then by camera, object, zone, recognised name,
  license plate and time, or only those kept forever; by description, or
  like another object ("Find Similar"), when Frigate has semantic search.
  Tiles show the time and any name or plate, and the score and how long it
  was followed when hovered, at a thumbnail size you choose. Snapshot, clip, details and AI descriptions;
  its path over the snapshot and its lifecycle (seen, entered a zone,
  stopped, left, with score and size), each step playing the clip from
  that moment; show it in History, copy its ID, keep it forever (or
  stop), set a sub-label, delete.
- **People**: when Frigate recognises faces, its face library: everyone it
  knows, with their face images and when and on which camera each was
  last seen; the faces it saw but could not name, to name (someone known,
  or someone new) or delete; add a picture from a file, rename, move an
  image to someone else, delete. Changes need a Frigate admin account;
  others see the library read-only or are told why not.
- **Movement**: where a camera's tracked objects went on a day, drawn as
  smooth paths over its latest picture in a colour per object (chosen in
  Settings). Pick objects by label and hours on a chart of the day's
  objects by hour; leave out ones that stayed put, like parked cars. Point
  at a path or a row to pick it out; click to play its clip.
- **History**: recordings on a timeline with a lane for every camera,
  zoomed from a whole day to minutes (1 h, 4 h, 8 h, 24 h, Ctrl+scroll or
  + and −) and scrolled across midnight into other days. Alerts and
  detections are cards with their thumbnails and objects (merged, with a
  count, where they crowd), over grey bars of motion; small, medium or
  large lanes; filters for alerts, detections and motion, with the
  window's counts. Hovering or dragging along a lane previews the recorded
  frame there, just above the controls, keeping the last frame until the
  next is in; letting go plays from it. Playback goes straight through
  at 0.5× to 8×, can skip quiet stretches, and jumps between events
  (Space, comma and full stop); one camera, or all of them side by side
  from the same moment.
- **Exports**: export any period of a camera (a day, from and to), after
  checking how much of it the recordings cover, or start one from History
  or a review item; play, save, rename and delete exports. With Frigate
  0.18 or later, group them into cases: create, rename and delete cases,
  file exports in one (or none), show one case or the unfiled exports, and
  save every export of a case into a folder.
- **Motion search** (Frigate 0.18 or later): on a camera, drag a box over
  the part of its picture to watch, pick a day and times, and Frigate
  searches the recordings for movement there. The moments it finds come in
  as it searches, each with the recording's picture at that moment, and
  play in History. Regions can be saved by name and reused; Settings lists
  them.
- **Ask**: when Frigate has a generative AI provider for chat, ask it about
  your cameras in plain language ("who came to the door this morning?"):
  answers stream in, with the tracked objects it found, and it can watch a
  camera for something and notify you when it sees it. Ask about any
  tracked object from its page.
- **Generative AI**: Frigate's AI titles, summaries and threat assessments
  on review items, in notifications and in the tray; summarize a day;
  regenerate or edit a tracked object's description.
- **Share**: send a clip, snapshot or export through KDE's Share menu
  (KDE Connect, email, Bluetooth, Nextcloud, Imgur, the clipboard and the
  rest) when KDE's Purpose framework is installed.
- **System**: an overview of the server at a glance (CPU and memory,
  detector inference speed, GPU use and temperature, free space, how many
  cameras are online) with charts of the last hours, which Perch records
  while it runs; each camera's health (online or offline, camera,
  detection and skipped frame rates, process CPU); recordings by camera;
  disks; version and updates, service logs, and restarting Frigate.
  Every figure follows Frigate's stats as it takes them (every 15 s),
  updated in place.
  Optional notifications when a camera has been offline for a minute (and
  when it is back) and when space for recordings runs low.
- **Tray and notifications**: on Plasma, a system tray applet with a
  symbolic icon that marks waiting alerts, and a popup of every camera's
  latest picture and the day's alerts (open one, or mark it reviewed).
  Elsewhere a plain tray icon with a menu. Desktop notifications with a
  thumbnail for new alerts (and, if wanted, detections), per camera, which
  open the item or mark it reviewed; they can be paused from the tray or
  the menu. Closing the window keeps Perch running, and it can start with
  the session.
- **Servers**: several Frigate servers, switched from the sidebar; each
  with a home and an away address, chosen by which answers, and optional
  HTTP headers for a proxy in front of it.
- **Main menu**: File, View, Go, Notifications, Settings and Help, as KDE
  apps have; Ctrl+M hides it behind a button in the sidebar. Live video in
  the camera grid is a lasting toggle (View, the Live page, or Settings).

Logging in works against Frigate's authenticated port (8971) or a proxy in
front of it. Perch keeps a list of servers, each with its address and
username, and switches between them from the foot of the sidebar or the
File menu; the cameras, notifications and tray follow the server in use.
A server can have a second address for when you're away from home (a VPN
or a reverse proxy): Perch uses the home address when it answers within a
few seconds and the away one otherwise, checks again when the network
changes or the connection drops, and shows which it is using. A server can
also have custom HTTP headers, such as a Cloudflare Access service token,
sent with every request, live video included. Passwords and header values
are kept in KWallet (or any Secret Service store), never in Perch's
settings, and Perch logs in again with the password when the session
expires.

Not done: Frigate's configuration editor, user management, and two-way
audio.

### Playback sources

Recorded video plays from Frigate's VOD (HLS) endpoints when they work, and
falls back to the MP4 clip endpoints otherwise. If seeking in History is slow
on your server, check that `/vod/` answers through your proxy.

## Installing

Each [release](https://github.com/johnmerchant/perch/releases) has packages
for Debian, Ubuntu, Fedora, openSUSE, Enterprise Linux 10 and Arch, a
Flatpak bundle and a Snap. Every
file is signed with the release key `perch-release-key.asc`, fingerprint

    A9E4 314A 5C43 878D 32AF  EBDF C946 D2A0 DA75 CF44

and carries GitHub build provenance (`gh attestation verify FILE --repo
johnmerchant/perch`). See [docs/packaging.md](docs/packaging.md#signing).

To get updates with the rest of the system, add Perch's package
repository instead: [www.johnmerchant.dev/perch](https://www.johnmerchant.dev/perch/)
says how for each (APT, dnf, zypper, pacman, and a Flatpak remote:
`flatpak install https://www.johnmerchant.dev/perch/flatpak/dev.johnmerchant.Perch.flatpakref`).
They are rebuilt from the newest releases after each one, signed with the
same key, by `packaging/repos.sh`.

The Snap isn't on the Snap Store yet. Install it from a release with
`sudo snap install --dangerous perch_*_amd64.snap`, then let it use the
desktop's secret store with `sudo snap connect perch:password-manager-service`.
It doesn't update itself.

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
Kirigami, Kirigami Addons, qqc2-desktop-style and KNotifications. Packages
for Debian, Ubuntu, Fedora, openSUSE, Arch and Flatpak are built by CI; see
[docs/packaging.md](docs/packaging.md). cxx-qt finds Qt through `qmake`; set `QMAKE` if the right one
isn't first on `PATH`.

## Layout

- `src/session.rs`: the logged-in session: HTTP, downloads and websockets to
  Frigate, logging in again when the token expires.
- `src/servers.rs`: the saved servers (`servers.json` beside the
  settings), which address to use, and custom headers.
- `src/events.rs`: Frigate's event websocket (reviews, camera state, stats),
  kept alive with pings and reconnected at once when it drops.
- `src/proxy.rs`: a local HTTP server, private to the app, that streams
  recordings and go2rtc's live MSE video to Qt Multimedia.
- `src/client_object.rs`: the `FrigateClient` QML element, which runs all of
  the above off the Qt thread.
- `src/live.rs` and `src/live_object.rs`: the Live grid (camera groups,
  the user's arrangement, each camera's latest activity and status) and a
  camera view's zoom, pan and picture adjustments.
- `src/instance.rs`: one instance per user; launching again raises it. The
  same socket answers the tray applet, for this user only.
- `src/health.rs`, `src/health_object.rs`: the server's health (load,
  cameras online, storage), its history for the System page's charts, and
  when to notify about it.
- `src/tray.rs`: what the applet shows (`perch --tray-status`) and its
  actions (`perch --tray <command>`).
- `src/native.rs`: the application setup, bound straight to Qt (the
  QApplication, the QML engine, the network watch, the screenshot hook).
  `src/theme_icon.h` is the one line of C++ cxx can't express. Images in
  QML load through the local proxy, which adds the login token, so the QML
  engine never sees it.
- `plasmoid/`: the Plasma tray applet. It runs in plasmashell and holds no
  session: it asks the app. Packages install it to
  `share/plasma/plasmoids/dev.johnmerchant.perch.tray` with the app's absolute path in
  place of `@PERCH@`.
- `qml/`: the Kirigami UI. `App.qml` holds the shared state; `Main.qml` the
  window, navigation, tray and notifications. Files stay in one directory:
  cxx-qt names compiled QML by file name. Logic belongs in Rust, not here:
  see [docs/qml.md](docs/qml.md), which CI enforces with `tools/qml-logic.sh`.
- `data/`: desktop file, icons, and the KNotifications event file; and
  `contributors.json`, who the About page credits, made from git by
  `tools/contributors.sh` (`--check` says whether it is up to date).
- `tools/mock-frigate/`: a stand-in Frigate (its API, event socket and
  go2rtc live video) over made-up cameras showing test patterns, for tests
  and screenshots. `tools/mock-frigate-media.sh` makes its video with ffmpeg.

## Testing against the mock Frigate

`tools/page-check.sh` (run by CI) opens every page against the mock and
fails on any QML warning, keeping a screenshot of each in
`target/page-check`:

```sh
nix develop -c bash -c 'cargo build && tools/page-check.sh'
```

It runs offscreen and beside your own Perch. Under `kwin_wayland --virtual`
with `QT_QPA_PLATFORM=wayland`, the video plays too, which is how the
screenshots above are made.

## Testing hooks

For screenshots and headless checks (for example under
`kwin_wayland --virtual`):

- `PERCH_PAGE` opens a page once connected: a section (`review[:detection]`,
  `explore`, `history`, `exports`, `system[:cameras|storage|logs]`,
  `people[:first|unknown]`, `settings`, `about`), `similar` (objects like
  the latest one), `camera[:name]`, `zoom[:steps]` (the first camera,
  zoomed in), `popout[:name]` (a camera's own window), `group:<name>` (a
  camera group in Live), `columns:<0-4>` (Live, then that many columns),
  `history[:name]`,
  `timeline[:small|medium|large]` (History an hour wide, previewing a
  frame), `movement[:name]`, `movementclip`, `eventclip`, `playback`,
  `event[:label]`, `popup` (the tray popup), `datepicker`, `export`,
  `exports:<case id>` (or `exports:unfiled`), `motionsearch` (or
  `motionsearch:run`, which searches at once), `fullscreen`,
  `livevideo`, `signout`, `servers` (the server menu), `addserver`, or
  `notify` (sends the latest alert as a notification). `livevideo`,
  `signout`, `group`, `columns` and `timeline` change saved settings, so run
  them with a scratch `XDG_CONFIG_HOME`.
- `PERCH_INSTANCE` names a separate copy, so a test can run beside the
  user's own Perch (one copy runs per user otherwise).
- `PERCH_SCREENSHOT=file.png` saves the window after
  `PERCH_SCREENSHOT_DELAY` milliseconds and quits; other open windows go
  beside it as `file-1.png` and so on.
- `PERCH_LOG` sets how much Perch says on standard error: `error`, `warn`,
  `info` (the default) or `debug`; `trace` adds the libraries' own.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
