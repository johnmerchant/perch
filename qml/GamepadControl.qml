import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Moves a camera with a gamepad while `active`, and says which is in use.
// PtzPad loads it only when the setting is on.
RowLayout {
    id: control
    property alias active: gamepad.active
    property alias camera: gamepad.camera
    property list<string> presets

    GamepadPtz {
        id: gamepad
        presets: control.presets.join("\n")
        invertPan: App.settings.gamepadInvertPan
        invertTilt: App.settings.gamepadInvertTilt
        deadZone: App.settings.gamepadDeadZone
    }
    Kirigami.Icon {
        source: gamepad.denied ? "data-warning" : "input-gamepad"
        Layout.preferredWidth: Kirigami.Units.iconSizes.small
        Layout.preferredHeight: Layout.preferredWidth
    }
    Controls.Label {
        Layout.fillWidth: true
        text: gamepad.device !== "" ? gamepad.device
            : gamepad.denied ? qsTr("Perch may not read the gamepad")
            : qsTr("No gamepad found")
        font: Kirigami.Theme.smallFont
        opacity: 0.7
        elide: Text.ElideRight
    }
}
