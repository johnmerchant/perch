// Perch in the system tray: each camera's picture and live video, the
// day's timeline of alerts and detections with their clips, and what Perch
// has notified, all without opening the app. The applet holds no session:
// it asks the app with `perch --tray-status` and acts through
// `perch --tray <command>`, which the app answers only for its own user
// (src/instance.rs). Video plays from the app's local proxy, whose
// addresses come in that same status. Arguments are checked here and again
// in the app.
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami
import "."

PlasmoidItem {
    id: root

    // The app, as installed; packages put its absolute path here, since
    // plasmashell's PATH need not have it.
    readonly property string perch: "@PERCH@".indexOf("@") === 0 ? "perch" : "@PERCH@"

    property var status: null
    readonly property bool running: !!status && status.running === true
    readonly property bool connected: running && status.connected === true
    readonly property int alerts: connected ? (status.unreviewedAlerts || 0) : 0
    readonly property var cameras: connected && status.cameras ? status.cameras : []
    readonly property var recent: connected && status.recent ? status.recent : []
    readonly property var notifications: running && status.notifications ? status.notifications : []
    property real now: Date.now() / 1000

    // In the tray while Perch runs. It asks for attention (Plasma pulses the
    // icon) only for what Perch has notified since the popup or the app was
    // last open; alerts still to review have the icon's red dot.
    Plasmoid.status: !running ? PlasmaCore.Types.PassiveStatus
        : status.newNotifications === true && !expanded ? PlasmaCore.Types.NeedsAttentionStatus
        : PlasmaCore.Types.ActiveStatus
    Plasmoid.icon: "dev.johnmerchant.Perch-symbolic"

    toolTipMainText: i18n("Perch")
    toolTipSubText: !status ? "" : !running ? i18n("Not running") : (status.tooltip || "")

    // ---- Talking to the app ----------------------------------------------------

    readonly property string statusCommand: perch + " --tray-status"
    readonly property string expandedStatusCommand: perch + " --tray-status expanded"

    function refresh() { exec.connectSource(expanded ? expandedStatusCommand : statusCommand) }

    function valid(arg) { return /^[A-Za-z0-9_.:-]{0,128}$/.test(arg) }

    function command(name, arg) {
        arg = arg === undefined ? "" : String(arg)
        if (!valid(arg)) return
        exec.connectSource(perch + " --tray " + name + (arg ? " " + arg : ""))
    }

    /// An action that opens the app: the popup closes.
    function openInApp(name, arg) {
        command(name, arg)
        root.expanded = false
    }

    function start() {
        exec.connectSource(perch)
        root.expanded = false
    }

    function cameraItems(camera) { return recent.filter(r => r.camera === camera) }
    /// How long ago `ts` was, by the applet's own clock: the app's word for
    /// it is from when the item last changed.
    function ago(ts) {
        const s = now - ts
        return s < 60 ? i18n("just now")
            : s < 3600 ? i18n("%1 min ago", Math.floor(s / 60))
            : i18n("%1 h ago", Math.floor(s / 3600))
    }
    /// The camera to watch live for an item still going on, or null. A
    /// notification is a copy from when it was sent: the day's items know.
    function ongoing(item) {
        const now = recent.find(r => r.id === item.id)
        return now && now.end === 0 ? cameraOf(now.camera) : null
    }
    function cameraOf(name) { return cameras.find(c => c.name === name) || null }

    P5Support.DataSource {
        id: exec
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            disconnectSource(source)
            if (source !== root.statusCommand && source !== root.expandedStatusCommand) {
                if (source !== root.perch) refreshSoon.restart()
                return
            }
            try {
                root.status = JSON.parse(data.stdout)
            } catch (e) {
                root.status = { running: false }
            }
            root.now = Date.now() / 1000
        }
    }

    Timer {
        interval: root.expanded ? 3000 : 10000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.refresh()
    }
    Timer { id: refreshSoon; interval: 500; onTriggered: root.refresh() }
    onExpandedChanged: refresh()

    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            text: i18n("Open Perch")
            icon.name: "dev.johnmerchant.Perch"
            onTriggered: root.running ? root.command("open") : root.start()
        },
        PlasmaCore.Action {
            text: i18n("Review Alerts")
            icon.name: "view-media-recent"
            enabled: root.connected
            onTriggered: root.command("section", "review")
        },
        PlasmaCore.Action {
            text: root.connected && root.status.paused ? i18n("Resume Notifications") : i18n("Pause Notifications for 1 Hour")
            icon.name: root.connected && root.status.paused ? "notifications" : "notifications-disabled"
            enabled: root.connected
            onTriggered: root.status.paused ? root.command("resume") : root.command("pause", 60)
        }
    ]

    // ---- The icon --------------------------------------------------------------

    compactRepresentation: MouseArea {
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        onClicked: mouse => {
            if (mouse.button === Qt.MiddleButton) root.running ? root.command("open") : root.start()
            else root.expanded = !root.expanded
        }
        // The first click has opened the popup, at once; this closes it.
        onDoubleClicked: mouse => {
            if (mouse.button === Qt.LeftButton) root.running ? root.openInApp("open") : root.start()
        }

        TrayIcon {
            anchors.fill: parent
            alert: root.alerts > 0
            inactive: !root.connected
            tooltip: root.toolTipSubText
        }
    }

    // ---- The popup -------------------------------------------------------------

    fullRepresentation: PlasmaExtras.Representation {
        id: popup
        Layout.minimumWidth: Kirigami.Units.gridUnit * 22
        Layout.minimumHeight: Kirigami.Units.gridUnit * 24
        Layout.preferredWidth: Kirigami.Units.gridUnit * 26
        Layout.preferredHeight: Kirigami.Units.gridUnit * 34
        collapseMarginsHint: true

        // Back to the start whenever the popup closes.
        Connections {
            target: root
            function onExpandedChanged() { if (!root.expanded) stack.pop(null) }
        }

        header: PlasmaExtras.PlasmoidHeading {
            RowLayout {
                anchors.fill: parent
                spacing: Kirigami.Units.smallSpacing

                PlasmaComponents3.ToolButton {
                    visible: stack.depth > 1
                    icon.name: "go-previous"
                    text: i18n("Back")
                    display: PlasmaComponents3.AbstractButton.IconOnly
                    onClicked: stack.pop()
                    PlasmaComponents3.ToolTip { text: parent.text }
                }
                Kirigami.Heading {
                    Layout.fillWidth: true
                    level: 1
                    text: stack.currentItem && stack.currentItem.title ? stack.currentItem.title : i18n("Perch")
                    elide: Text.ElideRight
                }
                PlasmaComponents3.ToolButton {
                    visible: root.connected
                    checkable: true
                    checked: root.connected && root.status.paused
                    icon.name: checked ? "notifications-disabled" : "notifications"
                    text: checked ? i18n("Notifications paused") : i18n("Pause notifications")
                    display: PlasmaComponents3.AbstractButton.IconOnly
                    onClicked: checked ? root.command("pause", 0) : root.command("resume")
                    PlasmaComponents3.ToolTip { text: parent.text }
                }
                PlasmaComponents3.ToolButton {
                    visible: root.running
                    icon.name: "window"
                    text: stack.currentItem && stack.currentItem.openText ? stack.currentItem.openText : i18n("Open Perch")
                    display: PlasmaComponents3.AbstractButton.IconOnly
                    onClicked: stack.currentItem && stack.currentItem.openInApp ? stack.currentItem.openInApp() : root.openInApp("open")
                    PlasmaComponents3.ToolTip { text: parent.text }
                }
            }
        }

        QQC2.StackView {
            id: stack
            anchors.fill: parent
            visible: root.connected
            initialItem: home
        }

        PlasmaExtras.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: !root.connected
            iconName: !root.running ? "dev.johnmerchant.Perch" : "network-disconnect"
            text: !root.status ? i18n("Asking Perch…")
                : !root.running ? i18n("Perch is not running")
                : i18n("Perch is not connected to Frigate")
            helpfulAction: Kirigami.Action {
                enabled: !!root.status
                icon.name: "dev.johnmerchant.Perch"
                text: root.running ? i18n("Open Perch") : i18n("Start Perch")
                onTriggered: root.running ? root.openInApp("open") : root.start()
            }
        }

        // ---- Home: cameras, then the timeline or the notifications ------------

        Component {
            id: home
            ColumnLayout {
                spacing: 0

                GridLayout {
                    Layout.fillWidth: true
                    Layout.margins: Kirigami.Units.smallSpacing
                    columns: root.cameras.length > 1 ? 2 : 1
                    columnSpacing: Kirigami.Units.smallSpacing
                    rowSpacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: root.cameras
                        PlasmaComponents3.ItemDelegate {
                            id: camera
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.preferredHeight: width * 9 / 16
                            padding: 0
                            onClicked: stack.push(cameraPage, { camera: modelData.name })
                            Accessible.name: modelData.title
                            PlasmaComponents3.ToolTip { text: i18n("Watch %1 live", camera.modelData.title) }

                            contentItem: Item {
                                clip: true
                                Rectangle { anchors.fill: parent; color: "black"; radius: Kirigami.Units.cornerRadius }
                                Image {
                                    anchors.fill: parent
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: true
                                    cache: false
                                    retainWhileLoading: true
                                    // The time makes each new picture a new URL.
                                    source: camera.modelData.snapshot
                                        ? camera.modelData.snapshot + "#" + camera.modelData.snapshotTime : ""
                                }
                                Rectangle {
                                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                                    height: name.implicitHeight + Kirigami.Units.smallSpacing * 2
                                    gradient: Gradient {
                                        GradientStop { position: 0; color: "transparent" }
                                        GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.6) }
                                    }
                                }
                                PlasmaComponents3.Label {
                                    id: name
                                    anchors { left: parent.left; bottom: parent.bottom; margins: Kirigami.Units.smallSpacing }
                                    text: camera.modelData.title
                                    color: "white"
                                    font: Kirigami.Theme.smallFont
                                }
                                Kirigami.Icon {
                                    anchors { right: parent.right; bottom: parent.bottom; margins: Kirigami.Units.smallSpacing }
                                    width: Kirigami.Units.iconSizes.small; height: width
                                    source: "media-playback-start"
                                    color: "white"
                                    isMask: true
                                    visible: camera.hovered
                                }
                            }
                        }
                    }
                }

                PlasmaComponents3.TabBar {
                    id: tabs
                    Layout.fillWidth: true
                    PlasmaComponents3.TabButton {
                        text: root.alerts > 0 ? i18n("Timeline (%1)", root.alerts) : i18n("Timeline")
                    }
                    PlasmaComponents3.TabButton {
                        text: i18n("Notifications")
                    }
                }

                PlasmaComponents3.ScrollView {
                    id: scroll
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentWidth: availableWidth
                    PlasmaComponents3.ScrollBar.horizontal.policy: PlasmaComponents3.ScrollBar.AlwaysOff

                    ColumnLayout {
                        width: scroll.availableWidth
                        spacing: 0

                        // Timeline: a strip per camera, then every item.
                        ColumnLayout {
                            visible: tabs.currentIndex === 0
                            Layout.fillWidth: true
                            Layout.margins: Kirigami.Units.smallSpacing
                            spacing: Kirigami.Units.smallSpacing
                            Repeater {
                                model: root.cameras
                                ColumnLayout {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    spacing: 2
                                    PlasmaComponents3.Label {
                                        text: modelData.title
                                        font: Kirigami.Theme.smallFont
                                        opacity: 0.8
                                    }
                                    TimelineStrip {
                                        Layout.fillWidth: true
                                        items: root.cameraItems(modelData.name)
                                        now: root.now
                                        onPicked: item => stack.push(clipPage, { item: item })
                                    }
                                }
                            }
                        }
                        Repeater {
                            model: tabs.currentIndex === 0 ? root.recent : []
                            ItemRow {
                                required property var modelData
                                Layout.fillWidth: true
                                item: modelData
                                shown: root.expanded
                                subtitle: modelData.cameraTitle + " · " + root.ago(modelData.start)
                                liveUrl: root.ongoing(modelData)?.live ?? ""
                                liveAspect: root.ongoing(modelData)?.aspect ?? 0
                                onOpened: item => stack.push(clipPage, { item: item })
                                onMarkReviewed: id => root.command("reviewed", id)
                            }
                        }
                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            Layout.margins: Kirigami.Units.largeSpacing
                            visible: tabs.currentIndex === 0 && root.recent.length === 0
                            horizontalAlignment: Text.AlignHCenter
                            text: i18n("Nothing in the last day")
                            opacity: 0.7
                        }

                        // Notifications: what Perch announced.
                        Repeater {
                            model: tabs.currentIndex === 1 ? root.notifications : []
                            ItemRow {
                                required property var modelData
                                Layout.fillWidth: true
                                item: modelData
                                shown: root.expanded
                                liveUrl: root.ongoing(modelData)?.live ?? ""
                                liveAspect: root.ongoing(modelData)?.aspect ?? 0
                                title: modelData.title || ""
                                subtitle: new Date(modelData.at).toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
                                    + (modelData.severity !== "connection" && modelData.text ? " · " + modelData.text : "")
                                onOpened: item => stack.push(clipPage, { item: item })
                                onMarkReviewed: id => root.command("reviewed", id)
                            }
                        }
                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            Layout.margins: Kirigami.Units.largeSpacing
                            visible: tabs.currentIndex === 1 && root.notifications.length === 0
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.Wrap
                            text: i18n("No notifications since Perch started")
                            opacity: 0.7
                        }
                    }
                }
            }
        }

        // ---- A camera: live video and its day ---------------------------------

        Component {
            id: cameraPage
            ColumnLayout {
                id: page
                property string camera
                readonly property var info: root.cameraOf(camera)
                readonly property string title: info ? info.title : camera
                readonly property string openText: i18n("Open %1 in Perch", title)
                function openInApp() { root.openInApp("camera", camera) }
                spacing: Kirigami.Units.smallSpacing

                VideoPreview {
                    Layout.fillWidth: true
                    Layout.preferredHeight: heightFor(width)
                    Layout.margins: Kirigami.Units.smallSpacing
                    live: true
                    active: root.expanded && page.QQC2.StackView.status === QQC2.StackView.Active
                    source: page.info ? page.info.live : ""
                    aspect: page.info?.aspect ?? 0
                    poster: page.info && page.info.snapshot ? page.info.snapshot + "#" + page.info.snapshotTime : ""
                }
                TimelineStrip {
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.smallSpacing
                    Layout.rightMargin: Kirigami.Units.smallSpacing
                    items: root.cameraItems(page.camera)
                    now: root.now
                    onPicked: item => stack.push(clipPage, { item: item })
                }
                PlasmaComponents3.ScrollView {
                    id: camScroll
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentWidth: availableWidth
                    PlasmaComponents3.ScrollBar.horizontal.policy: PlasmaComponents3.ScrollBar.AlwaysOff
                    ColumnLayout {
                        width: camScroll.availableWidth
                        spacing: 0
                        Repeater {
                            model: root.cameraItems(page.camera)
                            ItemRow {
                                required property var modelData
                                Layout.fillWidth: true
                                item: modelData
                                shown: root.expanded
                                liveUrl: root.ongoing(modelData)?.live ?? ""
                                liveAspect: root.ongoing(modelData)?.aspect ?? 0
                                subtitle: modelData.time + " · " + root.ago(modelData.start)
                                onOpened: item => stack.push(clipPage, { item: item })
                                onMarkReviewed: id => root.command("reviewed", id)
                            }
                        }
                    }
                }
            }
        }

        // ---- One item: its clip --------------------------------------------------

        Component {
            id: clipPage
            ColumnLayout {
                id: page
                property var item
                // The status's copy, so "reviewed" follows the app.
                readonly property var live: root.recent.find(r => r.id === item.id) || item
                readonly property string title: item.labels || item.title || ""
                readonly property string openText: i18n("Open in Perch")
                function openInApp() { root.openInApp("review", item.id) }
                spacing: Kirigami.Units.smallSpacing

                VideoPreview {
                    Layout.fillWidth: true
                    Layout.preferredHeight: heightFor(width)
                    Layout.margins: Kirigami.Units.smallSpacing
                    active: root.expanded
                    shape: root.cameraOf(page.item.camera)?.aspect ?? 0
                    source: page.item.clip || ""
                    poster: page.item.thumb || ""
                }
                PlasmaComponents3.Label {
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    text: (page.item.cameraTitle || "") + " · " + (page.item.time || "") + " · " + (page.item.start ? root.ago(page.item.start) : "")
                    elide: Text.ElideRight
                }
                // Frigate's generative AI summary, once written.
                PlasmaComponents3.Label {
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    visible: !!page.item.summary
                    text: page.item.summary || ""
                    wrapMode: Text.Wrap
                }
                PlasmaComponents3.Label {
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    text: page.item.severity === "alert" ? i18n("Alert") : i18n("Detection")
                    color: page.item.severity === "alert" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
                    font: Kirigami.Theme.smallFont
                }
                RowLayout {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.margins: Kirigami.Units.smallSpacing
                    PlasmaComponents3.Button {
                        icon.name: "checkmark"
                        text: page.live.reviewed ? i18n("Reviewed") : i18n("Mark Reviewed")
                        enabled: !page.live.reviewed
                        onClicked: root.command("reviewed", page.item.id)
                    }
                    PlasmaComponents3.Button {
                        icon.name: "window"
                        text: i18n("Open in Perch")
                        onClicked: page.openInApp()
                    }
                }
                Item { Layout.fillHeight: true }
            }
        }
    }
}
