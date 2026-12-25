import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

ColumnLayout {
    id: talk
    required property string camera
    property bool current: true
    property bool demo: false
    readonly property bool hush: camtalk.held || lateSound.running

    visible: camtalk.available
    spacing: Kirigami.Units.smallSpacing

    CameraTalk {
        id: camtalk
        streams: App.client.liveStreamNames(talk.camera)
        held: (button.pressed || (talk.demo && camtalk.testing && camtalk.available)) && talk.current && talk.Window.active
        onHeldChanged: if (!held) lateSound.restart()
        onAvailableChanged: if (available && talk.current) button.forceActiveFocus()
    }
    Timer { id: lateSound; interval: 2000 }

    Kirigami.InlineMessage {
        Layout.preferredWidth: Math.min(implicitWidth, Kirigami.Units.gridUnit * 22)
        Layout.alignment: Qt.AlignHCenter
        visible: camtalk.problem !== ""
        type: camtalk.problem === "long" ? Kirigami.MessageType.Information : Kirigami.MessageType.Error
        text: camtalk.problem === "long" ? qsTr("Stopped after a minute. Hold again to go on.")
            : camtalk.problem === "refused" ? qsTr("The camera would not take the sound: %1").arg(camtalk.detail)
            : camtalk.problem === "unreachable" ? qsTr("Could not reach go2rtc's WebRTC port (8555, UDP) on the server.")
            : qsTr("Could not talk: %1").arg(camtalk.detail)
    }
    Controls.Button {
        id: button
        Layout.alignment: Qt.AlignHCenter
        focusPolicy: Qt.StrongFocus
        icon.name: camtalk.onAir ? "media-record" : "audio-input-microphone"
        text: camtalk.onAir ? qsTr("On Air") : camtalk.connecting ? qsTr("Connecting…") : qsTr("Hold to Talk")
        highlighted: camtalk.onAir
        font.bold: camtalk.onAir
        Controls.ToolTip.text: qsTr("Hold this button or Space to speak through the camera")
        Controls.ToolTip.visible: hovered && !pressed
        Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
}
