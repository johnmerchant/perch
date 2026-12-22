// What is wrong with Frigate or its cameras now, at the top of the popup:
// what, since when, and why. Nothing when all is well.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: list

    /// Each {title, text, icon, since}.
    property var problems: []

    /// Show them in Perch.
    signal opened()

    /// The time, with the day when it was not today.
    function since(at) {
        const d = new Date(at * 1000)
        return d.toDateString() === new Date().toDateString()
            ? d.toLocaleTimeString(Qt.locale(), Locale.ShortFormat) : d.toLocaleString(Qt.locale(), Locale.ShortFormat)
    }

    visible: problems.length > 0
    spacing: 0

    Repeater {
        // The rest are in Perch.
        model: list.problems.slice(0, 3)
        PlasmaComponents3.ItemDelegate {
            id: row
            required property var modelData
            Layout.fillWidth: true
            onClicked: list.opened()
            Accessible.name: modelData.title + ", " + modelData.text
            contentItem: RowLayout {
                spacing: Kirigami.Units.largeSpacing
                Kirigami.Icon {
                    source: row.modelData.icon
                    fallback: "data-warning"
                    Layout.preferredWidth: Kirigami.Units.iconSizes.medium
                    Layout.preferredHeight: Kirigami.Units.iconSizes.medium
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0
                    PlasmaComponents3.Label {
                        Layout.fillWidth: true
                        text: i18n("%1 since %2", row.modelData.title, list.since(row.modelData.since))
                        color: Kirigami.Theme.negativeTextColor
                        elide: Text.ElideRight
                    }
                    PlasmaComponents3.Label {
                        Layout.fillWidth: true
                        text: row.modelData.text
                        font: Kirigami.Theme.smallFont
                        opacity: 0.8
                        wrapMode: Text.Wrap
                    }
                }
            }
        }
    }
    PlasmaComponents3.Label {
        Layout.fillWidth: true
        Layout.margins: Kirigami.Units.smallSpacing
        visible: list.problems.length > 3
        horizontalAlignment: Text.AlignHCenter
        text: i18n("And %1 more", list.problems.length - 3)
        font: Kirigami.Theme.smallFont
        opacity: 0.8
    }
}
