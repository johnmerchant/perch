import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// The live pop-up: a camera's small live stream, muted, in a corner of the
// screen. A click opens the camera in Perch. The window's flags and place
// work on X11; LivePopupLayer.qml does the same on Wayland.
Window {
    id: win
    required property LivePopup popup
    readonly property bool atTop: App.settings.livePopupCorner.startsWith("top")
    readonly property bool atLeft: App.settings.livePopupCorner.endsWith("left")
    /// Clear space around the picture, off the screen's edges.
    readonly property int gap: Kirigami.Units.largeSpacing
    /// The camera's shape, width over height; 0 if not known.
    readonly property real aspect: App.client.cameraAspect(popup.camera)

    /// The window is above the others for sure.
    property bool onTop: Qt.platform.pluginName !== "wayland"
    Binding { target: win.popup; property: "playing"; value: win.onTop && video.playing && video.hasVideo }

    title: popup.alertTitle || (popup.label === "" ? App.client.cameraName(popup.camera)
        : qsTr("%1 · %2").arg(App.client.labelName(popup.label)).arg(App.client.cameraName(popup.camera)))
    flags: Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.WindowDoesNotAcceptFocus
    color: "transparent"
    width: Kirigami.Units.gridUnit * (App.settings.livePopupSize === "small" ? 16 : App.settings.livePopupSize === "large" ? 36 : 24) + gap * 2
    height: Math.round((width - gap * 2) / (aspect || 16 / 9)) + gap * 2
    x: Screen.virtualX + (atLeft ? 0 : Screen.width - width)
    y: Screen.virtualY + (atTop ? 0 : Math.min(Screen.height, Screen.desktopAvailableHeight) - height)
    visible: true
    onClosing: popup.close()

    Rectangle {
        anchors { fill: parent; margins: win.gap }
        color: "black"
        Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
        Kirigami.Theme.inherit: false

        VideoView {
            id: video
            anchors.fill: parent
            sources: App.client.cameraLiveUrls(win.popup.camera, "sub", false)
            aspect: win.aspect
            live: true
            muted: true
            controlsVisible: false
            fallbackImage: App.client.image("/api/" + win.popup.camera + "/latest.webp?h=360")
        }
        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            Accessible.role: Accessible.Button
            Accessible.name: qsTr("Open %1").arg(App.client.cameraName(win.popup.camera))
            Accessible.onPressAction: clicked(null)
            onClicked: {
                App.window.openCamera(win.popup.camera)
                win.popup.close()
            }
        }

        Rectangle {
            anchors { left: parent.left; right: parent.right; top: parent.top }
            height: header.implicitHeight + Kirigami.Units.smallSpacing * 2
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0.65) }
                GradientStop { position: 1; color: "transparent" }
            }
            RowLayout {
                id: header
                anchors { fill: parent; margins: Kirigami.Units.smallSpacing; leftMargin: Kirigami.Units.largeSpacing }
                Kirigami.Icon {
                    visible: win.popup.label !== ""
                    source: App.client.labelIcon(win.popup.label)
                    color: "white"
                    isMask: true
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                }
                Controls.Label {
                    Layout.fillWidth: true
                    text: win.title
                    color: "white"
                    font.bold: true
                    elide: Text.ElideRight
                }
                Controls.ToolButton {
                    visible: win.popup.alert !== ""
                    icon.name: "checkmark"
                    icon.color: "white"
                    text: qsTr("Mark Reviewed")
                    display: Controls.AbstractButton.IconOnly
                    Controls.ToolTip.text: text
                    Controls.ToolTip.visible: hovered
                    onClicked: {
                        App.client.markReviewed([win.popup.alert])
                        win.popup.close()
                    }
                }
                Controls.ToolButton {
                    icon.name: "window-close"
                    icon.color: "white"
                    text: qsTr("Close")
                    display: Controls.AbstractButton.IconOnly
                    onClicked: win.popup.close()
                }
            }
        }
    }
}
