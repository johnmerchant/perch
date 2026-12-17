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

    property string fileUrl: ""
    property string mimeType: ""
    property string error: ""
    property bool downloading: false

    /// Share Frigate's `path` as a file named `name`, of type `mimeType`.
    function share(path, name, mimeType) {
        fileUrl = ""
        error = ""
        dialog.mimeType = mimeType
        downloading = true
        open()
        App.download(path, App.client.sharePath(name), (ok, result) => {
            downloading = false
            if (ok) fileUrl = result
            else error = qsTr("Could not download it from Frigate: %1").arg(result)
        })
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
            onLoaded: {
                item.inputData = { urls: [dialog.fileUrl], mimeType: dialog.mimeType }
                item.finished.connect((output, error, message) => {
                    if (error !== 0 && message) dialog.error = message
                    else if (output && output.url) { dialog.close(); App.notice(qsTr("Shared: %1").arg(output.url)) }
                    else dialog.close()
                })
            }
        }
    }
}
