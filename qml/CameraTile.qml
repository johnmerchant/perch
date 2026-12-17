import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// One camera in the grid: its picture (snapshots or live video), name,
// and what it sees right now.
Controls.ItemDelegate {
    id: tile
    required property string camera
    property bool video: App.settings.gridVideo

    readonly property var state_: App.cameraState[camera] || ({})
    readonly property bool enabled_: !state_.config || state_.config.enabled !== false
    readonly property var objects: (state_.objects || []).filter(o => !o.stationary)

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
        }
        Loader {
            anchors.fill: parent
            active: tile.video && tile.enabled_
            sourceComponent: VideoView {
                sources: [App.liveUrl(tile.camera)]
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
                Controls.Label {
                    Layout.fillWidth: true
                    text: App.cameraName(tile.camera)
                    font.bold: true
                    elide: Text.ElideRight
                    color: "white"
                }
                Repeater {
                    model: Array.from(new Set(tile.objects.map(o => o.label)))
                    Kirigami.Chip {
                        required property string modelData
                        text: App.labelName(modelData)
                        icon.name: App.labelIcon(modelData)
                        closable: false
                        checkable: false
                    }
                }
                Rectangle {
                    visible: !!tile.state_.motion
                    width: Kirigami.Units.smallSpacing * 2; height: width; radius: width / 2
                    color: Kirigami.Theme.negativeTextColor
                    Controls.ToolTip.text: qsTr("Motion")
                    Controls.ToolTip.visible: motionHover.hovered
                    HoverHandler { id: motionHover }
                }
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
        Controls.MenuItem { icon.name: "view-history"; text: qsTr("History"); onTriggered: tile.historyRequested() }
        Controls.MenuSeparator {}
        Controls.MenuItem {
            text: qsTr("Detect"); checkable: true; checked: App.cameraFeature(tile.camera, "detect")
            onTriggered: App.setFeature(tile.camera, "detect", checked)
        }
        Controls.MenuItem {
            text: qsTr("Record"); checkable: true; checked: App.cameraFeature(tile.camera, "record")
            onTriggered: App.setFeature(tile.camera, "recordings", checked)
        }
        Controls.MenuItem {
            text: qsTr("Notify on this desktop"); checkable: true; checked: !App.isCameraMuted(tile.camera)
            onTriggered: App.setCameraMuted(tile.camera, !checked)
        }
    }
}
