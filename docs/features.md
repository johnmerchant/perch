# What Perch does

- **Live**: every camera in a grid (snapshots or live video), or one of
  Frigate's camera groups; each tile shows whether the camera is streaming
  and its latest activity ("Person · 2 min ago"), kept current from
  Frigate's event socket. An amber dot by its name marks a camera whose
  connection to Frigate is unstable. A red dot marks live video; a
  snapshot has a badge saying how often it is taken, and motion an amber badge. Drag tiles to arrange
  each group, give a camera more room (Wide), and pick the number of
  columns; tiles have their cameras' own shapes, and Automatic arranges
  them to show the pictures largest. While a camera connects, its last
  picture is shown dimmed with how old it is.
  A camera view with low-latency live video from go2rtc, digital zoom and
  pan (Ctrl and the wheel or a pinch, up to 8×; +, − and 0 on the
  keyboard), brightness, contrast and saturation kept per camera, the
  camera's switches (detection, recording, snapshots, audio, alerts,
  detections), what its stream is (which one, resolution, codec, frame and
  bit rate as they arrive, sound, and how Frigate's detection keeps up),
  how steady its connection to Frigate is (with the last hour's
  reconnects and stalls), PTZ controls where the camera has them (and, if you turn
  it on, a gamepad or joystick: see [Gamepad](#gamepad)), and its recent
  activity. Open any camera in a window of its own, as many as you like.
- **Pre-roll** (Settings, off by default): Perch keeps the last seconds
  (10 to 120) of the cameras you choose in this computer's memory, so what
  led up to an alert can be watched at once, even if Frigate is slow or
  gone: from the notification, the review item, or a camera's own page.
  It downloads those cameras' streams all the time, also from the tray
  (the sub-stream unless you choose the main one), but not on battery or a
  metered network unless allowed. Settings shows the data and memory used:
  at most 32 MB a camera, 128 MB for all, and 64 MB for the last alerts'
  clips. All of it goes when it is turned off, on signing out or changing
  server, and when Perch quits; save a clip to keep it.
- **Saving power and data** (Settings, off by default): on battery or in
  Power Saver mode, and on a metered network, the grid shows snapshots in
  place of live video, less often if you like. The Live page's button says
  why, and plays video for now when clicked. A camera opened on its own
  still plays live.
- **Review**: a grid of alerts and detections, filtered by camera, day,
  object and zone, with unreviewed counts, at a thumbnail size you choose
  below it, with captions if you like; hover one for what happened; play an item, mark it reviewed (or not), save its clip,
  export it, or delete it.
- **Explore**: the latest tracked objects of each kind, then by camera, object, zone, recognised name,
  license plate and time, or only those kept forever; by description, or
  like another object ("Find Similar"), when Frigate has semantic search.
  Tiles show the time and any name or plate, and the score and how long it
  was followed when hovered, at a thumbnail size you choose, or with
  captions under each. Newest, oldest, or highest or lowest score first. Snapshot, clip, details and AI descriptions;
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
- **Local copies** (Settings, off by default): clips of alerts, and of
  detections if wanted, saved to a folder on this computer as each one
  ends, so they are here even if the server fails. Choose the cameras and
  objects, how many days to keep them and how much space they may take.
  Perch catches up on the last three days' after being off or offline,
  waits on a metered network, stops while less than 1 GB of the disk is
  free, and deletes only files it saved itself and nobody changed since.
- **Motion search** (Frigate 0.18 or later): on a camera, drag a box over
  the part of its picture to watch, pick a day and times, and Frigate
  searches the recordings for movement there. The moments it finds come in
  as it searches, each with the recording's picture at that moment, and
  play in History. Regions can be saved by name and reused; Settings lists
  them.
- **Ask**: when Frigate has a generative AI provider for chat, ask it about
  your cameras in plain language ("who came to the door this morning?"):
  answers stream in, with the tracked objects it found, and it can watch a
  camera for something and notify you when it sees it. It starts with
  questions about your own cameras, and says which model answers. Ask about
  any tracked object from its page.
- **Generative AI**: Frigate's AI titles, summaries and threat assessments
  on review items, in notifications and in the tray; summarize a day;
  regenerate or edit a tracked object's description.
- **Share**: send a clip, snapshot or export through KDE's Share menu
  (KDE Connect, email, Bluetooth, Nextcloud, Imgur, the clipboard and the
  rest) when KDE's Purpose framework is installed.
- **Drag and drop**: pull a tile in Review or Explore, an event card in
  History or an export out of the window with the mouse, into a file
  manager, an email or a chat, to give it the clip (or the snapshot, where
  there is no clip). On a tracked object's page the snapshot gives the
  snapshot, and the playing clip gives the clip. The file is fetched once you
  start pulling: keep the button down until it is in, or let go and pull it
  again. Its name says the camera, object and time. Copies are cleared out
  after a day.
- **System**: an overview of the server at a glance (CPU and memory
  together, each detector's inference speed, GPU use and temperature, free space, how many
  cameras are online) with charts of the last hours, which Perch records
  while it runs; how long each enrichment takes (descriptions, semantic
  search, faces, license plates, classification), now, on average and at
  most; Frigate's processes, the busiest first; who is signed in; each camera's health (online or offline, camera,
  detection and skipped frame rates, process CPU, and its connection, with
  reconnects and stalls); Frigate's profile, which an admin can change here
  (Frigate 0.18 or later); recordings by camera,
  which days have any, and a camera's day by the hour (how much is recorded,
  tracked objects, motion);
  disks; version and updates, service logs, and restarting Frigate.
  Every figure follows Frigate's stats as it takes them (every 15 s),
  updated in place.
  Optional notification when space for recordings runs low.
- **Health watch**: tells you, once, when Frigate has stopped watching, and
  when it is over: the server cannot be reached, has stopped or wants a new
  login; a camera is offline or frozen, or Frigate skips all its frames;
  and, if you turn them on, a camera is black, covered or has moved. What is
  wrong now shows in the tray popup and on the System page. Settings has
  which checks and cameras, and how long a fault must last. The last two
  checks look at one small picture of each camera every 3 minutes.
- **Tray and notifications**: on Plasma, a system tray applet with a
  symbolic icon that marks waiting alerts, and a popup of every camera's
  latest picture and the day's alerts (rest the pointer on one to see it
  move, open it, or mark it reviewed). A double click opens Perch.
  Elsewhere a plain tray icon with a menu. Desktop notifications with a
  thumbnail for new alerts (and, if wanted, detections), per camera, which
  open the item or mark it reviewed; they can be paused from the tray or
  the menu. Closing the window keeps Perch running, and it can start with
  the session.
- **Live pop-up** (off until you turn it on in Settings): when a camera sees
  something, a small live view of it opens in a corner of the screen,
  without sound and without taking the keyboard, over full-screen apps too.
  Choose the cameras, the kinds of object (people, at first), the corner,
  the size, and how long it stays after they leave and at most. Click it to
  open the camera, mark its alert reviewed there, or close it: it stays
  closed until that camera has been quiet for half a minute. There is only
  ever one: with something on two cameras it shows the newest, then the
  other again.
  Pausing notifications pauses it. It can also stand in for the desktop
  notification: an alert is then notified about only if the pop-up doesn't
  show it playing. `perch --tray popup <camera>` opens or closes it by hand.
  On Wayland it needs LayerShellQt and a desktop with layer shell (Plasma,
  Sway, Hyprland, COSMIC and others). Elsewhere, GNOME included, it is an
  ordinary window: the desktop decides where it goes and whether it is on
  top, so alerts are always notified about as well.
- **Global shortcuts** (off until you turn them on in Settings): keys that
  work in any app, to show or hide Perch, to open or close each camera's
  live pop-up, and to pause or resume notifications. Perch assigns none
  itself: choose them in System Settings, Shortcuts, under Perch. In the
  Flatpak or Snap, and on other desktops, the desktop's portal asks which
  keys to use, where it supports that. The same actions are commands, for
  any other way to run one: `perch --tray toggle`, `perch --tray popup
  <camera>` and `perch --tray pausetoggle`.
- **Acting on alerts** (Settings, off by default): your own rules. When an
  alert or detection matches one (camera, object, zone, severity, time of
  day), Perch runs a program you chose or pauses the media players on this
  computer. Each rule can be tested, limited to once in so many seconds,
  and its program stopped after so many. Running programs is not possible
  in the Flatpak or Snap, which are kept apart from the system. The
  program is run directly, not by a shell, with your arguments as you
  wrote them and what happened in its environment: `PERCH_RULE`,
  `PERCH_ID`, `PERCH_SEVERITY`, `PERCH_CAMERA`, `PERCH_OBJECTS`,
  `PERCH_SOUNDS`, `PERCH_ZONES`, `PERCH_START`, `PERCH_TITLE` and
  `PERCH_SUMMARY`. Treat those as text from outside: in a shell script,
  quote them (`"$PERCH_TITLE"`) and never `eval` them.
- **KRunner**: while Perch runs, type a camera's name in KRunner or the
  application launcher to open it or its history, or an object, camera and
  time to find what Frigate tracked: "person", "person yesterday", "car
  driveway today", "dog last night", "front door last 2 hours". Each result
  shows its picture, camera and time, and opens in Perch. Every word has to
  be one Perch knows, so nothing else you type is sent to Frigate. Settings,
  Search turns it off. KRunner looks for new sources when it starts, so log
  out and in once after installing. The Snap can't offer this.
- **Desktop widget**: on Plasma, "Perch Cameras", for the desktop or a
  panel (right-click, Add Widgets): one camera or a few in a grid, each in
  its true shape, with or without names; a click opens one in Perch. It
  shows snapshots, every 10 seconds unless set otherwise, or live video, and
  can go back to snapshots on battery power. It stops while a maximized or
  full-screen window covers it and while the screen is locked. Live video
  needs Plasma 6.4 or later: before that the widget cannot tell that the
  screen is locked, and keeps to snapshots. The Flatpak and the Snap cannot
  add widgets to Plasma, so it comes with the other packages only.
- **Wallpaper**: on Plasma, the wallpaper type "Perch Cameras" fills a
  screen with the chosen cameras, for a second monitor kept as a display. It
  has the widget's settings and stops when the widget does. It can keep the
  screens on while the cameras show: every screen, as Plasma has no setting
  for one, and without holding off the lock screen. That one is off by
  default and needs Plasma 6.3.
- **Lock screen**: off by default. Settings, Lock Screen allows chosen
  cameras on Plasma's lock screen, and then "Perch Cameras" can be chosen as
  its wallpaper in System Settings, Screen Locking. **Anyone at the computer
  can see those cameras without the password.** It shows still pictures,
  taken every 10 seconds, with no names and no controls; a plain background
  if Perch is not running, not signed in or anything else is wrong. Perch
  must be running and signed in. The Flatpak and the Snap cannot do it.
- **Task manager**: the icon's menu goes to Live, Review and History, and
  pauses notifications for an hour or resumes them, starting Perch if it
  isn't running. The icon shows how many alerts wait for review (or, if you
  choose, only those since you last looked at Perch), and how far
  a clip, export or case is downloaded when Frigate says how large it is.
  While a recording is open, the window's preview has play and pause, and in
  History next and previous (alert or detection); so have the Media Player
  widget, the lock screen and the media keys. They go when it ends, is
  closed or is hidden to the tray, which pauses it. Settings turns off the
  number and the controls, and can turn them on for a live camera's page
  too: pause, and the next and previous camera. The window's title says what
  it shows, and at a camera what is going on ("Person now").
