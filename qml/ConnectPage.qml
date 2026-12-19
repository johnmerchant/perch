import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

FormCard.FormCardPage {
    id: page
    title: qsTr("Connect")

    function submit(): void {
        App.client.serverUrl = address.text.trim()
        App.client.username = user.text.trim()
        if (password.text !== "")
            App.client.login(password.text, remember.checked)
        else
            App.client.connectToServer()
    }

    Kirigami.Icon {
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: Kirigami.Units.gridUnit * 2
        source: "qrc:/qt/qml/dev/johnmerchant/perch/data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch.svg"
        implicitWidth: Kirigami.Units.iconSizes.enormous
        implicitHeight: implicitWidth
    }
    Kirigami.Heading {
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: Kirigami.Units.largeSpacing
        text: qsTr("Welcome to Perch")
    }
    Controls.Label {
        Layout.alignment: Qt.AlignHCenter
        Layout.maximumWidth: Kirigami.Units.gridUnit * 24
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: qsTr("Connect to your Frigate server to watch your cameras and get its alerts on this desktop.")
        opacity: 0.8
    }

    FormCard.FormCard {
        Layout.topMargin: Kirigami.Units.gridUnit
        FormCard.FormTextFieldDelegate {
            id: address
            label: qsTr("Server")
            placeholderText: "https://frigate.example"
            text: App.client.serverUrl
            onAccepted: user.forceActiveFocus()
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormTextFieldDelegate {
            id: user
            label: qsTr("Username")
            text: App.client.username
            onAccepted: password.forceActiveFocus()
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormPasswordFieldDelegate {
            id: password
            label: qsTr("Password")
            placeholderText: App.client.needsLogin ? "" : qsTr("Not needed on port 5000")
            onAccepted: page.submit()
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormCheckDelegate {
            id: remember
            text: qsTr("Remember the password in KWallet")
            checked: true
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormButtonDelegate {
            text: App.client.busy ? qsTr("Connecting…") : qsTr("Connect")
            icon.name: "network-connect"
            enabled: !App.client.busy && address.text.trim() !== ""
            onClicked: page.submit()
        }
    }

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        Layout.maximumWidth: Kirigami.Units.gridUnit * 30
        Layout.alignment: Qt.AlignHCenter
        Layout.margins: Kirigami.Units.largeSpacing
        type: Kirigami.MessageType.Error
        text: App.client.error
        visible: text !== ""
    }

    Connections {
        target: App.client
        function onNeedsLoginChanged(): void {
            if (App.client.needsLogin)
                (user.text === "" ? user : password).forceActiveFocus()
        }
    }
}
