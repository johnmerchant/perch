import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.Page {
    id: page
    required property var client
    title: "Connect"

    function submit() {
        page.client.serverUrl = address.text
        page.client.username = user.text
        if (password.text !== "")
            page.client.login(password.text, remember.checked)
        else
            page.client.connectToServer()
    }

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width, Kirigami.Units.gridUnit * 24)
        spacing: Kirigami.Units.largeSpacing

        Kirigami.Heading {
            text: "Connect to Frigate"
            Layout.alignment: Qt.AlignHCenter
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            Controls.TextField {
                id: address
                Kirigami.FormData.label: "Server:"
                placeholderText: "https://frigate.example"
                text: page.client.serverUrl
                onAccepted: page.submit()
            }
            Controls.TextField {
                id: user
                Kirigami.FormData.label: "Username:"
                text: page.client.username
                onAccepted: password.forceActiveFocus()
            }
            Kirigami.PasswordField {
                id: password
                Kirigami.FormData.label: "Password:"
                placeholderText: page.client.needsLogin ? "" : "Not needed on port 5000"
                onAccepted: page.submit()
            }
            Controls.CheckBox {
                id: remember
                text: "Remember password in KWallet"
                checked: true
            }
        }

        Controls.Button {
            Layout.alignment: Qt.AlignHCenter
            text: page.client.busy ? "Connecting…" : "Connect"
            enabled: !page.client.busy
            onClicked: page.submit()
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            text: page.client.error
            visible: text !== ""
        }
    }

    Connections {
        target: page.client
        function onNeedsLoginChanged() {
            if (page.client.needsLogin)
                (user.text === "" ? user : password).forceActiveFocus()
        }
    }
}
