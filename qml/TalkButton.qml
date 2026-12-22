import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Hold to speak through a camera, by pointer or with Space (the button
// takes the focus when it appears). Shown only for cameras that take
// sound. CameraPage loads it only when the setting is on.
ColumnLayout {
    id: talk
    required property string camera
    /// Its page is the one shown.
    property bool current: true
    /// Hold it, for tests: only with PERCH_TALK_TONE set.
    property bool demo: false
    /// Silence the camera, so it is not heard through the microphone; and
    /// for a moment after, as its sound comes late.
    readonly property bool hush: camtalk.held || after.running

    visible: camtalk.available
    spacing: Kirigami.Units.smallSpacing

    CameraTalk {
        id: camtalk
        streams: App.client.liveStreamNames(talk.camera)
        held: (button.pressed || (talk.demo && camtalk.testing && camtalk.available)) && talk.current && talk.Window.active
        onHeldChanged: if (!held) after.restart()
        onAvailableChanged: if (available && talk.current) button.forceActiveFocus()
    }
    Timer { id: after; interval: 2000 }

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
        icon.name: "audio-input-microphone"
        text: camtalk.onAir ? qsTr("On Air") : camtalk.connecting ? qsTr("Connecting…") : qsTr("Hold to Talk")
        highlighted: camtalk.onAir
        font.bold: camtalk.onAir
        Kirigami.Theme.inherit: false
        Kirigami.Theme.highlightColor: Kirigami.Theme.negativeTextColor
        Controls.ToolTip.text: qsTr("Hold this button or Space to speak through the camera")
        Controls.ToolTip.visible: hovered && !pressed
        Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
}
