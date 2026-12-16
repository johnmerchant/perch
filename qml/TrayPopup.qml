import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.layershell as LayerShell
import org.perch

// The tray's popup: every camera's latest picture, recent alerts, and a
// way into the app. On Wayland it is a layer-shell surface in the corner
// above the panel, as Plasma's own popups are; it closes when it loses focus.
Window {
    id: popup

    signal openCamera(string camera)
    signal openReview(var item)
    signal openApp(string section)

    readonly property bool wayland: Qt.platform.pluginName === "wayland"

    width: Kirigami.Units.gridUnit * 26
    height: Math.min(content.implicitHeight + Kirigami.Units.largeSpacing * 2, Screen.desktopAvailableHeight - Kirigami.Units.gridUnit * 4)
    flags: Qt.FramelessWindowHint | Qt.Tool | Qt.WindowStaysOnTopHint
    color: "transparent"
    title: qsTr("Perch")

    LayerShell.Window.scope: "perch-popup"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorBottom | LayerShell.Window.AnchorRight
    LayerShell.Window.margins.bottom: Kirigami.Units.smallSpacing
    LayerShell.Window.margins.right: Kirigami.Units.smallSpacing
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityOnDemand
    LayerShell.Window.activateOnShow: true
    LayerShell.Window.exclusionZone: -1

    function toggle() {
        if (visible) {
            hide()
            return
        }
        if (!wayland) {
            // Bottom-right of the screen's free area: by a panel at the bottom.
            x = Screen.virtualX + Screen.desktopAvailableWidth - width - Kirigami.Units.smallSpacing
            y = Screen.virtualY + Screen.desktopAvailableHeight - height - Kirigami.Units.smallSpacing
        }
        show()
        raise()
        requestActivate()
    }

    onActiveChanged: if (!active && visible) closeTimer.start()
    // Clicking the tray icon again deactivates first; let that click toggle.
    Timer { id: closeTimer; interval: 150; onTriggered: if (!popup.active) popup.hide() }

    Shortcut { sequences: [StandardKey.Cancel]; onActivated: popup.hide() }

    Rectangle {
        anchors.fill: parent
        radius: Kirigami.Units.cornerRadius * 2
        color: Kirigami.Theme.backgroundColor
        border.color: Qt.alpha(Kirigami.Theme.textColor, 0.2)
        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false

        ColumnLayout {
            id: content
            anchors { fill: parent; margins: Kirigami.Units.largeSpacing }
            spacing: Kirigami.Units.largeSpacing

            RowLayout {
                Layout.fillWidth: true
                Kirigami.Icon {
                    source: "qrc:/qt/qml/org/perch/data/icons/hicolor/scalable/apps/org.perch.Perch.svg"
                    implicitWidth: Kirigami.Units.iconSizes.medium; implicitHeight: implicitWidth
                }
                ColumnLayout {
                    spacing: 0
                    Layout.fillWidth: true
                    Kirigami.Heading { level: 3; text: qsTr("Perch"); Layout.fillWidth: true }
                    Controls.Label {
                        text: !App.connected ? qsTr("Not connected")
                            : App.client.online ? (App.cameras.length === 1 ? qsTr("Watching 1 camera") : qsTr("Watching %1 cameras").arg(App.cameras.length))
                            : qsTr("Reconnecting…")
                        opacity: 0.7
                        font: Kirigami.Theme.smallFont
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                    }
                }
                Controls.ToolButton {
                    icon.name: "window"
                    text: qsTr("Open Perch")
                    display: Controls.AbstractButton.IconOnly
                    onClicked: { popup.hide(); popup.openApp("live") }
                    Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
                }
            }

            GridLayout {
                Layout.fillWidth: true
                visible: App.connected
                columns: 2
                columnSpacing: Kirigami.Units.smallSpacing
                rowSpacing: Kirigami.Units.smallSpacing
                Repeater {
                    model: App.cameras
                    Controls.ItemDelegate {
                        id: cam
                        required property string modelData
                        Layout.fillWidth: true
                        Layout.preferredHeight: width * 9 / 16
                        padding: 0
                        onClicked: { popup.hide(); popup.openCamera(modelData) }
                        background: Rectangle { color: "black"; radius: Kirigami.Units.cornerRadius }
                        contentItem: Item {
                            clip: true
                            LiveImage {
                                anchors.fill: parent
                                camera: cam.modelData
                                frameHeight: 240
                                interval: 3
                                active: popup.visible
                            }
                            Controls.Label {
                                anchors { left: parent.left; bottom: parent.bottom; margins: Kirigami.Units.smallSpacing }
                                text: App.cameraName(cam.modelData)
                                color: "white"
                                style: Text.Outline; styleColor: Qt.rgba(0, 0, 0, 0.6)
                                font: Kirigami.Theme.smallFont
                            }
                        }
                    }
                }
            }

            Kirigami.ListSectionHeader {
                Layout.fillWidth: true
                visible: App.connected
                text: App.unreviewedAlerts > 0 ? (App.unreviewedAlerts === 1 ? qsTr("Recent — 1 alert to review") : qsTr("Recent — %1 alerts to review").arg(App.unreviewedAlerts)) : qsTr("Recent")
            }
            Repeater {
                model: App.connected ? popup.recent.slice(0, 4) : []
                ReviewCard {
                    required property var modelData
                    Layout.fillWidth: true
                    item: modelData
                    compact: true
                    onClicked: { popup.hide(); popup.openReview(modelData) }
                }
            }
            Controls.Label {
                visible: App.connected && popup.recent.length === 0
                text: qsTr("Nothing in the last day.")
                opacity: 0.7
            }

            RowLayout {
                Layout.fillWidth: true
                Controls.Button {
                    icon.name: "view-media-recent"
                    text: qsTr("Review")
                    enabled: App.connected
                    onClicked: { popup.hide(); popup.openApp("review") }
                }
                Item { Layout.fillWidth: true }
                Controls.Switch {
                    text: qsTr("Notifications")
                    checked: !popup.paused
                    onToggled: popup.pauseToggled(!checked)
                }
            }
        }
    }

    property bool paused: false
    signal pauseToggled(bool paused)

    // Recent review items: fetched when the popup opens, then kept up to
    // date from the event socket.
    property var recent: []
    onVisibleChanged: if (visible && App.connected) App.get("/api/review" + App.query({ limit: 6, after: Math.floor(Date.now() / 1000 - 86400) }), (ok, data) => {
        if (ok && Array.isArray(data)) popup.recent = data
    })
    Connections {
        target: App
        function onReviewUpdate(u) {
            if (u.type === "new")
                popup.recent = [u.after].concat(popup.recent.filter(r => r.id !== u.after.id)).slice(0, 6)
        }
    }
}
