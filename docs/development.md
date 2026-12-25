# Working on Perch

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
[docs/packaging.md](packaging.md). cxx-qt finds Qt through `qmake`; set `QMAKE` if the right one
isn't first on `PATH`.

## Layout

- `src/session.rs`: the logged-in session: HTTP, downloads and websockets to
  Frigate, logging in again when the token expires.
- `src/servers.rs`: the saved servers (`servers.json` beside the
  settings), which address to use, and custom headers.
- `src/events.rs`: Frigate's event websocket (reviews, camera state, stats),
  kept alive with pings and reconnected at once when it drops.
- `src/gamepad.rs`, `src/gamepad_object.rs`: PTZ by gamepad, read from the
  kernel's joystick devices (`/dev/input/js*`) by a thread that lives only
  while a PTZ camera's page is in front.
- `src/talk.rs`, `src/talk_object.rs`, `src/microphone.rs`, `src/g711.rs`:
  two-way talk: a WebRTC sender (str0m) on a thread that lives only while
  the button is held, and the microphone (Qt Multimedia).
- `src/proxy.rs`: a local HTTP server, private to the app, that streams
  recordings and go2rtc's live MSE video to Qt Multimedia.
- `src/client_object.rs`: the `FrigateClient` QML element, which runs all of
  the above off the Qt thread.
- `src/live.rs` and `src/live_object.rs`: the Live grid (camera groups,
  the user's arrangement, each camera's latest activity and status) and a
  camera view's zoom, pan and picture adjustments.
- `src/live_popup.rs` and `src/live_popup_object.rs`: when the live pop-up
  opens and closes, from Frigate's `events` messages.
  `qml/LivePopupHost.qml` makes its window, and only then loads
  LayerShellQt (`qml/LivePopupLayer.qml`).
- `src/shortcuts.rs` and `src/shortcuts_object.rs`: system-wide keys, from
  Plasma or the desktop portal, over D-Bus. The tests run their own bus.
- `src/actions.rs`, `src/actions_object.rs`: the user's rules for acting on
  alerts, which hear of them from `src/feed.rs`, the event socket's news
  for Rust.
- `src/preroll.rs`, `src/preroll_object.rs`: pre-roll: a thread per camera
  filling a bounded ring in a memory file, and the clips cut from it.
  `src/fmp4.rs` splits go2rtc's fragmented MP4 and moves its times.
- `src/matroska.rs` repacks live video for the player, whose MP4 reader
  would remember every frame for as long as a stream is open.
- `src/stream_info.rs`, `src/stream_info_object.rs`: what the live video
  playing is, and its frame and bit rate, measured as `matroska.rs` repacks it.
- `src/power.rs`, `src/power_object.rs`: whether to spare the battery or a
  metered network: UPower, the desktop portal and Qt's network
  information, watched only while an option needs them.
- `src/copies.rs`, `src/copies_object.rs`: local copies of alerts, saved
  by one thread while turned on. `copies.json` in Perch's data folder
  lists them.
- `src/update.rs`, `src/update_object.rs`: whether GitHub has a newer
  release, asked daily by copies that no package manager keeps up to date.
- `src/instance.rs`: one instance per user; launching again raises it. The
  same socket answers the tray applet, for this user only.
- `src/health.rs`, `src/health_object.rs`: the server's health (load,
  cameras online, storage), its history for the System page's charts, and
  the thread that reads it.
- `src/recorded.rs`, `src/recorded_object.rs`: which days Frigate has
  recordings of, and a camera's day by the hour, for the System page.
- `src/watch.rs`: the health watch's rules: what is a fault, and when to
  tell of it. `src/view.rs` says what a camera's picture shows (frozen,
  black, covered, moved), with the thresholds and why; `cargo test scores --
  --ignored --nocapture` prints how synthetic scenes score.
  `src/pictures.rs` gets the pictures.
- `src/tray.rs`: what the applet shows (`perch --tray-status`) and its
  actions (`perch --tray <command>`).
- `src/taskbar.rs`: the number and progress on the task manager's icon
  (`com.canonical.Unity.LauncherEntry`): a signal per change, over a
  connection that is open only while there is something to show.
- `src/recording.rs`: the open recording as a media player (MPRIS), with a
  bus name and a thread only while there is one. `src/taskbar_object.rs`
  gives both to QML.
- `src/krunner.rs`: answers KRunner over D-Bus (`org.kde.krunner1`), on a
  thread that sleeps until asked and is there only while the setting is on;
  `src/krunner_query.rs` reads what was typed. A copy with
  `PERCH_INSTANCE=x` takes the name `dev.johnmerchant.PerchTest.xx.KRunner`,
  which KRunner doesn't look for: call it with `busctl` or `gdbus`.
- `src/drag_object.rs`: the file behind a drag to another app: fetched into
  the cache's `share` folder and, for sandboxed apps, offered through the
  desktop's file transfer portal. `qml/ClipDrag.qml` goes in whatever can be
  dragged, `qml/DragOut.qml` is the window's one source of drags.
- `src/native.rs`: the application setup, bound straight to Qt (the
  QApplication, the QML engine, the network watch, the screenshot hook).
  `src/theme_icon.h` is the one line of C++ cxx can't express. Images in
  QML load through the local proxy, which adds the login token, so the QML
  engine never sees it.
- `plasmoid/`: Perch's Plasma parts, which run in plasmashell and hold no
  session: they ask the app. `package/` is the tray applet, `cameras/` the
  desktop widget, `wallpaper/` the wallpaper, and `shared/` the QML they have in common, which
  `packaging/install.sh` puts in each, with the app's absolute path in place
  of `@PERCH@`. The widget asks with `perch --tray-status cameras`, which
  gives the cameras alone and does not count as the tray applet polling.
