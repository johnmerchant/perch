pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import dev.johnmerchant.perch

Controls.Button {
    id: button
    property bool allowed: true
    readonly property string active: list.ok ? list.result.active_profile ?? "" : ""
    property string askedProfile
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
        onFinished: {
            const acceptedButNotInUse = change.pending && list.ok && button.active !== button.askedProfile
            if (acceptedButNotInUse)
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
                button.askedProfile = profile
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
