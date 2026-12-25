pragma ComponentBehavior: Bound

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

    // What is shown, for the task manager, task switcher and Overview. Qt
    // adds "— Perch" to it, but not to "Perch" itself.
    title: (pageStack.currentItem as HistoryPage)?.windowTitle
        || (pageStack.currentItem as LivePage)?.windowTitle
        || (pageStack.currentItem as CameraPage)?.view.caption
        || (pageStack.currentItem as Kirigami.Page)?.title
        || qsTr("Perch")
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
    /// When Perch was last looked at, in the applet's popup or its own
    /// window (ms). The applet asks for attention only for what Perch has
    /// notified since, reviewed or not.
    property real lastOpened: Date.now()
    onActiveChanged: lastOpened = Date.now()
    readonly property bool newNotifications: !active && trayNotifications.length > 0 && trayNotifications[0].at > lastOpened
    // In the tray, once the video and the graphics are gone: give the
    // memory they used back to the system. The live pop-up's too.
    Timer {
        interval: 15000
        running: !root.visible && livePopup.window === null
        onTriggered: App.live.releaseMemory()
    }
    readonly property bool trayInUse: appletHosted || (App.settings.showTray && tray.available)

    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.ToolBar
    pageStack.globalToolBar.showNavigationButtons: Kirigami.ApplicationHeaderStyle.ShowBackButton
    pageStack.columnView.columnResizeMode: Kirigami.ColumnView.SingleColumn

    // ---- Navigation -------------------------------------------------------

    readonly property var sections: ({
        live: "LivePage.qml", review: "ReviewPage.qml", explore: "ExplorePage.qml",
        history: "HistoryPage.qml", exports: "ExportsPage.qml", system: "SystemPage.qml",
        ask: "AskPage.qml", people: "PeoplePage.qml", movement: "MovementPage.qml",
        settings: "SettingsPage.qml", about: "AboutPage.qml"
    })

    // Live is made once and kept, across servers too, as the page in view
    // always was: coming back to it is quick, and leaving it no longer
    // waits for its players to be torn down (they pause while it is
    // hidden). The page stack gives it back here when it is cleared,
    // rather than destroying it.
    Loader {
        id: keptLive
        asynchronous: true
        visible: false
        source: "LivePage.qml"
    }

    function go(name: string, props: var): void {
        if (!App.connected)
            return
        section = name
        pageStack.clear()
        pageStack.push(name === "live" && keptLive.item ? keptLive.item : Qt.resolvedUrl(sections[name]), props || {})
    }
    function showConnect(): void {
        section = ""
        pageStack.clear()
        pageStack.push(Qt.resolvedUrl("ConnectPage.qml"))
    }
    function openCamera(camera: string): void {
        if (section !== "live") go("live")
        pageStack.push(Qt.resolvedUrl("CameraPage.qml"), { camera: camera })
        showMain()
    }
    function openHistory(camera: string, time: real): void {
        go("history", { camera: camera, initialTime: time || 0 })
        showMain()
    }
    function openReview(item: var): void {
        if (section !== "review") go("review", { severity: item.severity })
        pageStack.push(Qt.resolvedUrl("PlaybackPage.qml"), { review: item })
        showMain()
    }
    /// Ask Frigate's AI about a tracked object.
    function askAbout(eventId: string): void {
        App.chat.attachment = eventId
        go("ask")
    }
    function openReviewList(camera: string): void { go("review", { camera: camera }) }
    function openEvent(ev: var): void {
        pageStack.push(Qt.resolvedUrl("EventPage.qml"), { event: ev })
    }
    function openEventId(id: string): void { eventFetch.sendTo("GET", "/api/events/" + id, undefined) }
    FrigateRequest {
        id: eventFetch
        onFinished: eventFetch.ok && eventFetch.result.id ? root.openEvent(eventFetch.result)
                                                         : App.errorRaised(qsTr("That tracked object is gone."))
    }
    FrigateRequest {
        id: reviewFetch
        onFinished: if (reviewFetch.ok && reviewFetch.result.id) root.openReview(reviewFetch.result)
    }
    // For the test hook: the latest of something, then what to do with it.
    FrigateRequest {
        id: latest
        property string kind
        onFinished: {
            const d = latest.ok ? latest.result : []
            if (!d.length) return
            if (latest.kind === "playback") root.openReview(d[0])
            else if (latest.kind === "event") root.openEvent(d[0])
            else if (latest.kind === "movementclip") root.go("movement", { camera: d[0].camera, playing: d[0].id, playingStart: d[0].start_time })
            else if (latest.kind === "eventclip") root.pageStack.push(Qt.resolvedUrl("EventPage.qml"), { event: d[0], showClip: true, clipFrom: 30 })
            else if (latest.kind === "askabout") root.askAbout(d[0].id)
            else if (latest.kind === "similar") root.go("explore", { similarTo: d[0].id, range: 4 })
            else if (latest.kind === "share") root.share("/api/events/" + d[0].id + "/snapshot.jpg", d[0].camera + "-" + d[0].label + ".jpg", "image/jpeg")
            else if (latest.kind === "notify") App.client.announce(d[0])
        }
    }
    function testLatest(kind: string, path: string): void {
        latest.kind = kind
        latest.sendTo("GET", path, undefined)
    }
    // Test hook: PERCH_PAGE opens a section ("review"), a camera
    // ("camera:front"), its history ("history:front"), where its objects
    // went ("movement:front"; "movementclip" plays the latest object's clip
    // there, "eventclip" its clip from 30 s in), the latest review
    // item ("playback") or tracked object ("event", or "event:car" for a
    // label), History's timeline an hour wide with "large" (or "medium",
    // "small") lanes and the preview of a frame ("timeline:<size>"), the
    // date picker, a System tab ("system:logs"), Review's
    // detections ("review:detection"), the export dialog, full screen, the
    // live video grid ("livevideo", which saves that setting: run with a
    // scratch XDG_CONFIG_HOME) or the connect page after signing out
    // ("signout", keeping the saved password); "notify" sends the latest
    // alert as a notification. "ask:<question>" asks Frigate's AI,
    // "askabout" attaches the latest tracked object, "summary" summarises the
    // last day, "share" opens the Share menu for the latest snapshot and
    // "collapsed:<section>" collapses the sidebar. "servers" opens the
    // server menu at the foot of the sidebar, "addserver" the page adding one.
    // "zoom[:steps]" opens the first camera zoomed in, "popout[:camera]" a
    // camera's own window, "livepopup[:camera]" the live pop-up, "detection"
    // the same as something comes into view (which saves that setting; the
    // mock sends one when asked for its state), and "group:<name>" a camera group in Live (which
    // saves that setting). "motionsearch" opens motion search on the first
    // camera ("motionsearch:run" searches at once) and "exports:<case id>"
    // (or "exports:unfiled") one case. "similar" finds objects like the
    // latest one; "people:first" opens the first person, and
    // "people:unknown" the unrecognised faces. "filter:<review or explore>"
    // opens that page's filters, and "label:<label>" Explore's list of one.
    // "captions[:review]" turns captions on (saving that setting) in
    // Explore, by score, or in Review.
    // "talk[:camera]" speaks through a camera (which saves that setting):
    // only a tone, with PERCH_TALK_TONE set.
    // "stream[:camera]" opens a camera with its stream's details (which
    // saves that setting), and
    // "preroll[:camera]" turns pre-roll on for a camera (saving that
    // setting) and plays what it has as soon as there is any.
    function _testPage(): void {
        const page = Array.from(App.client.testPage())
        if (page.length === 0) return
        const kind = page[0], arg = page[1]
        if (kind === "camera") openCamera(arg || App.cameras[0])
        else if (kind === "stream") { App.settings.streamDetails = true; openCamera(arg || App.cameras[0]) }
        else if (kind === "zoom") { openCamera(App.cameras[0]); (pageStack.currentItem as CameraPage).view.zoomPan.zoomBy(Number(arg) || 6) }
        else if (kind === "talk") { App.settings.twoWayTalk = true; openCamera(arg || App.cameras[0]); (pageStack.currentItem as CameraPage).talkDemo = true }
        else if (kind === "popout") { go("live"); App.cameraWindow.createObject(App.client, { camera: arg || App.cameras[0] }) }
        else if (kind === "livepopup") { go("live"); livePopup.popup.toggle(arg || App.cameras[0]) }
        else if (kind === "detection") { App.settings.livePopup = true; App.client.publish("onConnect", ""); go("settings") }
        else if (kind === "group") { App.settings.liveGroup = arg; go("live") }
        else if (kind === "columns") { go("live"); App.settings.liveColumns = Number(arg) }
        else if (kind === "movement") go("movement", { camera: arg || App.cameras[0] })
        else if (kind === "history") openHistory(arg === "all" ? "" : (arg || App.cameras[0]), Date.now() / 1000 - 1800)
        else if (kind === "timeline") {
            openHistory("", Date.now() / 1000 - 1800)
            const history = pageStack.currentItem as HistoryPage
            history.laneSize = arg || "large"
            history.timelineView.zoomTo(3600)
            history.timelineView.hover(App.cameras[0], Date.now() / 1000 - 1500)
        }
        else if (kind === "playback") testLatest(kind, "/api/review?limit=1")
        else if (kind === "event") testLatest(kind, "/api/events?limit=1" + (arg ? "&labels=" + arg : ""))
        else if (kind === "movementclip" || kind === "eventclip") testLatest(kind, "/api/events?limit=1")
        else if (kind === "datepicker") { go("history"); (pageStack.currentItem as HistoryPage).pickDate() }
        else if (kind === "system") go("system", { tab: arg || "overview" })
        else if (kind === "review") go("review", { severity: arg || "alert" })
        else if (kind === "filter") { go(arg || "review"); arg === "explore" ? (pageStack.currentItem as ExplorePage).filterButton.click() : (pageStack.currentItem as ReviewPage).filterButton.click() }
        else if (kind === "label") go("explore", { label: arg })
        else if (kind === "captions") { App.settings.tileCaptions = true; arg === "review" ? go("review") : go("explore", { sort: 2 }) }
        else if (kind === "export") { go("live"); exportRange(App.cameras[0], Date.now() / 1000 - 600, Date.now() / 1000 - 300) }
        else if (kind === "fullscreen") fullscreen(App.client.cameraLiveUrls(App.cameras[0], App.settings.liveStream, true), true, 0, 0, "", App.cameras[0])
        else if (kind === "livevideo") { App.settings.gridVideo = true; go("live") }
        else if (kind === "signout") { go("settings"); App.client.logout(false); showConnect() }
        else if (kind === "ask") { go("ask"); if (arg) (pageStack.currentItem as AskPage).ask(arg) }
        else if (kind === "askabout") testLatest(kind, "/api/events?limit=1")
        else if (kind === "similar") testLatest(kind, "/api/events?limit=1")
        else if (kind === "people") go("people", { show: arg || "" })
        else if (kind === "share") testLatest(kind, "/api/events?limit=1&has_snapshot=1")
        else if (kind === "summary") { go("review"); (pageStack.currentItem as ReviewPage).summarize() }
        else if (kind === "collapsed") { go(arg || "live"); drawer.collapsed = true }
        else if (kind === "notify") testLatest(kind, "/api/review?limit=1&severity=alert")
        else if (kind === "servers") { go("live"); serverSwitcher.menu.popup(serverSwitcher, 0, -serverSwitcher.menu.implicitHeight) }
        else if (kind === "addserver") { showConnect(); const add = pageStack.currentItem as ConnectPage; add.serverId = "" }
        else if (kind === "motionsearch") { go("live"); pageStack.push(Qt.resolvedUrl("MotionSearchPage.qml"), { camera: App.cameras[0], demo: arg === "run" }) }
        else if (kind === "alertrule") { go("settings"); pageStack.push(Qt.resolvedUrl("AlertRulePage.qml"), { key: Number(arg || -1) }) }
        else if (kind === "preroll") { App.settings.preRollCameras = arg || App.cameras[0]; App.settings.preRoll = true; pageStack.push(Qt.resolvedUrl("PreRollPage.qml"), { camera: arg || App.cameras[0] }) }
        else if (kind === "settings") { go(kind); (pageStack.currentItem as SettingsPage).atEnd = arg === "end" }
        else if (kind === "exports" && arg) go("exports", { initialFilter: arg === "unfiled" ? "unassigned" : arg })
        else go(kind)
    }

    function exportRange(camera: string, start: real, end: real): void {
        exportDialog.camera = camera
        exportDialog.start = start
        exportDialog.end = end
        exportDialog.open()
    }
    /// `subject` is what a recording shows, or "" for live video.
    function fullscreen(sources: var, live: bool, startTime: real, position: real, subject: string, camera: string): void {
        // Parented to the window, or the garbage collector may take it.
        const view = fullscreenComponent.createObject(root, { sources: sources, live: live, startTime: startTime, position: position, recordingOf: subject, recordingCamera: camera }) as FullscreenVideo
        view.show()
    }

    // Share a file from Frigate through KDE's Share menu (Purpose).
    function share(path: string, name: string, mimeType: string): void { shareDialog.share(path, name, mimeType) }
    ShareDialog { id: shareDialog }

    // Save a file from Frigate where the user chooses.
    property string _savePath: ""
    function saveFile(path: string, suggestedName: string): void {
        _savePath = path
        saveDialog.selectedFile = saveDialog.currentFolder + "/" + suggestedName
        saveDialog.open()
    }
    FileDialog {
        id: saveDialog
        fileMode: FileDialog.SaveFile
        currentFolder: Platform.StandardPaths.writableLocation(Platform.StandardPaths.DownloadLocation)
        onAccepted: {
            saving.dest = selectedFile.toString()
            saving.start()
        }
    }
    FrigateDownload {
        id: saving
        path: root._savePath
        onFinished: saving.ok
            ? root.showPassiveNotification(qsTr("Saved %1").arg(App.client.fileName(saving.dest)), "short",
                                           qsTr("Open"), () => Qt.openUrlExternally(saving.url))
            : App.errorRaised(qsTr("Could not save: %1").arg(saving.error))
    }

    ExportDialog { id: exportDialog }

    // Clips and pictures dragged out of the window (see ClipDrag).
    readonly property alias dragOut: dragOut
    DragOut { id: dragOut }
    Component { id: fullscreenComponent; FullscreenVideo {} }

    // ---- Window -------------------------------------------------------------

    function showMain(): void {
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

    Shortcut { sequences: [StandardKey.Quit]; onActivated: Qt.quit() }
    // F5: reload the page shown, if it can.
    Shortcut {
        sequence: "F5"
        onActivated: {
            const page = root.pageStack.currentItem
            if (page instanceof ReviewPage) (page as ReviewPage).reload()
            else if (page instanceof ExplorePage) (page as ExplorePage).reload()
            else if (page instanceof ExportsPage) (page as ExportsPage).library.reload()
            else if (page instanceof HistoryPage) (page as HistoryPage).reload()
        }
    }

    Connections {
        target: App
        function onErrorRaised(message: string): void { root.showPassiveNotification(message, "long") }
        function onNoticeRaised(message: string): void { root.showPassiveNotification(message) }
    }
    Connections {
        target: App.client
        function onActivationRequested(token: string): void {
            App.client.setActivationToken(token)
            root.showMain()
        }
    }

    Connections {
        target: App.client
        function onConnectedChanged(): void {
            if (App.client.connected) {
                if (root.section === "") root.go("live")
                root._testPage()
            } else if (App.client.needsLogin) {
                root.showConnect()
            }
        }
    }

    Component.onCompleted: {
        App.window = root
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
    // Only when Frigate recognises faces.
    Section {
        id: peopleAction; name: "people"; text: qsTr("People"); icon.name: "user-identity"
        visible: App.client.faceRecognition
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
        checked: App.gridVideo
        onToggled: App.settings.gridVideo = App.saver.switched(App.settings.gridVideo, checked)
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
            ServersMenu { title: qsTr("&Servers") }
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
            Controls.MenuItem { action: peopleAction; visible: App.client.faceRecognition; height: visible ? implicitHeight : 0 }
            Controls.MenuSeparator {}
            Controls.Menu {
                title: qsTr("Cameras")
                enabled: App.connected
                Repeater {
                    model: App.cameras
                    Controls.MenuItem {
                        required property string modelData
                        text: App.client.cameraName(modelData)
                        icon.name: "camera-web"
                        onTriggered: root.openCamera(modelData)
                    }
                }
            }
            Controls.Menu {
                title: qsTr("Movement")
                enabled: App.connected
                Repeater {
                    model: App.cameras
                    Controls.MenuItem {
                        required property string modelData
                        text: App.client.cameraName(modelData)
                        icon.name: "draw-path"
                        onTriggered: { root.go("movement", { camera: modelData }); root.showMain() }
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

    function pauseFor(minutes: int): void {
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

        // The server in use, to switch to another.
        footer: Controls.ToolBar {
            position: Controls.ToolBar.Footer
            visible: App.client.serverCount > 0
            contentItem: ServerSwitcher { id: serverSwitcher; collapsed: drawer.collapsed }
        }

        actions: [
            liveAction, reviewAction, exploreAction, historyAction, exportsAction, systemAction,
            askAction, peopleAction, separatorAction, settingsAction, aboutAction
        ]
    }

    // Above every page: a lost connection, and a newer Perch.
    header: Item {
        id: banners
        implicitHeight: bannerColumn.implicitHeight
        ColumnLayout {
            id: bannerColumn
            // Kirigami shifts the header by the sidebar's width, whether or
            // not Qt has: from the window's edge, wherever that leaves it.
            x: -banners.parent.mapToItem(null, banners.x, 0).x
            width: root.width
            spacing: 0
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                type: Kirigami.MessageType.Warning
                visible: App.connected && !App.client.online && lostTimer.elapsed
                text: qsTr("Lost the connection to Frigate. Reconnecting…")
                icon.name: "network-disconnect"
            }
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                visible: App.settings.updateCheck && App.updates.available !== "" && App.updates.available !== App.settings.updateSkipped
                text: qsTr("Perch %1 is available. You have %2.").arg(App.updates.available).arg(Application.version)
                icon.name: "update-none"
                actions: [
                    Kirigami.Action {
                        icon.name: "internet-services"
                        text: qsTr("What's New")
                        onTriggered: Qt.openUrlExternally(App.updates.page())
                    },
                    Kirigami.Action {
                        icon.name: "dialog-cancel"
                        text: qsTr("Skip This Version")
                        onTriggered: App.settings.updateSkipped = App.updates.available
                    }
                ]
            }
        }
    }
    Timer {
        id: lostTimer
        property bool elapsed: false
        interval: 5000
        running: App.connected && !App.client.online
        // Not as it stops: it does that by itself after triggering.
        onRunningChanged: if (running) elapsed = false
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
        // A double click comes as two: the second leaves the window shown.
        property real shownAt: 0
        onActivated: reason => {
            if (reason !== Platform.SystemTrayIcon.Trigger && reason !== Platform.SystemTrayIcon.MiddleClick)
                return
            if (!root.visible || !root.active) {
                tray.shownAt = Date.now()
                root.showMain()
            } else if (Date.now() - tray.shownAt > Application.styleHints.mouseDoubleClickInterval) {
                root.hide()
            }
        }
        menu: Platform.Menu {
            id: trayMenu
            Platform.MenuItem { text: qsTr("Open Perch"); onTriggered: root.showMain() }
            Platform.MenuItem {
                text: App.unreviewedAlerts > 0 ? (App.unreviewedAlerts === 1 ? qsTr("Review 1 Alert") : qsTr("Review %1 Alerts").arg(App.unreviewedAlerts)) : qsTr("Review")
                enabled: App.connected
                onTriggered: { root.go("review"); root.showMain() }
            }
            // No submenus: with the tray's D-Bus menu, Qt hands a submenu
            // of another kind to QDBusPlatformMenuItem::setMenu, which
            // writes past it and corrupts the heap (a crash at start-up,
            // now and then). So cameras and pausing sit in the menu itself.
            Platform.MenuSeparator {}
            Instantiator {
                model: App.connected ? App.cameras : []
                delegate: Platform.MenuItem {
                    required property string modelData
                    text: App.client.cameraName(modelData)
                    onTriggered: root.openCamera(modelData)
                }
                // After Open Perch, Review and the separator.
                onObjectAdded: (index, object) => trayMenu.insertItem(index + 3, object)
                onObjectRemoved: (index, object) => trayMenu.removeItem(object)
            }
            Platform.MenuSeparator {}
            Platform.MenuItem { text: qsTr("Pause Notifications for 30 Minutes"); visible: !root.paused; onTriggered: root.pauseFor(30) }
            Platform.MenuItem { text: qsTr("Pause Notifications for 1 Hour"); visible: !root.paused; onTriggered: root.pauseFor(60) }
            Platform.MenuItem { text: qsTr("Pause Notifications for 8 Hours"); visible: !root.paused; onTriggered: root.pauseFor(480) }
            Platform.MenuItem { text: qsTr("Pause Notifications Until I Resume"); visible: !root.paused; onTriggered: root.pauseFor(0) }
            Platform.MenuItem { text: qsTr("Resume Notifications"); visible: root.paused; onTriggered: root.pausedUntil = 0 }
            Platform.MenuSeparator {}
            Platform.MenuItem { text: qsTr("Quit"); onTriggered: Qt.quit() }
        }
    }

    // The number of alerts to review on the task manager's icon: all, or
    // those since Perch was last looked at.
    Binding { target: App.client; property: "alertsSince"; value: App.settings.taskBadge && App.settings.badgeNewOnly ? root.lastOpened / 1000 : 0 }
    TaskBadge {
        count: !App.settings.taskBadge || !App.connected ? 0
            : !App.settings.badgeNewOnly ? App.unreviewedAlerts
            : root.active ? 0 : App.client.newAlerts
        windowShown: root.visible
    }

    readonly property string trayTooltip: healthMonitor.problemSummary !== "" ? healthMonitor.problemSummary
        : !App.connected ? qsTr("Not connected")
        : !App.client.online ? qsTr("Reconnecting…")
        : App.unreviewedAlerts > 0 ? (App.unreviewedAlerts === 1 ? qsTr("1 alert to review") : qsTr("%1 alerts to review").arg(App.unreviewedAlerts))
        : (App.cameras.length === 1 ? qsTr("Watching 1 camera") : qsTr("Watching %1 cameras").arg(App.cameras.length))

    // What the applet shows: published to the app's Rust side, which adds
    // camera snapshots and answers the applet. Rust keeps the day's review
    // items (the applet's timeline) up to date; their times are added here,
    // in the user's locale.
    Timer { interval: 60000; running: App.connected; repeat: true; onTriggered: App.client.refreshTray() }
    Binding { target: App.client; property: "notificationsPaused"; value: root.paused }
    function withTimes(item: var): var {
        return Object.assign({ time: App.time(item.start), ago: App.ago(item.start) }, item)
    }

    readonly property string trayState: JSON.stringify({
        connected: App.connected,
        online: App.client.online,
        tooltip: trayTooltip,
        unreviewedAlerts: App.unreviewedAlerts,
        newNotifications: newNotifications,
        paused: paused,
        pausedUntil: pausedUntil === Infinity ? -1 : pausedUntil,
        // Live video and clips play through the app's local proxy (for this
        // user only), which holds the login.
        cameras: App.connected ? App.client.trayCameras(App.cameras, App.settings.liveStream) : [],
        recent: App.connected ? Array.from(App.client.trayRecent).map(root.withTimes) : [],
        notifications: trayNotifications
    })
    /// What Perch has notified, newest first, for the applet.
    property var trayNotifications: []
    function rememberNotification(entry: var): void {
        trayNotifications = [Object.assign({ at: Date.now() }, entry)].concat(trayNotifications).slice(0, 20)
    }
    onTrayStateChanged: App.client.setTrayState(trayState)

    // What the lock screen may show: nothing, unless Settings says so.
    readonly property list<string> lockScreenCameras: App.connected && App.settings.lockScreen
        ? App.client.lockScreenCameras(App.settings.lockScreenCameras, App.cameras) : []
    onLockScreenCamerasChanged: App.client.allowOnLockScreen(lockScreenCameras)

    Connections {
        target: App.client
        function onTrayPolled(expanded: bool): void {
            root.appletSeen = root.now = Date.now()
            if (expanded) root.lastOpened = root.now
        }
        function onTrayCommand(name: string, arg: string): void {
            if (name === "open") root.showMain()
            else if (name === "section") { if (root.sections[arg]) { root.go(arg); root.showMain() } }
            else if (name === "camera") { if (App.cameras.indexOf(arg) >= 0) root.openCamera(arg) }
            else if (name === "history") { if (App.cameras.indexOf(arg) >= 0) root.openHistory(arg, 0) }
            else if (name === "event") { if (App.connected) { root.openEventId(arg); root.showMain() } }
            else if (name === "review") reviewFetch.sendTo("GET", "/api/review/" + encodeURIComponent(arg), undefined)
            else if (name === "reviewed") App.client.markReviewed([arg])
            else if (name === "pause") root.pauseFor(parseInt(arg) || 0)
            else if (name === "resume") root.pausedUntil = 0
            else if (name === "popup") { if (App.cameras.indexOf(arg) >= 0) livePopup.popup.toggle(arg) }
            else if (name === "toggle") root.active ? root.hide() : root.showMain()
            else if (name === "pausetoggle") {
                const resumed = root.paused
                resumed ? root.pausedUntil = 0 : root.pauseFor(0)
                // Said on screen: a key gives no other sign.
                const note = pauseNotification.createObject(root, {
                    title: resumed ? qsTr("Notifications are on again") : qsTr("Notifications are paused until you resume them")
                }) as Notification
                note.sendEvent()
            }
        }
    }

    // The live pop-up on detection, or from the command line and shortcuts.
    LivePopupHost {
        id: livePopup
        paused: root.paused
        onNotify: root._shown[popup.offered]?.sendEvent()
        onTaken: {
            root._shown[popup.offered]?.destroy()
            delete root._shown[popup.offered]
        }
    }

    Component {
        id: pauseNotification
        Notification { componentName: "perch"; eventId: "paused"; iconName: "dev.johnmerchant.Perch"; autoDelete: true }
    }

    // Keys that work in any window, while turned on (Settings).
    readonly property GlobalShortcuts shortcuts: GlobalShortcuts {
        cameras: App.client.cameras
        cameraNames: App.client.cameraNames(App.client.cameras)
        cameraText: qsTr("Show or Hide %1 in a Corner")
        showText: qsTr("Show or Hide Perch")
        pauseText: qsTr("Pause or Resume Notifications")
        active: App.settings.globalShortcuts
        onPressed: {
            App.client.setActivationToken(token)
            App.client.trayCommand(command, argument)
        }
    }

    // Results in KRunner and the application launcher; choosing one is a
    // command, as the tray's are.
    KRunnerResults {
        id: krunner
        enabled: App.settings.krunner
        cameras: App.client.cameras
        titles: App.client.cameraNames(App.client.cameras)
        labels: App.client.labels
        timeFormat: Qt.locale().timeFormat(Locale.ShortFormat)
        dateFormat: Qt.locale().dateFormat(Locale.ShortFormat)
        onChosen: {
            App.client.setActivationToken(krunner.token)
            App.client.trayCommand(krunner.command, krunner.argument)
        }
    }

    // ---- Notifications -------------------------------------------------------

    // Rust decides what deserves a notification (App.client.notifyReview).
    function sendReviewNotification(item: var, image: string, thumb: string): void {
        const alert = item.severity === "alert"
        const zones = (item.data && item.data.zones) || []
        const n = reviewNotification.createObject(root, {
            review: item,
            eventId: alert ? "alert" : "detection",
            title: qsTr("%1 · %2").arg((App.client.labelsText(item) || qsTr("Motion"))).arg(App.client.cameraName(item.camera)),
            // No time: the popup shows as it happens.
            text: App.client.labelNamesText(zones),
        }) as Notification
        if (image) n.urls = [new URL(image)]
        _shown[item.id] = n
        // Sent at once, unless the live pop-up may show it instead.
        livePopup.popup.offer(item, n.title)
        rememberNotification(Object.assign(withTimes(App.client.trayItem(item, thumb)), { title: n.title, text: n.text }))
    }

    // Notifications still on screen, by review id, so Frigate's generative
    // AI summary can replace their text when it is written, a few seconds
    // after the alert.
    property var _shown: ({})
    function summarizeNotification(item: var): void {
        const meta = item.data && item.data.metadata
        const n = _shown[item.id]
        if (!meta || !meta.title)
            return
        const title = qsTr("%1 · %2").arg(meta.title).arg(App.client.cameraName(item.camera))
        const text = meta.shortSummary || meta.scene || ""
        if (n) {
            n.title = title
            n.text = text || n.text
            if ((meta.potential_threat_level || 0) > 1)
                n.urgency = Notification.CriticalUrgency
        }
        // The live pop-up may have shown it in the notification's place.
        trayNotifications = trayNotifications.map(t => t.id === item.id ? Object.assign({}, t, { title: title, text: text || t.text }) : t)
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
            readonly property int preRollClip: App.preRoll.clipFor(review ? review.id : "", App.preRoll.revision)
            defaultAction: NotificationAction {
                label: qsTr("Open")
                onActivated: {
                    App.client.setActivationToken(n.xdgActivationToken)
                    root.openReview(n.review)
                }
            }
            actions: preRollClip !== 0 ? [preRollAction, reviewedAction] : [reviewedAction]
            readonly property NotificationAction reviewedAction: NotificationAction {
                label: qsTr("Mark Reviewed")
                onActivated: App.client.markReviewed([n.review.id])
            }
            readonly property NotificationAction preRollAction: NotificationAction {
                label: qsTr("What Led Up to This")
                onActivated: {
                    App.client.setActivationToken(n.xdgActivationToken)
                    root.pageStack.push(Qt.resolvedUrl("PreRollPage.qml"), { camera: n.review.camera, kept: n.preRollClip })
                    root.showMain()
                }
            }
        }
    }

    Connections {
        target: App.client
        function onNotifyReview(item: var, image: string, thumb: string): void { root.sendReviewNotification(item, image, thumb) }
        function onReviewUpdate(u: var): void { if (u.type === "genai") root.summarizeNotification(u.after) }
        function onWatchTriggered(w: var): void {
            if (root.paused || !App.settings.notifyAlerts) return
            const n = watchNotification.createObject(root, {
                camera: w.camera || "",
                title: qsTr("%1: %2").arg(App.client.cameraName(w.camera || "")).arg(w.condition || qsTr("Watch")),
                text: w.message || w.reasoning || ""
            }) as Notification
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

    // Is Frigate still watching? The server's health, read from Frigate
    // while Perch runs, for the System page, and what is wrong with it or
    // its cameras. Rust decides what to tell, and when (watch::Watch).
    readonly property FrigateHealth health: FrigateHealth {
        id: healthMonitor
        configJson: App.client.configJson
        cameraState: App.client.cameraState
        pushedStats: App.client.stats
        connected: App.connected
        online: App.client.online
        needsLogin: App.client.needsLogin
        unattended: App.settings.serverUrl !== "" && !root.visible
        watching: App.settings.healthWatch
        watchServer: App.settings.notifyConnection
        watchFrames: App.settings.notifyCameraOffline
        watchCovered: App.settings.watchCovered
        watchMoved: App.settings.watchMoved
        watchIgnored: App.settings.watchIgnored
        watchMinutes: App.settings.watchMinutes
        lowStorageGb: App.settings.notifyLowStorage ? App.settings.lowStorageGb : 0
        paused: root.paused
        onNotice: {
            const storage = healthMonitor.noticeKind === "storage"
            const note = healthNotification.createObject(root, {
                title: storage ? qsTr("Storage for recordings is low") : healthMonitor.noticeTitle,
                text: storage ? qsTr("%1 free. Frigate removes the oldest recordings when it runs out.").arg(App.bytes(healthMonitor.noticeFree)) : healthMonitor.noticeText,
                iconName: storage ? "drive-harddisk" : healthMonitor.noticeIcon,
                eventId: healthMonitor.noticeKind === "server" ? "connection" : "health",
                tab: healthMonitor.noticeKind,
                moved: storage ? "" : healthMonitor.noticeMoved
            }) as Notification
            note.sendEvent()
            root.rememberNotification({ title: note.title, text: note.text, severity: "connection" })
        }
    }
    // Started in the tray before the server, or the network, was up.
    Timer {
        interval: 60000
        repeat: true
        running: healthMonitor.unattended && healthMonitor.watching && healthMonitor.watchServer
            && !App.connected && !App.client.busy && !App.client.needsLogin
        onTriggered: App.client.connectToServer()
    }
    Component {
        id: healthNotification
        Notification {
            id: hn
            property string tab
            property string moved
            componentName: "perch"
            autoDelete: true
            defaultAction: NotificationAction {
                label: hn.tab === "server" ? qsTr("Open Perch") : qsTr("Open System")
                onActivated: {
                    App.client.setActivationToken(hn.xdgActivationToken)
                    if (hn.tab !== "server") root.go("system", { tab: hn.tab })
                    root.showMain()
                }
            }
            actions: hn.moved === "" ? [] : [acceptView]
            readonly property NotificationAction acceptView: NotificationAction {
                label: qsTr("Keep New View")
                onActivated: healthMonitor.acceptView(hn.moved)
            }
        }
    }
}
