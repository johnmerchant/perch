import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Ask Frigate to export a camera's recordings between two times.
FormCard.FormCardDialog {
    id: dialog
    property string camera
    property real start: 0
    property real end: 0

    title: qsTr("Export Recording")
    standardButtons: Controls.Dialog.Cancel | Controls.Dialog.Ok

    readonly property real _start: App.client.parseLocalTime(startField.text)
    readonly property real _end: App.client.parseLocalTime(endField.text)

    onOpened: {
        nameField.text = App.client.cameraName(camera) + " " + Qt.formatDateTime(new Date(start * 1000), "yyyy-MM-dd HH:mm")
        startField.text = App.client.formatLocalTime(start)
        endField.text = App.client.formatLocalTime(end)
        cameraBox.currentIndex = Math.max(0, App.cameras.indexOf(camera))
    }

    onAccepted: {
        if (isNaN(_start) || isNaN(_end) || _end <= _start)
            App.errorRaised(qsTr("The export's end must come after its start."))
        else
            exportRequest.sendTo("POST", "/api/export/" + App.cameras[cameraBox.currentIndex] + "/start/"
                                 + Math.floor(_start) + "/end/" + Math.ceil(_end),
                                 { source: "recordings", name: nameField.text })
    }

    FrigateRequest {
        id: exportRequest
        onFinished: exportRequest.ok
            ? App.noticeRaised(qsTr("Export started. It will appear under Exports when it is ready."))
            : App.errorRaised(qsTr("Could not start the export: %1").arg(exportRequest.error))
    }

    FormCard.FormTextFieldDelegate { id: nameField; label: qsTr("Name") }
    FormCard.FormDelegateSeparator {}
    FormCard.FormComboBoxDelegate {
        id: cameraBox
        text: qsTr("Camera")
        model: App.client.cameraNames(App.cameras)
    }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextFieldDelegate { id: startField; label: qsTr("Start"); placeholderText: "yyyy-MM-dd HH:mm:ss" }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextFieldDelegate { id: endField; label: qsTr("End"); placeholderText: "yyyy-MM-dd HH:mm:ss" }
}
