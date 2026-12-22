pragma ComponentBehavior: Bound

import QtQuick
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A camera live in a window of its own, beside the main one: as many as
// wanted, each closed on its own.
Kirigami.ApplicationWindow {
    id: win
    required property string camera

    title: live.caption
    width: Kirigami.Units.gridUnit * 40
    // The picture's shape, under the toolbar.
    readonly property real shape: App.client.cameraAspect(camera) || 16 / 9
    height: Math.min(width / shape, Kirigami.Units.gridUnit * 45) + Kirigami.Units.gridUnit * 2.5
    minimumWidth: Kirigami.Units.gridUnit * 12
    minimumHeight: Kirigami.Units.gridUnit * 8
    visible: true
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.ToolBar

    pageStack.initialPage: Kirigami.Page {
        title: App.client.cameraName(win.camera)
        padding: 0
        actions: [
            Kirigami.Action {
                icon.name: "camera-web"
                text: qsTr("Open in Perch")
                onTriggered: App.window.openCamera(win.camera)
            },
            Kirigami.Action {
                icon.name: "view-fullscreen"
                text: qsTr("Full Screen")
                checkable: true
                checked: win.visibility === Window.FullScreen
                onTriggered: win.visibility = checked ? Window.FullScreen : Window.Windowed
            }
        ]

        CameraView {
            id: live
            anchors.fill: parent
            camera: win.camera
            color: win.visibility === Window.FullScreen ? "black" : Kirigami.Theme.backgroundColor
            onFullscreenRequested: win.visibility = win.visibility === Window.FullScreen ? Window.Windowed : Window.FullScreen
        }
    }

    Shortcut {
        sequences: [StandardKey.Cancel]
        enabled: win.visibility === Window.FullScreen
        onActivated: win.visibility = Window.Windowed
    }
    onClosing: destroy()
}
