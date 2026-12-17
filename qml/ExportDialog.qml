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

    readonly property string _fmt: "yyyy-MM-dd HH:mm:ss"
    function _parse(text) {
        const d = Date.fromLocaleString(Qt.locale("C"), text, _fmt)
        return isNaN(d.getTime()) ? NaN : d.getTime() / 1000
    }

    onOpened: {
        nameField.text = App.cameraName(camera) + " " + Qt.formatDateTime(new Date(start * 1000), "yyyy-MM-dd HH:mm")
        startField.text = Qt.formatDateTime(new Date(start * 1000), _fmt)
        endField.text = Qt.formatDateTime(new Date(end * 1000), _fmt)
        cameraBox.currentIndex = Math.max(0, App.cameras.indexOf(camera))
    }

    onAccepted: {
        const s = _parse(startField.text), e = _parse(endField.text)
        if (isNaN(s) || isNaN(e) || e <= s) {
            App.showError(qsTr("The export's end must come after its start."))
            return
        }
        const cam = App.cameras[cameraBox.currentIndex]
        App.send("POST", "/api/export/" + cam + "/start/" + Math.floor(s) + "/end/" + Math.ceil(e),
                 { source: "recordings", name: nameField.text }, (ok, data) => {
            if (ok)
                App.notice(qsTr("Export started. It will appear under Exports when it is ready."))
            else
                App.showError(qsTr("Could not start the export: %1").arg(data && data.message ? data.message : data))
        })
    }

    FormCard.FormTextFieldDelegate { id: nameField; label: qsTr("Name") }
    FormCard.FormDelegateSeparator {}
    FormCard.FormComboBoxDelegate {
        id: cameraBox
        text: qsTr("Camera")
        model: App.cameras.map(App.cameraName)
    }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextFieldDelegate { id: startField; label: qsTr("Start"); placeholderText: dialog._fmt }
    FormCard.FormDelegateSeparator {}
    FormCard.FormTextFieldDelegate { id: endField; label: qsTr("End"); placeholderText: dialog._fmt }
}
