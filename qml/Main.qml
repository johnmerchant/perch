import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Qt.labs.platform as Platform
import org.kde.kirigami as Kirigami
import org.kde.notification
import org.perch

Kirigami.ApplicationWindow {
    id: root

    title: qsTr("Perch")
    width: Kirigami.Units.gridUnit * 64
    height: Kirigami.Units.gridUnit * 40
    minimumWidth: Kirigami.Units.gridUnit * 22
    minimumHeight: Kirigami.Units.gridUnit * 20
    visible: false

    readonly property string iconBase: "qrc:/qt/qml/org/perch/data/icons/hicolor/scalable/apps/"
    property string section: ""
    /// Notifications are paused until this time (ms since epoch); Infinity for good.
    property real pausedUntil: 0
    readonly property bool paused: pausedUntil > Date.now()
    readonly property bool trayInUse: App.settings.showTray && tray.available

    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.ToolBar
    pageStack.globalToolBar.showNavigationButtons: Kirigami.ApplicationHeaderStyle.ShowBackButton
    pageStack.columnView.columnResizeMode: Kirigami.ColumnView.SingleColumn

    // ---- Navigation -------------------------------------------------------

    readonly property var sections: ({
        live: "LivePage.qml", review: "ReviewPage.qml", explore: "ExplorePage.qml",
        history: "HistoryPage.qml", exports: "ExportsPage.qml", system: "SystemPage.qml",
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
    // item ("playback") or tracked object ("event"), the tray popup
    // ("popup"), the date picker, a System tab ("system:logs"), Review's
    // detections ("review:detection"), the export dialog, full screen, the
    // live video grid ("livevideo", which saves that setting: run with a
    // scratch XDG_CONFIG_HOME) or the connect page after signing out
    // ("signout", keeping the saved password); "notify" sends the latest
    // alert as a notification.
    function _testPage() {
        const page = App.client.env("PERCH_PAGE")
        if (page === "") return
        const [kind, arg] = page.split(":")
        if (kind === "camera") openCamera(arg || App.cameras[0])
        else if (kind === "history") openHistory(arg || App.cameras[0], Date.now() / 1000 - 1800)
        else if (kind === "playback") App.get("/api/review?limit=1", (ok, d) => { if (ok && d.length) openReview(d[0]) })
        else if (kind === "event") App.get("/api/events?limit=1", (ok, d) => { if (ok && d.length) openEvent(d[0]) })
        else if (kind === "popup") trayPopup.toggle()
        else if (kind === "datepicker") { go("history"); pageStack.currentItem.pickDate() }
        else if (kind === "system") go("system", { tab: arg || "overview" })
        else if (kind === "review") go("review", { severity: arg || "alert" })
        else if (kind === "export") { go("live"); exportRange(App.cameras[0], Date.now() / 1000 - 600, Date.now() / 1000 - 300) }
        else if (kind === "fullscreen") fullscreen([App.liveUrl(App.cameras[0])], true, 0, 0)
        else if (kind === "livevideo") { App.settings.gridVideo = true; go("live") }
        else if (kind === "signout") { go("settings"); App.client.logout(false); showConnect() }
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

    // ---- Sidebar -----------------------------------------------------------

    globalDrawer: Kirigami.GlobalDrawer {
        id: drawer
        isMenu: false
        modal: !root.wideScreen
        collapsible: true
        enabled: App.connected
        handleVisible: modal && App.connected
        width: Kirigami.Units.gridUnit * 12

        component Section: Kirigami.Action {
            property string name
            checkable: true
            checked: root.section === name
            onTriggered: root.go(name)
        }

        actions: [
            Section { name: "live"; text: qsTr("Live"); icon.name: "camera-web"; shortcut: "Ctrl+1" },
            Section {
                name: "review"; icon.name: "view-media-recent"; shortcut: "Ctrl+2"
                text: App.unreviewedAlerts > 0 ? qsTr("Review (%1)").arg(App.unreviewedAlerts) : qsTr("Review")
            },
            Section { name: "explore"; text: qsTr("Explore"); icon.name: "search"; shortcut: "Ctrl+3" },
            Section { name: "history"; text: qsTr("History"); icon.name: "view-history"; shortcut: "Ctrl+4" },
            Section { name: "exports"; text: qsTr("Exports"); icon.name: "document-export"; shortcut: "Ctrl+5" },
            Section { name: "system"; text: qsTr("System"); icon.name: "computer"; shortcut: "Ctrl+6" },
            Kirigami.Action { separator: true },
            Section { name: "settings"; text: qsTr("Settings"); icon.name: "settings-configure"; shortcut: StandardKey.Preferences },
            Section { name: "about"; text: qsTr("About Perch"); icon.name: "help-about" }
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

    Platform.SystemTrayIcon {
        id: tray
        visible: App.settings.showTray
        icon.source: root.iconBase + (App.unreviewedAlerts > 0 ? "org.perch.Perch-alert.svg" : "org.perch.Perch.svg")
        tooltip: !App.connected ? qsTr("Perch — not connected")
               : App.unreviewedAlerts > 0 ? (App.unreviewedAlerts === 1 ? qsTr("Perch — 1 alert to review") : qsTr("Perch — %1 alerts to review").arg(App.unreviewedAlerts))
               : (App.cameras.length === 1 ? qsTr("Perch — watching 1 camera") : qsTr("Perch — watching %1 cameras").arg(App.cameras.length))
        onActivated: reason => {
            if (reason === Platform.SystemTrayIcon.Trigger) trayPopup.toggle()
            else if (reason === Platform.SystemTrayIcon.MiddleClick) root.visible ? root.hide() : root.showMain()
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
                Platform.MenuItem { text: qsTr("For 30 Minutes"); onTriggered: root.pausedUntil = Date.now() + 30 * 60000 }
                Platform.MenuItem { text: qsTr("For 1 Hour"); onTriggered: root.pausedUntil = Date.now() + 3600000 }
                Platform.MenuItem { text: qsTr("For 8 Hours"); onTriggered: root.pausedUntil = Date.now() + 8 * 3600000 }
                Platform.MenuItem { text: qsTr("Until I Resume"); onTriggered: root.pausedUntil = Infinity }
                Platform.MenuSeparator {}
                Platform.MenuItem { text: qsTr("Resume"); enabled: root.paused; onTriggered: root.pausedUntil = 0 }
            }
            Platform.MenuSeparator {}
            Platform.MenuItem { text: qsTr("Quit"); onTriggered: Qt.quit() }
        }
    }

    TrayPopup {
        id: trayPopup
        paused: root.paused
        onPauseToggled: p => root.pausedUntil = p ? Infinity : 0
        onOpenCamera: camera => root.openCamera(camera)
        onOpenReview: item => root.openReview(item)
        onOpenApp: name => { if (App.connected) root.go(name); root.showMain() }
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
    }

    Component {
        id: reviewNotification
        Notification {
            id: n
            property var review
            componentName: "perch"
            iconName: "org.perch.Perch"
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
        function onReviewUpdate(u) { root.notifyReview(u) }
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
