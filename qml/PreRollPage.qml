import QtQuick
import QtQuick.Dialogs
import Qt.labs.platform as Platform
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// What led up to an alert, or a camera's last seconds: a clip kept on this
// computer (see PreRoll), which plays without Frigate.
Kirigami.Page {
    id: page
    required property string camera
    /// The clip to play; 0 to make one of the camera's last seconds, as
    /// soon as there is video.
    property int kept: 0
    padding: 0
    title: qsTr("Pre-roll · %1").arg(App.client.cameraName(camera))

    Component.onCompleted: if (kept === 0) kept = App.preRoll.recent(camera)
    Timer {
        interval: 1000
        repeat: true
        running: page.kept === 0 && page.visible
        onTriggered: page.kept = App.preRoll.recent(page.camera)
    }

    actions: [
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Clip…")
            enabled: page.kept !== 0
            onTriggered: saveDialog.open()
        }
    ]

    VideoView {
        anchors.fill: parent
        visible: page.kept !== 0
        sources: page.kept !== 0 ? [App.preRoll.clipUrl(page.kept)] : []
        startTime: App.preRoll.clipStart(page.kept)
        unavailableText: qsTr("This video is no longer kept.")
        recordingOf: qsTr("Pre-roll")
        recordingCamera: page.camera
        onFullscreenRequested: App.window.fullscreen(sources, false, startTime, player.position, recordingOf, recordingCamera)
    }
    Kirigami.LoadingPlaceholder {
        anchors.centerIn: parent
        visible: page.kept === 0
        text: qsTr("Waiting for video…")
    }

    FileDialog {
        id: saveDialog
        fileMode: FileDialog.SaveFile
        currentFolder: Platform.StandardPaths.writableLocation(Platform.StandardPaths.DownloadLocation)
        selectedFile: currentFolder + "/" + page.camera + "-" + Qt.formatDateTime(new Date(App.preRoll.clipStart(page.kept) * 1000), "yyyyMMdd-HHmmss") + ".mp4"
        onAccepted: App.preRoll.save(page.kept, selectedFile.toString())
    }
}
