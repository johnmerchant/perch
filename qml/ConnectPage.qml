import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Page {
    id: page
    required property var client
    title: "Connect"

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width, Kirigami.Units.gridUnit * 24)
        spacing: Kirigami.Units.largeSpacing

        Kirigami.Heading {
            text: "Connect to Frigate"
            Layout.alignment: Qt.AlignHCenter
        }

        Controls.TextField {
            id: address
            Layout.fillWidth: true
            placeholderText: "http://frigate.local:5000"
            text: page.client.serverUrl
            onAccepted: connectButton.clicked()
        }

        Controls.Button {
            id: connectButton
            Layout.alignment: Qt.AlignHCenter
            text: page.client.busy ? "Connecting…" : "Connect"
            enabled: !page.client.busy
            onClicked: {
                page.client.serverUrl = address.text
                page.client.connectToServer()
            }
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            text: page.client.error
            visible: text !== ""
        }
    }
}
