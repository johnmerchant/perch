import QtQuick
import dev.johnmerchant.perch

// A video alone on the whole screen; Escape or a double click leaves.
Window {
    id: win
    property var sources: []
    property bool live: false
    property real startTime: 0
    property real position: 0

    /// See VideoView.
    property string recordingOf: ""
    property string recordingCamera: ""

    title: recordingCamera !== "" ? App.client.cameraName(recordingCamera) : qsTr("Perch")
    color: "black"
    visibility: Window.FullScreen

    VideoView {
        id: video
        anchors.fill: parent
        color: "black"
        sources: win.sources
        live: win.live
        liveCamera: win.live ? win.recordingCamera : ""
        startTime: win.startTime
        recordingOf: win.recordingOf
        recordingCamera: win.recordingCamera
        onFullscreenRequested: win.close()
        Component.onCompleted: if (win.position > 0) seekTimer.start()
    }
    Timer { id: seekTimer; interval: 500; onTriggered: video.player.position = win.position }

    Shortcut { sequences: [StandardKey.Cancel, "F"]; onActivated: win.close() }
    onClosing: destroy()
}
