pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Is Frigate still watching? Which faults to tell the user of, for which
// cameras, and how soon.
ColumnLayout {
    id: watch
    Layout.fillWidth: true
    spacing: 0

    readonly property bool on: App.settings.healthWatch

    FormCard.FormHeader { title: qsTr("Health Watch") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Tell me when Frigate stops watching")
            description: qsTr("Once when something goes wrong, and once when it is over")
            checked: watch.on
            onToggled: App.settings.healthWatch = checked
        }
        FormCard.FormDelegateSeparator { visible: watch.on }
        FormCard.FormSwitchDelegate {
            visible: watch.on
            text: qsTr("Server")
            description: qsTr("Frigate cannot be reached, has stopped, or needs a new login")
            checked: App.settings.notifyConnection
            onToggled: App.settings.notifyConnection = checked
        }
        FormCard.FormDelegateSeparator { visible: watch.on }
        FormCard.FormSwitchDelegate {
            visible: watch.on
            text: qsTr("Camera offline or frozen")
            description: qsTr("Frigate gets no frames from a camera, or skips them all. A frozen picture is noticed when Perch has pictures to compare: from the tray, the camera grid, or the checks below.")
            checked: App.settings.notifyCameraOffline
            onToggled: App.settings.notifyCameraOffline = checked
        }
        FormCard.FormDelegateSeparator { visible: watch.on }
        FormCard.FormSwitchDelegate {
            visible: watch.on
            text: qsTr("Camera black or covered")
            description: qsTr("Looks at a small picture of each camera every 3 minutes")
            checked: App.settings.watchCovered
            onToggled: App.settings.watchCovered = checked
        }
        FormCard.FormDelegateSeparator { visible: watch.on }
        FormCard.FormSwitchDelegate {
            visible: watch.on
            text: qsTr("Camera moved")
            description: qsTr("Looks at the same small pictures. Learns each camera's usual view over its first day. Not for PTZ cameras.")
            checked: App.settings.watchMoved
            onToggled: App.settings.watchMoved = checked
        }
        FormCard.FormDelegateSeparator { visible: watch.on }
        FormCard.FormSpinBoxDelegate {
            visible: watch.on
            label: qsTr("Tell me after (minutes)")
            from: 1; to: 60
            value: App.settings.watchMinutes
            onValueChanged: App.settings.watchMinutes = value
        }
    }

    FormCard.FormHeader { title: qsTr("Watch These Cameras"); visible: watch.on }
    FormCard.FormCard {
        visible: watch.on
        Repeater {
            model: App.cameras
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.cameraName(modelData)
                checked: !App.client.isCameraMuted(App.settings.watchIgnored, modelData)
                onToggled: App.settings.watchIgnored = App.client.withCameraMuted(App.settings.watchIgnored, modelData, !checked)
            }
        }
    }
}
