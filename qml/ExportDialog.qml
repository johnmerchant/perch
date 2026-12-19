import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Ask Frigate to export a camera's recordings over a period: a day and two
// times, checked against the recordings first; from Frigate 0.18, into a
// case.
FormCard.FormCardDialog {
    id: dialog
    property string camera
    property real start: 0
    property real end: 0

    title: qsTr("Export Recording")
    standardButtons: Controls.Dialog.Cancel | Controls.Dialog.Ok

    readonly property string _camera: App.cameras[cameraBox.currentIndex] ?? ""
    readonly property real _start: coverage.periodStart(dayField.text, fromField.text, toField.text)
    readonly property real _end: coverage.periodEnd(dayField.text, fromField.text, toField.text)

    ExportLibrary {
        id: lib
        version: App.client.version
        unfiledText: qsTr("None")
        onExported: App.noticeRaised(qsTr("Export started. It will appear under Exports when it is ready."))
        onFailed: App.errorRaised(lib.error)
    }
    RecordingCoverage {
        id: coverage
        camera: dialog.visible ? dialog._camera : ""
        start: dialog._start
        end: dialog._end
    }

    onOpened: {
        nameField.text = App.client.cameraName(camera) + " " + Qt.formatDateTime(new Date(start * 1000), "yyyy-MM-dd HH:mm")
        dayField.text = Qt.formatDate(new Date(start * 1000), "yyyy-MM-dd")
        fromField.text = Qt.formatTime(new Date(start * 1000), "HH:mm:ss")
        toField.text = Qt.formatTime(new Date(end * 1000), "HH:mm:ss")
        cameraBox.currentIndex = Math.max(0, App.cameras.indexOf(camera))
        caseBox.currentIndex = 0
        if (lib.casesAvailable) lib.reload()
    }

    onAccepted: lib.startExport(_camera, _start, _end, nameField.text, lib.casesAvailable ? caseBox.currentValue : "")

    FormCard.FormTextFieldDelegate { id: nameField; label: qsTr("Name") }
    FormCard.FormDelegateSeparator {}
    FormCard.FormComboBoxDelegate {
        id: cameraBox
        text: qsTr("Camera")
        model: App.client.cameraNames(App.cameras)
    }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextFieldDelegate { id: dayField; label: qsTr("Day"); placeholderText: "yyyy-MM-dd" }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextFieldDelegate { id: fromField; label: qsTr("From"); placeholderText: "HH:mm:ss" }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextFieldDelegate {
        id: toField
        label: qsTr("To")
        placeholderText: "HH:mm:ss"
        status: Kirigami.MessageType.Error
        statusMessage: isNaN(dialog._start) || isNaN(dialog._end) ? qsTr("Type the day as yyyy-MM-dd and the times as HH:mm.") : ""
    }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextDelegate {
        icon.name: coverage.state === "full" ? "dialog-ok-apply"
            : coverage.state === "partial" || coverage.state === "none" ? "data-warning" : "view-calendar-day"
        text: coverage.state === "checking" ? qsTr("Checking the recordings…")
            : coverage.state === "full" ? qsTr("Recordings cover the whole period")
            : coverage.state === "partial" ? qsTr("Recordings cover %1 of %2").arg(App.duration(coverage.covered)).arg(App.duration(coverage.length))
            : coverage.state === "none" ? qsTr("No recordings in this period")
            : coverage.state === "unknown" ? qsTr("Could not check the recordings")
            : qsTr("Recordings")
        description: coverage.state === "partial" ? qsTr("%n gap(s) without recordings: the export skips them.", "", coverage.gaps)
            : coverage.state === "none" ? qsTr("There is nothing to export.") : ""
    }
    FormCard.FormDelegateSeparator { visible: lib.casesAvailable }
    FormCard.FormComboBoxDelegate {
        id: caseBox
        visible: lib.casesAvailable
        text: qsTr("Case")
        model: lib.choices
        textRole: "label"
        valueRole: "key"
    }
}
