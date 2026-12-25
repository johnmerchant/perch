pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import dev.johnmerchant.perch

Controls.Menu {
    title: qsTr("Servers")

    Repeater {
        model: App.client.serverIds
        Controls.MenuItem {
            id: item
            required property string modelData
            text: App.client.serverField(item.modelData, "title")
            readonly property bool inUse: item.modelData === App.client.activeServer
            icon.name: inUse ? "checkmark" : "network-server"
            font.bold: inUse
            onTriggered: {
                if (item.modelData !== App.client.activeServer || !App.connected) {
                    App.client.switchServer(item.modelData)
                    App.window.showConnect()
                }
            }
        }
    }
    Controls.MenuSeparator { visible: App.client.serverCount > 0 }
    Controls.MenuItem {
        text: qsTr("Add Server…")
        icon.name: "list-add"
        onTriggered: {
            App.window.showConnect()
            const page = App.window.pageStack.currentItem as ConnectPage
            page.serverId = ""
        }
    }
    Controls.MenuItem {
        text: qsTr("Edit Server…")
        icon.name: "document-edit"
        enabled: App.client.serverCount > 0
        onTriggered: App.window.showConnect()
    }
}
