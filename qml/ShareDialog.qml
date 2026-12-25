import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Kirigami.Dialog {
    id: dialog
    title: qsTr("Share")
    preferredWidth: Kirigami.Units.gridUnit * 22
    padding: 0
    standardButtons: Kirigami.Dialog.Close

    readonly property string fileUrl: download.running ? "" : download.url
    property string mimeType: ""
    property string error: ""
    readonly property bool downloading: download.running

    function share(path: string, name: string, mimeType: string): void {
        error = ""
        dialog.mimeType = mimeType
        download.path = path
        download.dest = App.client.sharePath(name)
        download.start()
        open()
    }

    FrigateDownload {
        id: download
        onFinished: if (!download.ok) dialog.error = qsTr("Could not download it from Frigate: %1").arg(download.error)
    }

    ColumnLayout {
        spacing: 0
        Controls.BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            Layout.margins: Kirigami.Units.largeSpacing
            running: dialog.downloading
            visible: running
        }
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: dialog.error !== ""
            type: Kirigami.MessageType.Error
            text: dialog.error
        }
        Loader {
            id: untypedViewAsPurposeIsOptional
            Layout.fillWidth: true
            readonly property real heightAsPurposeStartsWithNone: Kirigami.Units.gridUnit * 14
            Layout.preferredHeight: heightAsPurposeStartsWithNone
            active: dialog.fileUrl !== ""
            source: "ShareView.qml"
            // qmllint disable missing-property
            onLoaded: {
                item.inputData = { urls: [dialog.fileUrl], mimeType: dialog.mimeType }
                item.finished.connect((output, error, message) => {
                    if (error !== 0 && message) dialog.error = message
                    else if (output && output.url) { dialog.close(); App.noticeRaised(qsTr("Shared: %1").arg(output.url)) }
                    else dialog.close()
                })
            }
        }
    }
}
