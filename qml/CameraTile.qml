pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Window
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Controls.ItemDelegate {
    id: tile
    required property string camera
    property bool video: App.gridVideo

    readonly property var state_: App.client.cameraState[camera] || ({})
    readonly property bool enabled_: !state_.config || state_.config.enabled !== false
    readonly property var objects: state_.objects || []
    readonly property int status: App.live.status(camera, App.live.revision)
    readonly property bool offline: status === 2
    readonly property bool off: status === 3
    readonly property string activity: App.live.activity(camera, App.live.revision)
    CameraConnection {
        id: connection
        camera: tile.camera
    }
    readonly property bool detailed: hovered || visualFocus || offline || off || !enabled_

    property bool exposed: true
    readonly property bool seen: exposed && Window.visibility !== Window.Minimized && Window.visibility !== Window.Hidden
    Timer {
        id: asksAsWaylandNeverSaysMinimized
        interval: 5000
        repeat: true
        running: tile.Window.visibility !== Window.Hidden
        onRunningChanged: if (!running) tile.exposed = true
        onTriggered: tile.exposed = App.live.windowExposed(tile.Window.window)
    }
    property bool dormant: false
    onSeenChanged: if (seen) dormant = false
    Timer {
        id: unloadsUnseenPlayer
        interval: 10000
        running: !tile.seen && !tile.dormant
        onTriggered: tile.dormant = true
    }
    Timer {
        id: waitsForDecodersToEnd
        interval: 5000
        running: tile.dormant
        onTriggered: App.live.releaseMemory()
    }

    signal openRequested()
    signal historyRequested()

    topPadding: 0; bottomPadding: 0; leftPadding: 0; rightPadding: 0
    topInset: 0; bottomInset: 0; leftInset: 0; rightInset: 0
    hoverEnabled: true
    Accessible.name: App.client.cameraName(camera)
    onClicked: openRequested()

    background: Rectangle {
        color: "black"
        radius: Kirigami.Units.cornerRadius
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
                aspect: App.client.cameraAspect(tile.camera)
                live: true
                liveCamera: tile.camera
                color: "black"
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
                    visible: objectIcons.count > 0
                    implicitWidth: objectRow.implicitWidth + Kirigami.Units.smallSpacing * 3
                    implicitHeight: objectRow.implicitHeight + Kirigami.Units.smallSpacing
                    radius: height / 2
                    color: Qt.rgba(0, 0, 0, 0.45)
                    Row {
                        id: objectRow
                        anchors.centerIn: parent
                        spacing: Kirigami.Units.smallSpacing
                        Repeater {
                            id: objectIcons
                            model: Array.from(new Set(tile.objects.map(o => o.label)))
                            Kirigami.Icon {
                                required property string modelData
                                source: App.client.labelIcon(modelData)
                                color: "white"
                                isMask: true
                                width: Kirigami.Units.iconSizes.small; height: width
                                Accessible.name: App.client.labelName(modelData)
                                Controls.ToolTip.text: App.client.labelName(modelData)
                                Controls.ToolTip.visible: objectHover.hovered
                                HoverHandler { id: objectHover }
                            }
                        }
                    }
                }
                Rectangle {
                    readonly property string problem: tile.offline ? qsTr("Offline: Frigate gets no video")
                        : tile.off ? qsTr("Off")
                        : connection.unstable ? qsTr("Connection unstable: %1").arg(connection.name) : ""
                    visible: problem !== ""
                    implicitWidth: Kirigami.Units.smallSpacing * 2; implicitHeight: implicitWidth; radius: width / 2
                    color: tile.offline ? Kirigami.Theme.negativeTextColor
                        : tile.off ? Kirigami.Theme.disabledTextColor : Kirigami.Theme.neutralTextColor
                    Accessible.name: problem
                    Controls.ToolTip.text: problem
                    Controls.ToolTip.visible: statusHover.hovered
                    HoverHandler { id: statusHover }
                }
                Controls.Label {
                    Layout.fillWidth: true
                    text: App.client.cameraName(tile.camera)
                    font.bold: true
                    elide: Text.ElideRight
                    color: "white"
                    opacity: tile.detailed ? 1 : 0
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
                            text: qsTr("Every %1 s").arg(App.snapshotInterval)
                            color: "white"
                            font.pointSize: Kirigami.Theme.smallFont.pointSize
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                    Controls.ToolTip.text: qsTr("A snapshot, refreshed every %1 seconds. Turn on Live Video to watch it live.").arg(App.snapshotInterval)
                    Controls.ToolTip.visible: snapshotHover.hovered
                    HoverHandler { id: snapshotHover }
                }
                Rectangle {
                    id: steadyMotionDot
                    visible: tile.enabled_ && !!tile.state_.motion
                    implicitWidth: Kirigami.Units.smallSpacing * 2; implicitHeight: implicitWidth; radius: width / 2
                    color: Kirigami.Theme.negativeTextColor
                    Accessible.name: qsTr("Motion")
                    Controls.ToolTip.text: qsTr("Motion")
                    Controls.ToolTip.visible: motionHover.hovered
                    HoverHandler { id: motionHover }
                }
            }
        }

        Rectangle {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: activityLabel.implicitHeight + Kirigami.Units.smallSpacing * 2
            visible: tile.detailed && tile.activity !== ""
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

        Rectangle {
            anchors.fill: parent
            visible: tile.visualFocus || tile.hovered
            color: "transparent"
            border { width: 2; color: Kirigami.Theme.highlightColor }
        }
    }

    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: {
            menu.active = true
            const opened = menu.item as Controls.Menu
            opened.popup(tile)
        }
    }
    Loader {
        id: menu
        active: false
        sourceComponent: Controls.Menu {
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
}
