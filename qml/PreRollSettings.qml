pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Settings for pre-roll: the last seconds of video, kept on this computer.
ColumnLayout {
    id: root
    spacing: 0

    /// What is being used is measured only while it is on show.
    Timer {
        interval: 2000
        repeat: true
        triggeredOnStart: true
        running: root.visible && App.preRoll.active
        onTriggered: App.preRoll.measure()
    }

    FormCard.FormHeader { title: qsTr("Pre-roll") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Keep the last seconds of video on this computer")
            description: qsTr("To watch what led up to an alert at once, even if Frigate is slow or gone. This downloads video from each camera chosen below all the time, also when Perch is in the tray.")
            checked: App.settings.preRoll
            onToggled: App.settings.preRoll = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormTextDelegate {
            readonly property bool measured: App.preRoll.active && App.preRoll.daily > 0
            icon.name: App.preRoll.held && App.preRoll.active ? "media-playback-pause" : "network-receive"
            text: App.preRoll.held && App.preRoll.active ? qsTr("Paused on battery or a metered network")
                : measured ? qsTr("Now using %1 GB a day and %2 MB of memory").arg(Math.round(App.preRoll.daily * 10) / 10).arg(Math.round(App.preRoll.memory * 10) / 10)
                : qsTr("About %1 GB a day and %2 MB of memory for each camera").arg(Math.round(App.preRoll.typicalDaily(App.settings.preRollFull))).arg(Math.round(App.preRoll.typicalMemory(App.settings.preRollFull, App.settings.preRollSeconds)))
            description: measured ? qsTr("For all the cameras chosen, at the rate of the last seconds")
                : qsTr("Typically, and up to 64 MB more for the clips of the last alerts. Once on, it is measured here.")
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSpinBoxDelegate {
            enabled: App.settings.preRoll
            label: qsTr("Seconds to keep")
            from: 10; to: 120
            value: App.settings.preRollSeconds
            onValueChanged: App.settings.preRollSeconds = value
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            enabled: App.settings.preRoll
            text: qsTr("Main stream")
            description: qsTr("Sharper than the sub-stream, and much more to download. At most 32 MB is kept for a camera, which may be fewer seconds.")
            checked: App.settings.preRollFull
            onToggled: App.settings.preRollFull = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            enabled: App.settings.preRoll
            text: qsTr("Also on battery and metered networks")
            checked: App.settings.preRollAlways
            onToggled: App.settings.preRollAlways = checked
        }
    }

    FormCard.FormHeader {
        visible: App.settings.preRoll
        title: qsTr("Pre-roll for These Cameras")
    }
    FormCard.FormCard {
        visible: App.settings.preRoll
        Repeater {
            model: App.cameras
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.cameraName(modelData)
                // (Written for the muted cameras: a list with a name in it.)
                checked: App.client.isCameraMuted(App.settings.preRollCameras, modelData)
                onToggled: App.settings.preRollCameras = App.client.withCameraMuted(App.settings.preRollCameras, modelData, checked)
            }
        }
    }
}
