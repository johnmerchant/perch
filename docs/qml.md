# QML and Rust

Perch's logic lives in Rust. QML describes the interface and binds it to
what Rust exposes; it does not compute, fetch, parse or decide.

## What may stay in QML

- **Layout and appearance:** items, anchors, layouts, sizes, colours and
  icons, and bindings between them (`width: collapsed ? implicitWidth : …`).
- **Bindings to Rust:** properties, models and invokables from the
  `FrigateClient` and other cxx-qt objects (`model: App.cameras`,
  `text: App.time(start)`).
- **One-line handlers** that forward to Rust or to navigation
  (`onClicked: App.client.refresh()`, `onClicked: root.go("review")`).
- **View-only state:** whether a menu is open, which tab is shown, the hover
  position.
- **Formatting for display** that Qt already does (`qsTr`, `.arg()`).

## What goes in Rust

- Talking to Frigate, and handling its answers: requests, callbacks,
  `JSON.parse`, retries.
- Filtering, sorting, grouping and searching lists. Expose them as models or
  as ready-made properties.
- Anything with a loop, any function longer than a line or two, and any rule
  that decides what Perch does (which notifications to send, what a camera's
  state means, what to keep in the cache).
- Anything worth a unit test.

Add these to the cxx-qt objects in `src/`, test them with `cargo test`, and
bind QML to the result.

## Types

What JavaScript is left is typed, so Qt's QML compiler and `qmllint` can
check it and compile it ahead of time:

- **Functions** give every parameter and the return a type:
  `function label(count: int): string`, `function reset(): void`.
- **Properties** name a real type: `int`, `real`, `bool`, `string`, `date`,
  `url`, `list<string>`, a component (`property ReviewCard card`) or a type
  from Rust. `property var` (and `variant`) loses the type, so leave it for
  JavaScript values that have none, such as parsed JSON, and those are on
  their way into Rust.
- **Objects** are reached through typed names, so every member is checked:
  - Settings are `App.settings`, an `AppSettings`.
  - Navigation goes through `App.window`, the `Main` window, not Kirigami's
    untyped `applicationWindow()`.
  - What a `Loader`, `Repeater` or `createObject` gives back is cast to its
    type: `picker.item as DateAndTime.DatePopup`.
  - Files use `pragma ComponentBehavior: Bound`, and delegates declare
    their model roles as `required property` and are named by `id`
    from inside.
- **Lists from Rust** come as `QStringList`, which tools can't see into, so
  QML takes them as `Array.from(...)`, or Rust does the work (as
  `labelNamesText` joins names).

One trap: QML's JavaScript has no semicolons, so a line that starts with
`(`, such as a cast, continues the line before it (`x = true` then
`(a as B).f()` calls `true`). Put the cast in a `const` first.

## How it is enforced

[`tools/qmllint.sh`](../tools/qmllint.sh), run by CI after a build, runs
`qmllint` over every file and fails on any finding. Disable a check only
where the type can't be named, and say why where you do. `ShareDialog` is
the one case: naming `ShareView`'s type would load Purpose, which Perch runs
without.

[`tools/qml-logic.sh`](../tools/qml-logic.sh), run by CI, counts the
JavaScript in each `qml/*.qml` file: `function`s, arrow functions, loops,
`JSON.` calls, functions without types, and `property var`s. Each file has a
budget in [`tools/qml-logic.budget`](../tools/qml-logic.budget), set from the
code as it was when the rule came in.

- A count above its budget fails: move that logic into Rust, or add the
  types.
- A count below its budget also fails, until the budget is lowered with
  `tools/qml-logic.sh --update`. So the budget only goes down, and logic moved
  into Rust cannot come back.
- New QML files start with a budget of zero. JavaScript files (`.js`, `.mjs`)
  in `qml/`, and imports of them, are not allowed at all.

Raising a budget means editing the file by hand, and the review should ask
why that logic can't be in Rust.

## Moving what is there

The budget started with about 120 functions (none of them typed), 100 arrow
functions, 70 `property var`s, 23 loops and 14 uses of `JSON`. The first
pass moved the Frigate config, every request, the Ask conversation, the
tray's recent items and the notification rules to Rust, leaving 77
functions (33 untyped), 32 arrow functions, 52 `property var`s, 5 loops and
2 uses of `JSON`. The objects QML uses for this:

