import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// KDE's Share menu (the Purpose framework: KDE Connect, email, Nextcloud,
// Imgur and the rest) for something on Frigate: it is downloaded into the
// cache first, under a readable name, then handed over as a local file.
// Purpose is loaded only if installed (App.shareAvailable); its view comes
// from ShareView.qml, the one file that imports it.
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

    /// Share Frigate's `path` as a file named `name`, of type `mimeType`.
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
            Layout.fillWidth: true
            // Purpose's view sizes itself to nothing until it has targets.
            Layout.preferredHeight: Kirigami.Units.gridUnit * 14
            active: dialog.fileUrl !== ""
            source: "ShareView.qml"
            // The item is a ShareView, left untyped: naming its type here
            // would load Purpose, which Perch runs without.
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
