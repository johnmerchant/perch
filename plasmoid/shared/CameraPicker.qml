// The cameras to show, ticked in a settings page.
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: picker

    /// The names ticked.
    property var selected: []
    /// What happens with none ticked.
    property string whenNone: ""
    readonly property var cameras: app.connected && app.status.cameras ? app.status.cameras : []

    spacing: Kirigami.Units.smallSpacing

    PerchApp { id: app; ask: "cameras"; Component.onCompleted: refresh() }

    Repeater {
        model: picker.cameras
        QQC2.CheckBox {
            required property var modelData
            text: modelData.title
            checked: Array.from(picker.selected).indexOf(modelData.name) >= 0
            onToggled: {
                const others = Array.from(picker.selected).filter(n => n !== modelData.name)
                picker.selected = checked ? others.concat([modelData.name]) : others
            }
        }
    }
    QQC2.Label {
        Layout.fillWidth: true
        Layout.maximumWidth: Kirigami.Units.gridUnit * 18
        visible: text !== ""
        wrapMode: Text.Wrap
        opacity: 0.7
        text: !app.status ? "" : picker.cameras.length === 0
            ? i18n("Start Perch and connect it to Frigate to choose cameras.")
            : Array.from(picker.selected).length === 0 ? picker.whenNone : ""
    }
}
