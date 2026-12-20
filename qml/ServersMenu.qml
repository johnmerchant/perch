pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import dev.johnmerchant.perch

// The saved Frigate servers: switch to one, add one, or change the one in
// use. In the File menu and behind the server at the foot of the sidebar.
Controls.Menu {
    title: qsTr("Servers")

    Repeater {
        model: App.client.serverIds
        Controls.MenuItem {
            id: item
            required property string modelData
            text: App.client.serverField(item.modelData, "title")
            // The one in use is ticked; not checkable, or a click would
            // untick it.
            icon.name: item.modelData === App.client.activeServer ? "checkmark" : "network-server"
            font.bold: item.modelData === App.client.activeServer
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
