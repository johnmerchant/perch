pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Settings: the rules for acting on alerts.
ColumnLayout {
    spacing: 0

    FormCard.FormHeader { title: qsTr("Act on Alerts") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Act on alerts")
            description: App.actions.canRun
                ? qsTr("Run a program or pause media players when Frigate sees something, by rules you write. Also while notifications are paused.")
                : qsTr("Pause media players when Frigate sees something, by rules you write. Programs can't be run from inside a Flatpak or Snap.")
            checked: App.settings.alertActions
            onToggled: App.settings.alertActions = checked
        }
        Repeater {
            model: App.actions.rows
            FormCard.FormButtonDelegate {
                id: row
                required property int key
                required property bool on
                required property string title
                required property string when
                visible: App.settings.alertActions
                icon.name: "system-run"
                text: row.title
                description: row.when
                onClicked: App.window.pageStack.push(Qt.resolvedUrl("AlertRulePage.qml"), { key: row.key })
                trailing: RowLayout {
                    Controls.Switch {
                        checked: row.on
                        Accessible.name: qsTr("Use this rule")
                        onToggled: App.settings.alertRules = App.actions.withRuleOn(row.key, checked)
                    }
                    Controls.ToolButton {
                        icon.name: "edit-delete"
                        text: qsTr("Delete Rule")
                        display: Controls.AbstractButton.IconOnly
                        onClicked: App.settings.alertRules = App.actions.withoutRule(row.key)
                        Controls.ToolTip.text: text
                        Controls.ToolTip.visible: hovered
                    }
                }
            }
        }
        FormCard.FormButtonDelegate {
            visible: App.settings.alertActions
            icon.name: "list-add"
            text: qsTr("Add Rule…")
            onClicked: App.window.pageStack.push(Qt.resolvedUrl("AlertRulePage.qml"))
        }
        FormCard.FormTextDelegate {
            visible: App.settings.alertActions && App.actions.last !== ""
            icon.name: App.actions.lastFailed ? "data-warning" : "data-success"
            text: qsTr("Last action")
            description: App.actions.last
        }
    }
}
