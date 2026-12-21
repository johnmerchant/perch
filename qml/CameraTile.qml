pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Window
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// One camera in the grid: its picture (snapshots or live video), name and
// status, what it sees right now, and its latest activity.
Controls.ItemDelegate {
    id: tile
    required property string camera
    property bool video: App.settings.gridVideo

    readonly property var state_: App.client.cameraState[camera] || ({})
    readonly property bool enabled_: !state_.config || state_.config.enabled !== false
    readonly property var objects: (state_.objects || []).filter(o => !o.stationary)
    /// 0 not known, 1 online, 2 offline, 3 off: see LiveWall.status.
    readonly property int status: App.live.status(camera, App.live.revision)
    readonly property string activity: App.live.activity(camera, App.live.revision)
    /// The live video is playing (not connecting or failed).
    readonly property bool playingVideo: (videoLoader.item as VideoView)?.playing ?? false

    /// The window can be seen: not minimized, nor closed to the tray.
    /// Wayland does not say "minimized", only that the window is no longer
    /// exposed, which QML cannot see: so ask every few seconds.
    property bool exposed: true
    readonly property bool seen: exposed && Window.visibility !== Window.Minimized && Window.visibility !== Window.Hidden
    Timer {
        interval: 5000
        repeat: true
        running: true
        onTriggered: tile.exposed = App.live.windowExposed(tile.Window.window)
    }
    /// Out of sight for a while: the live player is unloaded, its decoders
    /// with it. Pausing (at once, when out of sight) already stops the
    /// download; this gives back the memory.
    property bool dormant: false
    onSeenChanged: if (seen) dormant = false
    Timer {
        interval: 60000
        running: !tile.seen && !tile.dormant
        onTriggered: tile.dormant = true
    }
    // Once the player and its decoder threads are gone.
    Timer {
        interval: 5000
        running: tile.dormant
        onTriggered: App.live.releaseMemory()
    }

    signal openRequested()
    signal historyRequested()

    padding: 0
    hoverEnabled: true
    onClicked: openRequested()

    background: Rectangle {
        color: "black"
        radius: Kirigami.Units.cornerRadius
        border.width: tile.visualFocus || tile.hovered ? 2 : 0
        border.color: Kirigami.Theme.highlightColor
    }

    contentItem: Item {
        clip: true

        LiveImage {
            anchors.fill: parent
            camera: tile.camera
            visible: !tile.video && tile.enabled_
            active: visible && tile.seen
        }
        Loader {
            id: videoLoader
            anchors.fill: parent
            active: tile.video && tile.enabled_ && !tile.dormant
            sourceComponent: VideoView {
                sources: App.client.cameraLiveUrls(tile.camera, App.settings.liveStream, false)
                live: true
                controlsVisible: false
                muted: true
                onFullscreenRequested: tile.openRequested()
            }
        }
        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            visible: !tile.enabled_
            icon.name: "camera-off"
            text: qsTr("Camera off")
            Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
            Kirigami.Theme.inherit: false
        }

        // Name and activity along the top.
        Rectangle {
            anchors { left: parent.left; right: parent.right; top: parent.top }
            height: header.implicitHeight + Kirigami.Units.smallSpacing * 2
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0.65) }
                GradientStop { position: 1; color: "transparent" }
            }
            Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
            Kirigami.Theme.inherit: false

            RowLayout {
                id: header
                anchors { fill: parent; margins: Kirigami.Units.smallSpacing; leftMargin: Kirigami.Units.largeSpacing }
                Rectangle {
                    visible: tile.status !== 0
                    implicitWidth: Kirigami.Units.smallSpacing * 2; implicitHeight: implicitWidth; radius: width / 2
                    color: tile.status === 1 ? Kirigami.Theme.positiveTextColor
                        : tile.status === 2 ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
                    Controls.ToolTip.text: tile.status === 1 ? qsTr("Online") : tile.status === 2 ? qsTr("Offline: Frigate gets no video") : qsTr("Off")
                    Controls.ToolTip.visible: statusHover.hovered
                    HoverHandler { id: statusHover }
                }
                Controls.Label {
                    Layout.fillWidth: true
                    text: App.client.cameraName(tile.camera)
                    font.bold: true
                    elide: Text.ElideRight
                    color: "white"
                }
                Repeater {
                    model: Array.from(new Set(tile.objects.map(o => o.label)))
                    Kirigami.Chip {
                        required property string modelData
                        text: App.client.labelName(modelData)
                        icon.name: App.client.labelIcon(modelData)
                        closable: false
                        checkable: false
                    }
                }
                // What the picture is: a red dot for live video, or a
                // badge saying how often the snapshot refreshes.
                Rectangle {
                    id: liveDot
                    visible: tile.enabled_ && tile.video && tile.playingVideo
                    implicitWidth: Kirigami.Units.smallSpacing * 3; implicitHeight: implicitWidth; radius: width / 2
                    color: Kirigami.Theme.negativeTextColor
                    border.color: "white"
                    border.width: 1
                    Accessible.name: qsTr("Live video")
                    Controls.ToolTip.text: qsTr("Live video")
                    Controls.ToolTip.visible: liveHover.hovered
                    HoverHandler { id: liveHover }
                }
                Rectangle {
                    id: snapshotBadge
                    visible: tile.enabled_ && !tile.video
                    implicitWidth: snapshotRow.implicitWidth + Kirigami.Units.smallSpacing * 2
                    implicitHeight: snapshotRow.implicitHeight + Kirigami.Units.smallSpacing
                    radius: implicitHeight / 2
                    color: Qt.rgba(0, 0, 0, 0.45)
                    Row {
                        id: snapshotRow
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing / 2
                        Kirigami.Icon {
                            source: "camera-photo"
                            color: "white"
                            isMask: true
                            width: Kirigami.Units.iconSizes.small; height: width
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Controls.Label {
                            text: qsTr("Every %1 s").arg(App.settings.snapshotInterval)
                            color: "white"
                            font.pointSize: Kirigami.Theme.smallFont.pointSize
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                    Controls.ToolTip.text: qsTr("A snapshot, refreshed every %1 seconds. Turn on Live Video to watch it live.").arg(App.settings.snapshotInterval)
                    Controls.ToolTip.visible: snapshotHover.hovered
                    HoverHandler { id: snapshotHover }
                }
                // Motion: a mark in the corner, as in Frigate, but an amber
                // diamond, since the red dot means live; and steady, since a
                // pulse would redraw the window all the time.
                Rectangle {
                    visible: tile.enabled_ && !!tile.state_.motion
                    implicitWidth: Kirigami.Units.smallSpacing * 3; implicitHeight: implicitWidth
                    radius: 2
                    rotation: 45
                    scale: 0.9
                    antialiasing: true
                    color: Kirigami.Theme.neutralTextColor
                    border.color: "white"
                    border.width: 1
                    Accessible.name: qsTr("Motion")
                    Controls.ToolTip.text: qsTr("Motion")
                    Controls.ToolTip.visible: motionHover.hovered
                    HoverHandler { id: motionHover }
                }
            }
        }

        // The latest activity along the bottom.
        Rectangle {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: activityLabel.implicitHeight + Kirigami.Units.smallSpacing * 2
            visible: tile.activity !== ""
            gradient: Gradient {
                GradientStop { position: 0; color: "transparent" }
                GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.65) }
            }
            Controls.Label {
                id: activityLabel
                anchors { fill: parent; margins: Kirigami.Units.smallSpacing; leftMargin: Kirigami.Units.largeSpacing }
                text: tile.activity
                color: "white"
                elide: Text.ElideRight
                font: Kirigami.Theme.smallFont
                verticalAlignment: Text.AlignBottom
            }
        }
    }

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: menu.popup()
    }
    Controls.Menu {
        id: menu
        Controls.MenuItem { icon.name: "camera-web"; text: qsTr("Open"); onTriggered: tile.openRequested() }
        Controls.MenuItem { icon.name: "window-new"; text: qsTr("Open in New Window"); onTriggered: App.cameraWindow.createObject(App.client, { camera: tile.camera }) }
        Controls.MenuItem { icon.name: "view-history"; text: qsTr("History"); onTriggered: tile.historyRequested() }
        Controls.MenuSeparator {}
        Controls.MenuItem {
            icon.name: "view-split-left-right"
            text: qsTr("Wide"); checkable: true; checked: App.live.isWide(tile.camera, App.live.revision)
            onTriggered: App.live.setWide(tile.camera, checked)
        }
        Controls.MenuSeparator {}
        Controls.MenuItem {
            text: qsTr("Detect"); checkable: true; checked: App.client.cameraFeature(App.client.cameraState, tile.camera, "detect")
            onTriggered: App.client.setFeature(tile.camera, "detect", checked)
        }
        Controls.MenuItem {
            text: qsTr("Record"); checkable: true; checked: App.client.cameraFeature(App.client.cameraState, tile.camera, "record")
            onTriggered: App.client.setFeature(tile.camera, "recordings", checked)
        }
        Controls.MenuItem {
            text: qsTr("Notify on this desktop"); checkable: true; checked: !App.client.isCameraMuted(App.settings.mutedCameras, tile.camera)
            onTriggered: App.settings.mutedCameras = App.client.withCameraMuted(App.settings.mutedCameras, tile.camera, !checked)
        }
    }
}
