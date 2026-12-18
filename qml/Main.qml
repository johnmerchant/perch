import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Qt.labs.platform as Platform
import org.kde.kirigami as Kirigami
import org.kde.notification
import dev.johnmerchant.perch

Kirigami.ApplicationWindow {
    id: root

    title: qsTr("Perch")
    width: Kirigami.Units.gridUnit * 64
    height: Kirigami.Units.gridUnit * 40
    minimumWidth: Kirigami.Units.gridUnit * 22
    minimumHeight: Kirigami.Units.gridUnit * 20
    visible: false

    readonly property string iconBase: "qrc:/qt/qml/dev/johnmerchant/perch/data/icons/hicolor/scalable/apps/"
    property string section: ""
    /// Notifications are paused until this time (ms since epoch); Infinity for good.
    property real pausedUntil: 0
    readonly property bool paused: pausedUntil > now
    /// A clock for the bindings above and below, to the half minute.
    property real now: Date.now()
    Timer { interval: 30000; running: true; repeat: true; onTriggered: root.now = Date.now() }

    /// When the Plasma tray applet last asked for its status (ms). While it
    /// asks, it is the tray, and the plain tray icon stays hidden.
    property real appletSeen: 0
    readonly property bool appletHosted: now - appletSeen < 45000
    readonly property bool trayInUse: appletHosted || (App.settings.showTray && tray.available)

    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.ToolBar
    pageStack.globalToolBar.showNavigationButtons: Kirigami.ApplicationHeaderStyle.ShowBackButton
    pageStack.columnView.columnResizeMode: Kirigami.ColumnView.SingleColumn

    // ---- Navigation -------------------------------------------------------

    readonly property var sections: ({
        live: "LivePage.qml", review: "ReviewPage.qml", explore: "ExplorePage.qml",
        history: "HistoryPage.qml", exports: "ExportsPage.qml", system: "SystemPage.qml",
        ask: "AskPage.qml",
        settings: "SettingsPage.qml", about: "AboutPage.qml"
    })

    function go(name, props) {
        if (!App.connected)
            return
        section = name
        pageStack.clear()
        pageStack.push(Qt.resolvedUrl(sections[name]), props || {})
    }
    function showConnect() {
        section = ""
        pageStack.clear()
        pageStack.push(Qt.resolvedUrl("ConnectPage.qml"))
    }
    function openCamera(camera) {
        if (section !== "live") go("live")
        pageStack.push(Qt.resolvedUrl("CameraPage.qml"), { camera: camera })
        showMain()
    }
    function openHistory(camera, time) {
        go("history", { camera: camera, initialTime: time || 0 })
        showMain()
    }
    function openReview(item) {
        if (section !== "review") go("review", { severity: item.severity })
        pageStack.push(Qt.resolvedUrl("PlaybackPage.qml"), { review: item })
        showMain()
    }
    /// Ask Frigate's AI about a tracked object.
    function askAbout(eventId) {
        App.chatAttachment = eventId
        go("ask")
    }
    function openReviewList(camera) { go("review", { camera: camera }) }
    function openEvent(ev) {
        pageStack.push(Qt.resolvedUrl("EventPage.qml"), { event: ev })
    }
    function openEventId(id) {
        App.get("/api/events/" + id, (ok, data) => {
            if (ok && data && data.id) openEvent(data)
            else App.showError(qsTr("That tracked object is gone."))
        })
    }
    // Test hook: PERCH_PAGE opens a section ("review"), a camera
    // ("camera:front"), its history ("history:front"), the latest review
    // item ("playback") or tracked object ("event"), the date picker, a System tab ("system:logs"), Review's
    // detections ("review:detection"), the export dialog, full screen, the
    // live video grid ("livevideo", which saves that setting: run with a
    // scratch XDG_CONFIG_HOME) or the connect page after signing out
    // ("signout", keeping the saved password); "notify" sends the latest
    // alert as a notification. "ask:<question>" asks Frigate's AI,
    // "askabout" attaches the latest tracked object, "summary" summarises the
    // last day, "share" opens the Share menu for the latest snapshot and
    // "collapsed:<section>" collapses the sidebar.
    function _testPage() {
        const page = App.client.env("PERCH_PAGE")
        if (page === "") return
        const [kind, arg] = page.split(":")
        if (kind === "camera") openCamera(arg || App.cameras[0])
        else if (kind === "history") openHistory(arg === "all" ? "" : (arg || App.cameras[0]), Date.now() / 1000 - 1800)
        else if (kind === "playback") App.get("/api/review?limit=1", (ok, d) => { if (ok && d.length) openReview(d[0]) })
        else if (kind === "event") App.get("/api/events?limit=1", (ok, d) => { if (ok && d.length) openEvent(d[0]) })
        else if (kind === "datepicker") { go("history"); pageStack.currentItem.pickDate() }
        else if (kind === "system") go("system", { tab: arg || "overview" })
        else if (kind === "review") go("review", { severity: arg || "alert" })
        else if (kind === "export") { go("live"); exportRange(App.cameras[0], Date.now() / 1000 - 600, Date.now() / 1000 - 300) }
        else if (kind === "fullscreen") fullscreen([App.liveUrl(App.cameras[0])], true, 0, 0)
        else if (kind === "livevideo") { App.settings.gridVideo = true; go("live") }
        else if (kind === "signout") { go("settings"); App.client.logout(false); showConnect() }
        else if (kind === "ask") { go("ask"); const q = page.substring(4); if (q) pageStack.currentItem.ask(q) }
        else if (kind === "askabout") App.get("/api/events?limit=1", (ok, d) => { if (ok && d.length) askAbout(d[0].id) })
        else if (kind === "share") App.get("/api/events?limit=1&has_snapshot=1", (ok, d) => {
            if (ok && d.length) share("/api/events/" + d[0].id + "/snapshot.jpg", d[0].camera + "-" + d[0].label + ".jpg", "image/jpeg") })
        else if (kind === "summary") { go("review"); pageStack.currentItem.summarize() }
        else if (kind === "collapsed") { go(arg || "live"); drawer.collapsed = true }
        else if (kind === "notify") App.get("/api/review?limit=1&severity=alert", (ok, d) => { if (ok && d.length) notifyReview({ type: "new", after: d[0] }) })
        else go(kind)
    }

    function exportRange(camera, start, end) {
        exportDialog.camera = camera
        exportDialog.start = start
        exportDialog.end = end
        exportDialog.open()
    }
    function fullscreen(sources, live, startTime, position) {
        // Parented to the window, or the garbage collector may take it.
        fullscreenComponent.createObject(root, { sources: sources, live: live, startTime: startTime, position: position }).show()
    }

    // Share a file from Frigate through KDE's Share menu (Purpose).
    function share(path, name, mimeType) { shareDialog.share(path, name, mimeType) }
    ShareDialog { id: shareDialog }

    // Save a file from Frigate where the user chooses.
    property string _savePath: ""
    function saveFile(path, suggestedName) {
        _savePath = path
        saveDialog.selectedFile = saveDialog.currentFolder + "/" + suggestedName
        saveDialog.open()
    }
    FileDialog {
        id: saveDialog
        fileMode: FileDialog.SaveFile
        currentFolder: Platform.StandardPaths.writableLocation(Platform.StandardPaths.DownloadLocation)
        onAccepted: {
            const dest = selectedFile.toString()
            App.download(root._savePath, dest, (ok, result) => {
                if (ok) root.showPassiveNotification(qsTr("Saved %1").arg(dest.substring(dest.lastIndexOf("/") + 1)), "short",
                                                     qsTr("Open"), () => Qt.openUrlExternally(result))
                else App.showError(qsTr("Could not save: %1").arg(result))
            })
        }
    }

    ExportDialog { id: exportDialog }
    Component { id: fullscreenComponent; FullscreenVideo {} }

    // ---- Window -------------------------------------------------------------

    function showMain() {
        if (!visible) show()
        if (visibility === Window.Minimized) showNormal()
        raise()
        requestActivate()
    }

    onClosing: close => {
        if (trayInUse && App.settings.closeToTray) {
            close.accepted = false
            hide()
        } else {
            Qt.quit()
        }
    }

    Shortcut { sequence: StandardKey.Quit; onActivated: Qt.quit() }
    Shortcut { sequence: "F5"; onActivated: if (pageStack.currentItem && pageStack.currentItem.reload) pageStack.currentItem.reload() }

    Connections {
        target: App
        function onErrorRaised(message) { root.showPassiveNotification(message, "long") }
        function onNoticeRaised(message) { root.showPassiveNotification(message) }
        function onActivationRequested(token) {
            App.client.setActivationToken(token)
            root.showMain()
        }
    }

    Connections {
        target: App.client
        function onConnectedChanged() {
            if (App.client.connected) {
                if (root.section === "") root.go("live")
                root._testPage()
            } else if (App.client.needsLogin) {
                root.showConnect()
            }
        }
    }

    Component.onCompleted: {
        const background = App.client.startedInBackground() && App.settings.serverUrl !== ""
        if (App.settings.serverUrl !== "") {
            App.client.connectToServer()
            // Until it answers, show the welcome page only if there is a window.
            if (!background) showConnect()
        } else {
            showConnect()
        }
        if (!background || !trayInUse)
            showMain()
    }

    // ---- Actions --------------------------------------------------------------
    // Shared by the sidebar and the main menu, so each shortcut is defined once.

    component Section: Kirigami.Action {
        property string name
        checkable: true
        checked: root.section === name
        enabled: App.connected
        onTriggered: root.go(name)
    }
    Section { id: liveAction; name: "live"; text: qsTr("Live"); icon.name: "camera-web"; shortcut: "Ctrl+1" }
    Section {
        id: reviewAction; name: "review"; icon.name: "view-media-recent"; shortcut: "Ctrl+2"
        text: App.unreviewedAlerts > 0 ? qsTr("Review (%1)").arg(App.unreviewedAlerts) : qsTr("Review")
    }
    Section { id: exploreAction; name: "explore"; text: qsTr("Explore"); icon.name: "search"; shortcut: "Ctrl+3" }
    Section { id: historyAction; name: "history"; text: qsTr("History"); icon.name: "view-history"; shortcut: "Ctrl+4" }
    Section { id: exportsAction; name: "exports"; text: qsTr("Exports"); icon.name: "document-export"; shortcut: "Ctrl+5" }
    Section { id: systemAction; name: "system"; text: qsTr("System"); icon.name: "computer"; shortcut: "Ctrl+6" }
    // Only when Frigate has a chat model (App.chatAvailable).
    Section {
        id: askAction; name: "ask"; text: qsTr("Ask"); icon.name: "dialog-messages"; shortcut: "Ctrl+7"
        visible: App.chatAvailable
    }
    Kirigami.Action { id: separatorAction; separator: true }
    Section { id: settingsAction; name: "settings"; text: qsTr("Configure Perch…"); icon.name: "configure"; shortcut: StandardKey.Preferences }
    Section { id: aboutAction; name: "about"; text: qsTr("About Perch"); icon.name: "help-about" }

    Kirigami.Action {
        id: liveVideoAction
        text: qsTr("Live Video")
        icon.name: "media-playback-start"
        tooltip: qsTr("Play every camera's live video in the grid, instead of snapshots")
        shortcut: "Ctrl+L"
        checkable: true
        checked: App.settings.gridVideo
        onToggled: App.settings.gridVideo = checked
    }
    Kirigami.Action {
        id: menubarAction
        text: qsTr("Show Menubar")
        icon.name: "show-menu"
        shortcut: "Ctrl+M"
        checkable: true
        checked: App.settings.showMenubar
        onToggled: App.settings.showMenubar = checked
    }
    Kirigami.Action {
        id: fullScreenAction
        text: qsTr("Full Screen Mode")
        icon.name: "view-fullscreen"
        shortcut: StandardKey.FullScreen
        checkable: true
        checked: root.visibility === Window.FullScreen
        onTriggered: root.visibility === Window.FullScreen ? root.showNormal() : root.showFullScreen()
    }

    // ---- Main menu ------------------------------------------------------------
    // A menu bar, as KDE apps have; Ctrl+M hides it, and the same menus then
    // open from the button at the top of the sidebar.

    Component {
        id: fileMenu
        Controls.Menu {
            title: qsTr("&File")
            Controls.MenuItem {
                text: qsTr("Connect to Server…"); icon.name: "network-connect"
                onTriggered: root.showConnect()
            }
            Controls.MenuItem {
                text: qsTr("Open Frigate in Browser"); icon.name: "internet-web-browser"
                enabled: App.connected
                onTriggered: Qt.openUrlExternally(App.client.apiUrl("/"))
            }
            Controls.MenuSeparator {}
            Controls.MenuItem {
                text: qsTr("Close Window"); icon.name: "window-close"
                onTriggered: root.close()
            }
            Controls.MenuItem {
                text: qsTr("&Quit"); icon.name: "application-exit"
                onTriggered: Qt.quit()
            }
        }
    }
    Component {
        id: viewMenu
        Controls.Menu {
            title: qsTr("&View")
            Controls.MenuItem { action: liveVideoAction }
            Controls.MenuSeparator {}
            Controls.MenuItem { action: fullScreenAction }
            Controls.MenuItem { action: menubarAction }
        }
    }
    Component {
        id: goMenu
        Controls.Menu {
            title: qsTr("&Go")
            Controls.MenuItem { action: liveAction }
            Controls.MenuItem { action: reviewAction }
            Controls.MenuItem { action: exploreAction }
            Controls.MenuItem { action: historyAction }
            Controls.MenuItem { action: exportsAction }
            Controls.MenuItem { action: systemAction }
            Controls.MenuItem { action: askAction; visible: App.chatAvailable; height: visible ? implicitHeight : 0 }
            Controls.MenuSeparator {}
            Controls.Menu {
                title: qsTr("Cameras")
                enabled: App.connected
                Repeater {
                    model: App.cameras
                    Controls.MenuItem {
                        required property string modelData
                        text: App.cameraName(modelData)
                        icon.name: "camera-web"
                        onTriggered: root.openCamera(modelData)
                    }
                }
            }
        }
    }
    Component {
        id: notificationsMenu
        Controls.Menu {
            title: qsTr("&Notifications")
            Controls.MenuItem { text: qsTr("Pause for 30 Minutes"); onTriggered: root.pauseFor(30) }
            Controls.MenuItem { text: qsTr("Pause for 1 Hour"); onTriggered: root.pauseFor(60) }
            Controls.MenuItem { text: qsTr("Pause for 8 Hours"); onTriggered: root.pauseFor(480) }
            Controls.MenuItem { text: qsTr("Pause Until I Resume"); onTriggered: root.pauseFor(0) }
            Controls.MenuItem {
                text: qsTr("Resume"); icon.name: "media-playback-start"
                enabled: root.paused
                onTriggered: root.pausedUntil = 0
            }
            Controls.MenuSeparator {}
            Controls.MenuItem {
                text: qsTr("Configure Notifications…"); icon.name: "preferences-desktop-notification"
                onTriggered: Qt.openUrlExternally("systemsettings://kcm_notifications")
            }
        }
    }
    Component {
        id: settingsMenu
        Controls.Menu {
            title: qsTr("&Settings")
            Controls.MenuItem { action: menubarAction }
            Controls.MenuSeparator {}
            Controls.MenuItem { action: settingsAction; Component.onCompleted: checkable = false }
        }
    }
    Component {
        id: helpMenu
        Controls.Menu {
            title: qsTr("&Help")
            Controls.MenuItem {
                text: qsTr("Frigate Documentation"); icon.name: "help-contents"
                onTriggered: Qt.openUrlExternally("https://docs.frigate.video")
            }
            Controls.MenuItem {
                text: qsTr("Report a Bug…"); icon.name: "tools-report-bug"
                onTriggered: Qt.openUrlExternally("https://github.com/johnmerchant/perch/issues")
            }
            Controls.MenuSeparator {}
            Controls.MenuItem { action: aboutAction; Component.onCompleted: checkable = false }
        }
    }
    readonly property var menus: [fileMenu, viewMenu, goMenu, notificationsMenu, settingsMenu, helpMenu]

    menuBar: Controls.MenuBar {
        id: menuBar
        visible: App.settings.showMenubar
        Component.onCompleted: { for (const m of root.menus) addMenu(m.createObject(menuBar)) }
    }
    Controls.Menu {
        id: hamburger
        Component.onCompleted: { for (const m of root.menus) addMenu(m.createObject(hamburger)) }
    }

    function pauseFor(minutes) {
        now = Date.now()
        pausedUntil = minutes > 0 ? now + minutes * 60000 : Infinity
    }

    // ---- Sidebar -----------------------------------------------------------

    globalDrawer: Kirigami.GlobalDrawer {
        id: drawer
        isMenu: false
        modal: !root.wideScreen
        // Kirigami drops collapsible when the drawer turns modal and never
        // restores it, so set it again whenever the window is wide.
        collapsible: !modal
        onModalChanged: collapsible = !modal
        // A fixed width only while expanded: collapsed, Kirigami's own
        // narrow implicitWidth applies. (preferredSize is newer than the
        // Kirigami on Debian 13 and Leap 16.)
        width: collapsed ? implicitWidth : Kirigami.Units.gridUnit * 12
        // Keep the main menu button when collapsed.
        showHeaderWhenCollapsed: true
        handleVisible: modal && App.connected
        header: Controls.ToolBar {
            visible: !App.settings.showMenubar
            contentItem: RowLayout {
                Item { Layout.fillWidth: true }
                Controls.ToolButton {
                    id: hamburgerButton
                    icon.name: "application-menu"
                    text: qsTr("Main Menu")
                    display: Controls.AbstractButton.IconOnly
                    onClicked: hamburger.popup(hamburgerButton, 0, height)
                    Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
                }
            }
        }

        actions: [
            liveAction, reviewAction, exploreAction, historyAction, exportsAction, systemAction,
            askAction, separatorAction, settingsAction, aboutAction
        ]
    }

    // Lost connection: say so above every page.
    header: Kirigami.InlineMessage {
        position: Kirigami.InlineMessage.Position.Header
        type: Kirigami.MessageType.Warning
        visible: App.connected && !App.client.online && lostTimer.elapsed
        text: qsTr("Lost the connection to Frigate. Reconnecting…")
        icon.name: "network-disconnect"
    }
    Timer {
        id: lostTimer
        property bool elapsed: false
        interval: 5000
        running: App.connected && !App.client.online
        onRunningChanged: if (!running) elapsed = false
        onTriggered: elapsed = true
    }

    // ---- Tray ----------------------------------------------------------------

    // On Plasma the tray is Perch's applet (plasmoid/), which runs in
    // plasmashell and asks the app for what to show (perch --tray-status).
    // Elsewhere, or until the applet is added, a plain tray icon does.
    Platform.SystemTrayIcon {
        id: tray
        visible: App.settings.showTray && !root.appletHosted
        // The SVG itself, not a theme name: the panel may not find the name in
        // its own icon theme (a user install, a Flatpak), and then shows a
        // blank slot. White, as symbolic tray icons are on Plasma's panels.
        icon.source: root.iconBase + (App.unreviewedAlerts > 0 ? "dev.johnmerchant.Perch-alert-symbolic.svg" : "dev.johnmerchant.Perch-symbolic.svg")
        tooltip: root.trayTooltip
        onActivated: reason => {
            if (reason === Platform.SystemTrayIcon.Trigger || reason === Platform.SystemTrayIcon.MiddleClick)
                root.visible && root.active ? root.hide() : root.showMain()
        }
        menu: Platform.Menu {
            Platform.MenuItem { text: qsTr("Open Perch"); onTriggered: root.showMain() }
            Platform.MenuItem {
                text: App.unreviewedAlerts > 0 ? (App.unreviewedAlerts === 1 ? qsTr("Review 1 Alert") : qsTr("Review %1 Alerts").arg(App.unreviewedAlerts)) : qsTr("Review")
                enabled: App.connected
                onTriggered: { root.go("review"); root.showMain() }
            }
            Platform.Menu {
                id: camerasMenu
                title: qsTr("Cameras")
                enabled: App.connected
                Instantiator {
                    model: App.cameras
                    delegate: Platform.MenuItem {
                        required property string modelData
                        text: App.cameraName(modelData)
                        onTriggered: root.openCamera(modelData)
                    }
                    onObjectAdded: (index, object) => camerasMenu.insertItem(index, object)
                    onObjectRemoved: (index, object) => camerasMenu.removeItem(object)
                }
            }
            Platform.MenuSeparator {}
            Platform.Menu {
                title: root.paused ? qsTr("Notifications Paused") : qsTr("Pause Notifications")
                Platform.MenuItem { text: qsTr("For 30 Minutes"); onTriggered: root.pauseFor(30) }
                Platform.MenuItem { text: qsTr("For 1 Hour"); onTriggered: root.pauseFor(60) }
                Platform.MenuItem { text: qsTr("For 8 Hours"); onTriggered: root.pauseFor(480) }
                Platform.MenuItem { text: qsTr("Until I Resume"); onTriggered: root.pauseFor(0) }
                Platform.MenuSeparator {}
                Platform.MenuItem { text: qsTr("Resume"); enabled: root.paused; onTriggered: root.pausedUntil = 0 }
            }
            Platform.MenuSeparator {}
            Platform.MenuItem { text: qsTr("Quit"); onTriggered: Qt.quit() }
        }
    }

    readonly property string trayTooltip: !App.connected ? qsTr("Not connected")
        : !App.client.online ? qsTr("Reconnecting…")
        : App.unreviewedAlerts > 0 ? (App.unreviewedAlerts === 1 ? qsTr("1 alert to review") : qsTr("%1 alerts to review").arg(App.unreviewedAlerts))
        : (App.cameras.length === 1 ? qsTr("Watching 1 camera") : qsTr("Watching %1 cameras").arg(App.cameras.length))

    // What the applet shows: published to the app's Rust side, which adds
    // camera snapshots and answers the applet.
    property var trayRecent: []
    property var trayThumbs: ({})
    function refreshTrayRecent() {
        if (!App.connected) { trayRecent = []; return }
        // The day's alerts and detections: the applet's timeline.
        App.get("/api/review" + App.query({ limit: 40, after: Math.floor(Date.now() / 1000 - 86400) }), (ok, data) => {
            if (!ok || !Array.isArray(data)) return
            trayRecent = data
            for (const r of data) {
                if (r.thumb_path && !trayThumbs[r.id])
                    App.download(App.filePath(r.thumb_path), "", (ok, file) => {
                        if (!ok) return
                        const t = Object.assign({}, root.trayThumbs); t[r.id] = file; root.trayThumbs = t
                    })
            }
        })
    }
    Timer { interval: 60000; running: App.connected; repeat: true; triggeredOnStart: true; onTriggered: root.refreshTrayRecent() }
    Connections {
        target: App
        function onReviewUpdate(u) { if (u.type === "new" || u.type === "end" || u.type === "genai") trayRefresh.restart() }
    }
    Timer { id: trayRefresh; interval: 2000; onTriggered: root.refreshTrayRecent() }

    readonly property string trayState: JSON.stringify({
        connected: App.connected,
        online: App.client.online,
        tooltip: trayTooltip,
        unreviewedAlerts: App.unreviewedAlerts,
        paused: paused,
        pausedUntil: pausedUntil === Infinity ? -1 : pausedUntil,
        // Live video and clips play through the app's local proxy (for this
        // user only), which holds the login.
        cameras: App.cameras.map(c => ({ name: c, title: App.cameraName(c), live: App.liveUrl(c).toString() })),
        recent: trayRecent.map(root.trayItem),
        notifications: trayNotifications
    })
    function trayItem(r) {
        return {
            id: r.id, camera: r.camera, cameraTitle: App.cameraName(r.camera),
            // Frigate's generative AI title, once written, else the labels.
            labels: (r.data && r.data.metadata && r.data.metadata.title) || App.labelsText(r),
            summary: (r.data && r.data.metadata && r.data.metadata.shortSummary) || "",
            threat: (r.data && r.data.metadata && r.data.metadata.potential_threat_level) || 0,
            time: App.time(r.start_time), ago: App.ago(r.start_time),
            start: r.start_time, end: r.end_time || 0,
            severity: r.severity, reviewed: !!r.has_been_reviewed, thumb: trayThumbs[r.id] || "",
            // The camera's recording over the item's span: that endpoint
            // supports range requests, which the player needs to seek;
            // /api/review/<id>/clip.mp4 does not.
            clip: App.media("/api/" + r.camera + "/start/" + Math.floor(r.start_time - 2) + "/end/"
                            + Math.ceil((r.end_time || Date.now() / 1000) + 2) + "/clip.mp4").toString()
        }
    }
    /// What Perch has notified, newest first, for the applet.
    property var trayNotifications: []
    function rememberNotification(entry) {
        trayNotifications = [Object.assign({ at: Date.now() }, entry)].concat(trayNotifications).slice(0, 20)
    }
    onTrayStateChanged: App.client.setTrayState(trayState)

    Connections {
        target: App.client
        function onTrayPolled() { root.appletSeen = root.now = Date.now() }
        function onTrayCommand(name, arg) {
            if (name === "open") root.showMain()
            else if (name === "section") { if (root.sections[arg]) { root.go(arg); root.showMain() } }
            else if (name === "camera") { if (App.cameras.indexOf(arg) >= 0) root.openCamera(arg) }
            else if (name === "review") App.get("/api/review/" + encodeURIComponent(arg), (ok, item) => { if (ok && item && item.id) root.openReview(item) })
            else if (name === "reviewed") { App.markReviewed([arg]); trayRefresh.restart() }
            else if (name === "pause") root.pauseFor(parseInt(arg) || 0)
            else if (name === "resume") root.pausedUntil = 0
        }
    }

    // ---- Notifications -------------------------------------------------------

    property var _notified: ({})

    function notifyReview(u) {
        const item = u.after
        const alert = item.severity === "alert"
        // A new segment, or a detection that became an alert.
        const fresh = u.type === "new" || (alert && u.before && u.before.severity !== "alert")
        if (!fresh || paused || App.isCameraMuted(item.camera))
            return
        if (alert ? !App.settings.notifyAlerts : !App.settings.notifyDetections)
            return
        if (_notified[item.id] === item.severity)
            return
        _notified[item.id] = item.severity
        // The thumbnail is written as the segment starts; give it a moment.
        delayed.createObject(root, { action: () => {
            App.download(App.filePath(item.thumb_path), "", (ok, file) => sendReviewNotification(item, ok ? file : ""))
        } })
    }
    Component {
        id: delayed
        Timer {
            property var action
            interval: 1500; running: true
            onTriggered: { action(); destroy() }
        }
    }

    function sendReviewNotification(item, image) {
        const alert = item.severity === "alert"
        const zones = (item.data && item.data.zones) || []
        const n = reviewNotification.createObject(root, {
            review: item,
            eventId: alert ? "alert" : "detection",
            title: qsTr("%1 · %2").arg(App.labelsText(item)).arg(App.cameraName(item.camera)),
            text: (zones.length ? zones.map(App.labelName).join(", ") + " · " : "") + App.time(item.start_time),
        })
        if (image) n.urls = [new URL(image)]
        n.sendEvent()
        _shown[item.id] = n
        rememberNotification(Object.assign(trayItem(item), { title: n.title, text: n.text, thumb: image || "" }))
    }

    // Notifications still on screen, by review id, so Frigate's generative
    // AI summary can replace their text when it is written, a few seconds
    // after the alert.
    property var _shown: ({})
    function summarizeNotification(item) {
        const meta = item.data && item.data.metadata
        const n = _shown[item.id]
        if (!meta || !meta.title || !n)
            return
        n.title = qsTr("%1 · %2").arg(meta.title).arg(App.cameraName(item.camera))
        n.text = meta.shortSummary || meta.scene || n.text
        if ((meta.potential_threat_level || 0) > 1)
            n.urgency = Notification.CriticalUrgency
        trayNotifications = trayNotifications.map(t => t.id === item.id ? Object.assign({}, t, { title: n.title, text: n.text }) : t)
    }

    Component {
        id: reviewNotification
        Notification {
            id: n
            property var review
            onClosed: delete root._shown[n.review.id]
            componentName: "perch"
            iconName: "dev.johnmerchant.Perch"
            autoDelete: true
            urgency: review && review.severity === "alert" ? Notification.HighUrgency : Notification.NormalUrgency
            defaultAction: NotificationAction {
                label: qsTr("Open")
                onActivated: {
                    App.client.setActivationToken(n.xdgActivationToken)
                    root.openReview(n.review)
                }
            }
            actions: [
                NotificationAction {
                    label: qsTr("Mark Reviewed")
                    onActivated: App.markReviewed([n.review.id])
                }
            ]
        }
    }

    Connections {
        target: App
        function onReviewUpdate(u) {
            if (u.type === "genai") root.summarizeNotification(u.after)
            else root.notifyReview(u)
        }
        function onWatchTriggered(w) {
            if (root.paused || !App.settings.notifyAlerts) return
            const n = watchNotification.createObject(root, {
                camera: w.camera || "",
                title: qsTr("%1: %2").arg(App.cameraName(w.camera || "")).arg(w.condition || qsTr("Watch")),
                text: w.message || w.reasoning || ""
            })
            n.sendEvent()
            root.rememberNotification({ title: n.title, text: n.text, severity: "alert", camera: w.camera || "" })
        }
    }

    // A VLM watch, started from Ask, saw what it was asked to look for.
    Component {
        id: watchNotification
        Notification {
            id: wn
            property string camera
            componentName: "perch"
            eventId: "alert"
            iconName: "dev.johnmerchant.Perch"
            autoDelete: true
            urgency: Notification.HighUrgency
            defaultAction: NotificationAction {
                label: qsTr("Open Camera")
                onActivated: {
                    App.client.setActivationToken(wn.xdgActivationToken)
                    if (App.cameras.indexOf(wn.camera) >= 0) root.openCamera(wn.camera)
                    else root.showMain()
                }
            }
        }
    }

    // Connection lost for a minute, and back.
    property bool _lostNotified: false
    Timer {
        interval: 60000
        running: App.connected && !App.client.online
        onTriggered: {
            if (!App.settings.notifyConnection) return
            root._lostNotified = true
            connectionNotification.createObject(root, {
                title: qsTr("Lost the connection to Frigate"),
                text: qsTr("Perch keeps trying; alerts may be missed until it is back.")
            }).sendEvent()
            root.rememberNotification({ title: qsTr("Lost the connection to Frigate"), text: "", severity: "connection" })
        }
    }
    Connections {
        target: App.client
        function onOnlineChanged() {
            if (App.client.online && root._lostNotified) {
                root._lostNotified = false
                connectionNotification.createObject(root, {
                    title: qsTr("Connected to Frigate again"),
                    text: ""
                }).sendEvent()
                root.rememberNotification({ title: qsTr("Connected to Frigate again"), text: "", severity: "connection" })
            }
        }
    }
    Component {
        id: connectionNotification
        Notification {
            componentName: "perch"
            eventId: "connection"
            iconName: "network-disconnect"
            autoDelete: true
        }
    }
}