- **Servers**: several Frigate servers, switched from the sidebar; each
  with a home and an away address, chosen by which answers, and optional
  HTTP headers for a proxy in front of it.
- **Updates**: a copy you built or put somewhere yourself asks GitHub once a
  day for the latest release and says above the page when there is a newer
  one; skip that version there, or turn it off in Settings. A copy from a
  package (a distribution's, Flatpak, Snap or Nix) never asks: it is updated
  with your other software.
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

Not done: Frigate's configuration editor and user management.

## Gamepad

Settings, "Gamepad" (off by default). On the page of a PTZ camera, with
Perch's window in front:

- **Left stick or D-pad**: pan and tilt. **Triggers or right stick**: zoom.
- **Face buttons**: the first four presets. **Shoulder buttons**: the
  previous and next preset. **Start or Select**: stop.
- With a joystick, its trigger stops, the next four buttons are presets,
  and twisting it zooms.

Letting go stops the camera; so does unplugging the gamepad, leaving the
page or the window, and quitting. Frigate moves cameras at one speed, one
direction at a time, so how far you push does not matter. Perch opens the
gamepad only on that page. The snap needs
`sudo snap connect perch:joystick`.

## Two-way talk

Settings, "Two-way talk" (off by default). The page of a camera that takes
sound then has a **Hold to Talk** button: hold it, or Space, and speak.
It says "On Air" while you are heard. The microphone opens only then, and
closes when you let go, leave the page or the window, or after a minute;
the camera's own sound is muted meanwhile.

- The camera needs a speaker that go2rtc can send G.711 (PCMA or PCMU)
  sound to, as most do; the button does not appear for others. To find
  out, go2rtc connects to the camera when you open its page.
- The sound goes to go2rtc's WebRTC port (8555, UDP) on the server, not
  through Frigate's web port. A reverse proxy does not carry it: away
  from home, use a VPN or forward that port as Frigate's documentation
  describes.
- The snap needs `sudo snap connect perch:audio-record`.

## Playback sources

Recorded video plays from Frigate's VOD (HLS) endpoints when they work, and
falls back to the MP4 clip endpoints otherwise. If seeking in History is slow
on your server, check that `/vod/` answers through your proxy.
