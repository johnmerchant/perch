import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

FormCard.FormCardPage {
    id: page
    property string serverId: App.client.activeServer
    readonly property bool canRemember: App.client.passwordStoreAvailable()
    readonly property string testPassword: App.client.env("PERCH_SIGN_IN")
    readonly property bool adding: serverId === ""
    title: adding && App.client.serverCount > 0 ? qsTr("Add Server") : qsTr("Connect")

    function submit(): void {
        const id = App.client.saveServer(page.serverId, name.text, address.text, away.text, user.text, headers.text)
        if (id === "")
            return
        page.serverId = id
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
        text: App.client.serverCount === 0 ? qsTr("Welcome to Perch")
            : page.adding ? qsTr("Add a Frigate Server")
            : App.client.serverField(page.serverId, "title")
    }
    Controls.Label {
        Layout.alignment: Qt.AlignHCenter
        Layout.maximumWidth: Kirigami.Units.gridUnit * 24
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        visible: App.client.serverCount === 0
        text: qsTr("Connect to your Frigate server to watch your cameras and get its alerts on this desktop.")
        opacity: 0.8
    }

    FormCard.FormCard {
        Layout.topMargin: Kirigami.Units.gridUnit
        FormCard.FormTextFieldDelegate {
            id: address
            label: qsTr("Server")
            placeholderText: "https://frigate.example"
            text: App.client.serverField(page.serverId, "local")
            onAccepted: user.forceActiveFocus()
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormTextFieldDelegate {
            id: user
            label: qsTr("Username")
            text: App.client.serverField(page.serverId, "user")
            onAccepted: password.forceActiveFocus()
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormPasswordFieldDelegate {
            id: password
            label: qsTr("Password")
            placeholderText: App.client.needsLogin || page.adding ? "" : qsTr("Not needed on port 5000")
            onAccepted: page.submit()
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormCheckDelegate {
            id: remember
            text: qsTr("Remember the password")
            description: page.canRemember ? qsTr("In KWallet, GNOME Keyring or another password store")
                : qsTr("Needs a password store, such as KWallet or GNOME Keyring. None is running.")
            enabled: page.canRemember
            checked: page.canRemember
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

    FormCard.FormHeader { title: qsTr("More Options") }
    FormCard.FormCard {
        FormCard.FormTextFieldDelegate {
            id: name
            label: qsTr("Name")
            placeholderText: qsTr("Its address")
            text: App.client.serverField(page.serverId, "name")
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormTextFieldDelegate {
            id: away
            label: qsTr("Away from home")
            placeholderText: qsTr("Another address, such as a VPN or proxy")
            text: App.client.serverField(page.serverId, "remote")
        }
        FormCard.FormSectionText {
            text: qsTr("Perch uses the server address when it answers, and this one when it doesn't, checking again when the network changes.")
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormTextAreaDelegate {
            id: headers
            label: qsTr("HTTP headers")
            placeholderText: "CF-Access-Client-Id: …\nCF-Access-Client-Secret: …"
            text: App.client.serverField(page.serverId, "headers")
        }
        FormCard.FormSectionText {
            text: qsTr("Sent with every request, one \"Name: value\" a line, for a proxy in front of Frigate. Kept in your password store, such as KWallet or GNOME Keyring.")
        }
    }

    FormCard.FormCard {
        Layout.topMargin: Kirigami.Units.largeSpacing
        visible: !page.adding
        FormCard.FormButtonDelegate {
            text: qsTr("Remove This Server")
            description: qsTr("Also forgets its password and headers")
            icon.name: "edit-delete-remove"
            onClicked: {
                App.client.removeServer(page.serverId)
                App.settings.serverUrl = App.client.serverUrl
                App.window.showConnect()
            }
        }
    }

    Connections {
        target: App.client
        function onNeedsLoginChanged(): void {
            if (!App.client.needsLogin)
                return
            if (page.testPassword !== "") {
                password.text = page.testPassword
                page.submit()
            } else
                (user.text === "" ? user : password).forceActiveFocus()
        }
    }
}
