pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// The server in use, at the foot of the sidebar, and which of its
// addresses: click for the others, or to add or change one.
Controls.ItemDelegate {
    id: switcher
    /// The sidebar is collapsed: the icon alone.
    property bool collapsed
    /// The menu of servers, for the test hook.
    readonly property ServersMenu menu: serversMenu

    Layout.fillWidth: true
    text: App.client.serverName
    icon.name: !App.connected ? "network-disconnect"
        : App.client.away ? "network-wireless-hotspot" : "network-server"
    Controls.ToolTip.text: subtitle.text
    Controls.ToolTip.visible: hovered && (collapsed || subtitle.truncated)
    Accessible.description: subtitle.text

    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing
        Kirigami.Icon {
            source: switcher.icon.name
            Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
            Layout.preferredHeight: Layout.preferredWidth
            Layout.alignment: switcher.collapsed ? Qt.AlignHCenter : Qt.AlignVCenter
            Layout.fillWidth: switcher.collapsed
        }
        ColumnLayout {
            visible: !switcher.collapsed
            spacing: 0
            Layout.fillWidth: true
            Controls.Label {
                Layout.fillWidth: true
                text: switcher.text
                elide: Text.ElideRight
            }
            Controls.Label {
                id: subtitle
                Layout.fillWidth: true
                elide: Text.ElideRight
                font: Kirigami.Theme.smallFont
                opacity: 0.7
                text: App.client.busy ? qsTr("Connecting…")
                    : !App.connected ? qsTr("Not connected")
                    : App.client.twoAddresses ? (App.client.away ? qsTr("Away · %1") : qsTr("Home · %1")).arg(App.client.host(App.client.serverUrl))
                    : App.client.host(App.client.serverUrl)
            }
        }
        Kirigami.Icon {
            visible: !switcher.collapsed
            source: "arrow-up"
            Layout.preferredWidth: Kirigami.Units.iconSizes.small
            Layout.preferredHeight: Layout.preferredWidth
        }
    }

    onClicked: serversMenu.popup(switcher, 0, -serversMenu.implicitHeight)
    ServersMenu { id: serversMenu }
}