- `FrigateClient` (`App.client`): the config, live camera state, review
  summaries, the tray and notifications, and pure helpers for bindings.
- `FrigateRequest`: one request, declared where its answer is shown; `auto`
  sends it whenever its `path` changes.
- `FrigateStream` and `FrigateDownload`: a streamed answer, and a file.
- `FrigateChat` (`App.chat`): the Ask conversation, as rows to show.
- `LiveWall` (`App.live`): Live's camera groups, the user's arrangement
  of each (order, wide tiles, columns) and where each tile goes, a tile
  being dragged, and each camera's latest activity, status and picture
  adjustments.
- `LivePopup`: which camera the live pop-up shows and why, and whether an
  alert is shown there or notified about; its window says when the video
  plays.
- `GlobalShortcuts`: the system-wide keys, as the same commands the tray
  sends.
- `ZoomPan`: a camera view's digital zoom and pan, from the wheel, a pinch,
  a drag or the keyboard.
- `TaskBadge`: the number on the task manager's icon; `RecordingPlayer`: an
  open recording or live camera as a media player other programs can control.
- `GamepadPtz`: moves a camera with a gamepad while `active`, and says which
  one is in use. Its commands do not pass through QML.
- `StreamInfo`: what the live video at a player's `source` is, and its frame
  and bit rate, each time it is asked to `refresh`.
- `RecordedTime`: which days Frigate has recordings of, and a `camera`'s
  `day` by the hour.
- `CameraTalk`: speaks through a camera while `held`, and says whether it
  can (`available`), is `onAir`, or what went wrong.
- `GridPlayback`: History's grid of cameras; each tile reports to it, and
  it gives the grid's clock, whether it plays, and when the stretch is done.
- `TimelineView`: History's timeline: the window shown (zoom, pan, paging
  after the playhead), its ticks, each camera's review items as merged
  cards, the filter counts, the motion to fetch, quiet stretches to skip,
  and the scrub preview's frames. Its lists come as arrays of flat
  objects, so delegates take typed roles (`required property real start`).
- `DragFile` (`App.window.dragOut.source`): what is being dragged out: fetches
  it, and gives the drag's data.
- `KRunnerResults`: Perch's results in KRunner: given the cameras and
  labels, it says what was chosen.
- `ExportLibrary`: the Exports page's exports and cases, as rows with typed
  roles, and every change to them; `RecordingCoverage`: how much of a
  period a camera recorded.
- `MotionSearch` and `MotionPresets`: a camera's motion search (the region,
  the job and what it found) and the regions saved in settings.
- `ExploreQuery`: Explore's filters, and the requests (a page at a time,
  or a search) they make.
- `FaceLibrary`: Frigate's face library for the People page: the people,
  when each was last seen, the faces not yet named, and the changes.
- `FrigateHealth` (`App.window.health`): the server's health, read while
  Perch runs: the System page's figures, rows and charts (as `data:` SVG
  images for an `Image`, so no drawing code in QML), and the health
  watch: what is wrong with the server or its cameras now (`problems`), and
  what to tell the user (`notice`). `src/watch.rs` holds its rules,
  `src/view.rs` what a camera's picture shows, `src/pictures.rs` where the
  pictures come from.
- `MovementModel`: a list model of where tracked objects went (paths as
  SVG path data for `QtQuick.Shapes`, labels with counts, hourly bars, a
  tracked object's lifecycle), so delegates take typed roles as
  `required property`s.
- `PreRoll` (`App.preRoll`): pre-roll's settings turned into what is kept,
  the clips of what led up to alerts, and what it uses.

A second pass typed every function that was left (32 of them) and moved
the History grid's three loops over its tiles into `GridPlayback`.

Messages Rust writes itself (a failed request, a chat that was cut off)
are in English for now; when Perch is translated they move to QML or to
gettext on the Rust side.

What is left is mostly display: strings for people, player control in
`HistoryPage.qml`, and the `property var`s that hold Frigate's objects.
