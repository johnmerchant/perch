pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Pan, tilt, zoom and presets for an ONVIF camera, through the event
// socket's `<camera>/ptz` topic, as Frigate's own UI does.
ColumnLayout {
    id: pad
    required property string camera
    /// Its page is the one shown.
    property bool current: true
    readonly property list<string> presets: info.ok && info.result.presets ? info.result.presets : []

    function send(command: string): void { App.client.publish(camera + "/ptz", command) }

    FrigateRequest { id: info; auto: true; path: "/api/" + pad.camera + "/ptz/info" }

    component MoveButton: Controls.ToolButton {
        property string command
        display: Controls.AbstractButton.IconOnly
        // Released, or no longer pressed for any other reason.
        onPressedChanged: pad.send(pressed ? command : "STOP")
        Component.onDestruction: if (pressed) pad.send("STOP")
        Controls.ToolTip.text: text
        Controls.ToolTip.visible: hovered
    }

    GridLayout {
        Layout.alignment: Qt.AlignHCenter
        columns: 3
        Item { implicitWidth: 1; implicitHeight: 1 }
        MoveButton { icon.name: "go-up"; text: qsTr("Tilt up"); command: "MOVE_UP" }
        Item { implicitWidth: 1; implicitHeight: 1 }
        MoveButton { icon.name: "go-previous"; text: qsTr("Pan left"); command: "MOVE_LEFT" }
        Kirigami.Icon { source: "transform-move"; Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium; Layout.preferredHeight: Layout.preferredWidth; opacity: 0.5 }
        MoveButton { icon.name: "go-next"; text: qsTr("Pan right"); command: "MOVE_RIGHT" }
        MoveButton { icon.name: "zoom-out"; text: qsTr("Zoom out"); command: "ZOOM_OUT" }
        MoveButton { icon.name: "go-down"; text: qsTr("Tilt down"); command: "MOVE_DOWN" }
        MoveButton { icon.name: "zoom-in"; text: qsTr("Zoom in"); command: "ZOOM_IN" }
    }
    Controls.ComboBox {
        Layout.fillWidth: true
        visible: pad.presets.length > 0
        model: pad.presets
        displayText: qsTr("Go to preset…")
        onActivated: pad.send("preset_" + currentText)
    }
    Loader {
        Layout.fillWidth: true
        active: App.settings.gamepadPtz && App.client.hasPtz(pad.camera)
        visible: active
        sourceComponent: GamepadControl {
            camera: pad.camera
            presets: pad.presets
            active: pad.current && pad.Window.active
        }
    }
}
