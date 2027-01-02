%global debug_package %{nil}

Name:           perch
Version:        %{!?perch_version:0.5.2}%{?perch_version}
Release:        1%{?dist}
Summary:        Desktop client for the Frigate NVR
License:        GPL-3.0-or-later
URL:            https://github.com/johnmerchant/perch
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  gcc-c++
BuildRequires:  lld
BuildRequires:  pkgconfig
BuildRequires:  pkgconfig(dbus-1)
BuildRequires:  pkgconfig(openssl)
BuildRequires:  desktop-file-utils
%if 0%{?suse_version}
BuildRequires:  AppStream
BuildRequires:  qt6-base-devel
BuildRequires:  qt6-base-private-devel
BuildRequires:  qt6-declarative-devel
BuildRequires:  qt6-multimedia-devel
BuildRequires:  qt6-svg-devel
BuildRequires:  qt6-quickcontrols2-devel
%else
BuildRequires:  appstream
BuildRequires:  qt6-qtbase-devel
BuildRequires:  qt6-qtbase-private-devel
BuildRequires:  qt6-qtdeclarative-devel
BuildRequires:  qt6-qtmultimedia-devel
BuildRequires:  qt6-qtsvg-devel
%endif

%if 0%{?suse_version}
Requires:       kf6-kirigami-imports
Requires:       kirigami-addons6
Requires:       kf6-qqc2-desktop-style
Requires:       kf6-knotifications-imports
Requires:       qt6-declarative-imports
Requires:       qt6-multimedia-imports
Requires:       qt6-imageformats
Requires:       libQt6Svg6
%else
Requires:       kf6-kirigami
Requires:       kf6-kirigami-addons
Requires:       kf6-qqc2-desktop-style
Requires:       kf6-knotifications
Requires:       qt6-qtdeclarative
Requires:       qt6-qtmultimedia
Requires:       qt6-qtimageformats
Requires:       qt6-qtsvg
%endif
Recommends:     kf6-purpose
%if 0%{?suse_version}
Recommends:     (kwalletd6 or gnome-keyring)
Recommends:     layer-shell-qt6-imports
%else
Recommends:     (kf6-kwallet or gnome-keyring)
Recommends:     layer-shell-qt
%endif

%description
Perch is a native desktop client for the Frigate network video recorder,
built with Qt, Kirigami and Rust: live cameras, review items, tracked objects,
recordings, exports and system status, with a tray icon and desktop
notifications for alerts.

%prep
%autosetup

%build
export QMAKE=${QMAKE:-$(command -v qmake6 || echo %{_qt6_bindir}/qmake)}
%if 0%{?suse_version}
%ifarch aarch64
gcc_asks_lld_for_a_workaround_it_lacks_unless="-mno-fix-cortex-a53-835769"
export RUSTFLAGS="${RUSTFLAGS:-} -Clink-arg=$gcc_asks_lld_for_a_workaround_it_lacks_unless"
%endif
%endif
cargo build --release --locked

%install
sh packaging/install.sh %{buildroot} %{_prefix}
rm -rf %{buildroot}%{_datadir}/licenses/perch
echo '%%dir %{_datadir}/knotifications6' > extra.files
for part in plasmoids/dev.johnmerchant.perch.tray plasmoids/dev.johnmerchant.perch.cameras \
        wallpapers/dev.johnmerchant.perch.wallpaper; do
    echo "%{_datadir}/plasma/$part" >> extra.files
done

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/dev.johnmerchant.Perch.desktop
appstreamcli validate --no-net %{buildroot}%{_datadir}/metainfo/dev.johnmerchant.Perch.metainfo.xml

