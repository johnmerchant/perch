pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import dev.johnmerchant.perch

// The Frigate profile in use, and a menu to change it (Frigate 0.18, where
// the config has any): a named set of changes to every camera's settings.
Controls.Button {
    id: button
    /// Frigate lets this user change it.
    property bool allowed: true
    readonly property string active: list.ok ? list.result.active_profile ?? "" : ""
    /// The one asked for, until Frigate says which is in use.
    property string asked
    readonly property int count: list.ok ? list.result.profiles?.length ?? 0 : 0
    readonly property string _name: active === "" ? qsTr("Base config") : _title || active
    property string _title
    readonly property FrigateRequest changing: change

    visible: count > 0
    enabled: allowed && !change.loading
    icon.name: "configure"
    text: qsTr("Profile: %1").arg(_name)
    Controls.ToolTip.text: allowed ? qsTr("Change every camera to another profile") : qsTr("Only an administrator can change the profile")
    Controls.ToolTip.visible: hovered
    onClicked: menu.open()

    FrigateRequest {
        id: list
        auto: true
        path: "/api/profiles"
        // Frigate says yes to a change before it knows: what it uses now tells.
        onFinished: {
            if (change.pending && list.ok && button.active !== button.asked)
                App.errorRaised(qsTr("Frigate did not change the profile. Its log says why."))
            change.pending = false
        }
    }
    FrigateRequest {
        id: change
        property bool pending: false
        onFinished: {
            change.pending = change.ok
            if (!change.ok)
                App.errorRaised(qsTr("Could not change the profile: %1").arg(change.error))
            list.send()
        }
    }

    Controls.Menu {
        id: menu
        y: button.height
        component Choice: Controls.MenuItem {
            property string profile
            icon.name: profile === button.active ? "checkmark" : ""
            font.bold: profile === button.active
            onTriggered: if (profile !== button.active) {
                button.asked = profile
                button.changing.sendTo("PUT", "/api/camera/*/set/profile", { value: profile || "none" })
            }
        }
        Choice { text: qsTr("Base config") }
        Repeater {
            id: names
            model: button.count
            Choice {
                id: choice
                required property int index
                profile: list.result.profiles?.[index]?.name ?? ""
                text: list.result.profiles?.[index]?.friendly_name || profile
                Binding { target: button; property: "_title"; value: choice.text; when: choice.profile === button.active }
            }
        }
    }
}