- `src/lock.rs`: pictures for the lock screen. Its greeter takes the password
  and is not sandboxed: it runs as the user, and only keeps Qt Quick off the
  network. So the wallpaper asks the app for nothing there: while the screen
  is locked, and only with the setting on, Perch writes the allowed cameras'
  pictures to `$XDG_RUNTIME_DIR/perch-lock` (this user's, in memory), and
  the wallpaper's `Lock.qml` draws those files. They are named by the minute
  they are good for, and removed on unlocking. The greeter crashes if a
  wallpaper's `main.qml` does not compile, so that file imports only what
  Plasma's own wallpapers do, and the rest is behind a `Loader`.
- `qml/`: the Kirigami UI. `App.qml` holds the shared state; `Main.qml` the
  window, navigation, tray and notifications. Files stay in one directory:
  cxx-qt names compiled QML by file name. Logic belongs in Rust, not here:
  see [docs/qml.md](qml.md), which CI enforces with `tools/qml-logic.sh`.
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
README's screenshots are made. `mock-frigate --visits` has people and a dog
come and go, for the live pop-up.

The mock's `--alerts` option makes a new alert every 15 seconds or so, for
what happens when one comes in.

`tools/gamepad-check.sh` (also in CI) moves the mock's PTZ camera with a
made-up gamepad and checks that every way of letting go stops it.

`tools/plasma-check.sh` (also run by CI) draws the Plasma parts as packages
install them, on a session bus of its own, into `target/plasma-check`:

```sh
nix develop .#plasma -c tools/plasma-check.sh
```

`tools/taskbar-check.sh` (also run by CI) listens to what Perch tells the
task manager, on a session bus of its own: the number on the icon, a media
player only while a recording is open, and the menu's actions with no Perch
running:

```sh
nix develop -c bash -c 'cargo build && tools/taskbar-check.sh'
```

The mock can be made to fail, to test the health watch:

```sh
curl -X POST localhost:5055/mock/driveway/black
```

A camera can be `offline`, `skipping`, `frozen`, `black`, `covered`, `moved`
or `infrared`, and `ok` again; `server` can be `error`, `signin`,
`noevents`, `stuck` or `restarted`, and `ok`. Stop the mock to have the
server gone.

## Testing hooks

For screenshots and headless checks (for example under
`kwin_wayland --virtual`):

- `PERCH_PAGE` opens a page once connected: a section (`review[:detection]`,
  `explore`, `history`, `exports`, `system[:cameras|storage|logs]`,
  `people[:first|unknown]`, `settings[:end]`, `about`), `similar` (objects like
  the latest one), `camera[:name]`, `zoom[:steps]` (the first camera,
  zoomed in), `popout[:name]` (a camera's own window), `livepopup[:name]` (the live
  pop-up), `detection` (the same, as something comes into view, which the
  mock sends when asked), `group:<name>` (a
  camera group in Live), `columns:<0-4>` (Live, then that many columns),
  `history[:name]`,
  `timeline[:small|medium|large]` (History an hour wide, previewing a
  frame), `movement[:name]`, `movementclip`, `eventclip`, `playback`,
  `event[:label]`, `popup` (the tray popup), `datepicker`, `export`,
  `exports:<case id>` (or `exports:unfiled`), `motionsearch` (or
  `motionsearch:run`, which searches at once), `alertrule` (a new rule for
  acting on alerts), `fullscreen`,
  `preroll[:camera]` (turns pre-roll on for a camera and plays what it has),
  `stream[:name]` (a camera with its stream's details open),
  `livevideo`, `signout`, `servers` (the server menu), `addserver`, or
  `notify` (sends the latest alert as a notification). `livevideo`,
  `signout`, `detection`, `group`, `columns`, `timeline`, `stream` and `preroll` change saved settings, so run
  them with a scratch `XDG_CONFIG_HOME`.
- `PERCH_INSTANCE` names a separate copy, so a test can run beside the
  user's own Perch (one copy runs per user otherwise). The task manager
  hears of it as `dev.johnmerchant.PerchTest`, so your own icon is left
  alone.
- `PERCH_SCREENSHOT=file.png` saves the window after
  `PERCH_SCREENSHOT_DELAY` milliseconds and quits; other open windows go
  beside it as `file-1.png` and so on.
- `PERCH_UPDATE_URL` is asked for the latest release in place of GitHub,
  even by a packaged copy. With `PERCH_INSTANCE` and without this, Perch
  doesn't look for one.
- `PERCH_POWER` pretends to be on `battery`, in `powersaver` mode or on a
  `metered` network (several with commas; anything else for none).
- `PERCH_INPUT_ROOT` is a directory to look for gamepads in, in place of `/`
  (`sys/class/input/js0/device/...` and `dev/input/js0`, which can be a
  pipe).
- `PERCH_TALK_TONE=1` makes two-way talk send a tone and never open the
  microphone; `PERCH_PAGE=talk[:name]` then holds the button (and turns
  the setting on). `PERCH_TALK_TONE=microphone` holds it with the real
  one: only for a stand-in sound server.
- `PERCH_LOG` sets how much Perch says on standard error: `error`, `warn`,
  `info` (the default) or `debug`; `trace` adds the libraries' own.

## The README

It takes about two minutes to read, and `tools/readme-length.sh` (run by CI)
keeps it so: 500 words at most. A feature gets a few words there and its
details in [features.md](features.md).