%files -f extra.files
%license LICENSE
%doc README.md
%{_bindir}/perch
%{_datadir}/applications/dev.johnmerchant.Perch.desktop
%{_datadir}/knotifications6/perch.notifyrc
%{_datadir}/metainfo/dev.johnmerchant.Perch.metainfo.xml
%{_datadir}/krunner/
%{_datadir}/icons/hicolor/*/apps/dev.johnmerchant.Perch*

%changelog
* Sat Jan 02 2027 John Merchant <john@johnmerchant.dev> - 0.5.2-1
- Warn when copies of the Plasma parts in the home folder override the installed ones
- Open the tray popup on Notifications when there are new ones, and let them all be dismissed

* Sat Jan 02 2027 John Merchant <john@johnmerchant.dev> - 0.5.1-1
- Let the Flatpak's tray applet, widget and wallpaper work once copied to the desktop

* Sat Jan 02 2027 John Merchant <john@johnmerchant.dev> - 0.5.0-1
- Package Perch for ARM64
- Build and run on FreeBSD 14 and 15
- Offer only the features this desktop has

* Sat Jan 02 2027 John Merchant <john@johnmerchant.dev> - 0.4.5-1
- Use less memory and video memory, and fewer threads, while live video plays
- Use less memory and wake the computer far less often while in the tray
- Find passwords saved before 0.4.4 under an address with capitals or a default port
- Show the features of Frigate development builds again
- Do not look for an alert action's program in the current folder

* Fri Jan 01 2027 John Merchant <john@johnmerchant.dev> - 0.4.4-1
- Use established libraries for URLs, headers, cookies, dates, version checks, hex, folders and time zones
- Ignore malformed saved camera view data

* Thu Dec 31 2026 John Merchant <john@johnmerchant.dev> - 0.4.3-1
- Newer libraries, including security fixes for the local web server and password store

* Sun Dec 27 2026 John Merchant <john@johnmerchant.dev> - 0.4.2-1
- Keep New View is kept, even if Perch quits straight after
- Newer openssl and rustix libraries

* Sat Dec 26 2026 John Merchant <john@johnmerchant.dev> - 0.4.1-1
- Local copies: never delete a file of your own put in a clip's place
- Talk again straight after letting go without an error

* Fri Dec 25 2026 John Merchant <john@johnmerchant.dev> - 0.4.0-1
- What a camera's live stream is, and how steady its connection
- Thumbnail sizes, captions and counts in Review and Explore, and sorting
- System: load, enrichments, processes, a table of cameras, days recorded
- Ask starts with questions about your own cameras

* Fri Dec 25 2026 John Merchant <john@johnmerchant.dev> - 0.3.4-1
- Newer libraries, among them the one that sends sound in two-way talk

* Thu Dec 24 2026 John Merchant <john@johnmerchant.dev> - 0.3.3-1
- Say when the connection to Frigate is lost, and the right version in About

* Tue Dec 22 2026 John Merchant <john@johnmerchant.dev> - 0.3.2-1
- Watching live video no longer takes more memory the longer it goes on

* Tue Dec 22 2026 John Merchant <john@johnmerchant.dev> - 0.3.1-1
- Pause live cameras, and control them from the task manager
- The last picture fades in and out as a camera connects

* Tue Dec 22 2026 John Merchant <john@johnmerchant.dev> - 0.3.0-1
- Live pop-up, global shortcuts, desktop widget, wallpaper, two-way talk and
  more; far less memory and no downloads from the tray

* Mon Dec 21 2026 John Merchant <john@johnmerchant.dev> - 0.2.2-1
- Fix a crash at start-up now and then (the tray menu)
- Live video out of sight pauses, then lets go of its memory
- Start-up code in Rust

* Mon Dec 21 2026 John Merchant <john@johnmerchant.dev> - 0.2.1-1
- Live grid: a red dot for live video; motion in amber

* Sun Dec 20 2026 John Merchant <john@johnmerchant.dev> - 0.2.0-1
- History timeline: zoom, event cards, scrub preview, speed, skip quiet
- Live: activity, camera groups, arranging, zoom, pop-out windows
- Movement, motion search, export cases, People, System health
- Several servers with home and away addresses; a Snap

* Sun Dec 20 2026 John Merchant <john@johnmerchant.dev> - 0.1.8-1
- History's grid keeps its cameras together in Rust
- Every page tested against a mock Frigate; screenshots in the metadata

* Sun Dec 20 2026 John Merchant <john@johnmerchant.dev> - 0.1.7-1
- Main live stream really is the first in the camera's config
- A "%" before a non-ASCII character in a URL no longer crashes Perch
- Frigate's data read leniently and typed; QML typed and linted

* Fri Dec 18 2026 John Merchant <john@johnmerchant.dev> - 0.1.6-1
- Live video: Automatic stream choice, sub-stream in the grid, main on its own
- Live video says what to install when a camera needs a missing codec
- Live video really reconnects after a failure

* Fri Dec 18 2026 John Merchant <john@johnmerchant.dev> - 0.1.5-1
- Logic moves from QML to tested Rust: requests, Ask, the tray and notifications
- Event pages reload from Frigate after each change

* Fri Dec 18 2026 John Merchant <john@johnmerchant.dev> - 0.1.4-1
- Cameras disabled in Frigate's config are left out (phoozle)
- Flatpak: the tray applet reaches the running app (phoozle)
- Configure Perch and About Perch are no longer checkboxes in the menus

* Fri Dec 18 2026 John Merchant <john@johnmerchant.dev> - 0.1.3-1
- The sidebar collapses to icons again
- Builds ride out openSUSE's download servers being down

* Thu Dec 17 2026 John Merchant <john@johnmerchant.dev> - 0.1.2-1
- History: a timeline for every camera, and all cameras at once

* Thu Dec 17 2026 John Merchant <john@johnmerchant.dev> - 0.1.1-1
- Frigate's generative AI (Ask, summaries, descriptions) and KDE sharing

* Thu Dec 17 2026 John Merchant <john@johnmerchant.dev> - 0.1.0-1
- First package
