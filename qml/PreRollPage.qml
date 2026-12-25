import QtQuick
import QtQuick.Dialogs
import Qt.labs.platform as Platform
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Kirigami.Page {
    id: page
    required property string camera
    property int keptClip: 0
    padding: 0
    title: qsTr("Pre-roll · %1").arg(App.client.cameraName(camera))

    Component.onCompleted: if (keptClip === 0) keptClip = App.preRoll.recent(camera)
    Timer {
        interval: 1000
        repeat: true
        running: page.keptClip === 0 && page.visible
        onTriggered: page.keptClip = App.preRoll.recent(page.camera)
    }

    actions: [
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Clip…")
            enabled: page.keptClip !== 0
            onTriggered: saveDialog.open()
        }
    ]

    VideoView {
        anchors.fill: parent
        visible: page.keptClip !== 0
        sources: page.keptClip !== 0 ? [App.preRoll.clipUrl(page.keptClip)] : []
        startTime: App.preRoll.clipStart(page.keptClip)
        unavailableText: qsTr("This video is no longer kept.")
        recordingOf: qsTr("Pre-roll")
        recordingCamera: page.camera
        onFullscreenRequested: App.window.fullscreen(sources, false, startTime, player.position, recordingOf, recordingCamera)
    }
    Kirigami.LoadingPlaceholder {
        anchors.centerIn: parent
        visible: page.keptClip === 0
        text: qsTr("Waiting for video…")
    }

    FileDialog {
        id: saveDialog
        fileMode: FileDialog.SaveFile
        currentFolder: Platform.StandardPaths.writableLocation(Platform.StandardPaths.DownloadLocation)
        selectedFile: currentFolder + "/" + page.camera + "-" + Qt.formatDateTime(new Date(App.preRoll.clipStart(page.keptClip) * 1000), "yyyyMMdd-HHmmss") + ".mp4"
        onAccepted: App.preRoll.save(page.keptClip, selectedFile.toString())
    }
}
