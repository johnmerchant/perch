pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// How long each of Frigate's enrichments takes: descriptions, semantic
// search, faces, license plates and classification. Nothing without any.
ColumnLayout {
    id: section
    required property FrigateHealth health
    /// How long the charts cover, in words.
    property string span

    visible: cards.count > 0
    Layout.fillWidth: true
    spacing: 0

    FormCard.FormHeader { title: qsTr("Enrichments") }
    GridLayout {
        Layout.fillWidth: true
        Layout.margins: Kirigami.Units.largeSpacing
        Layout.topMargin: 0
        columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 13)))
        columnSpacing: Kirigami.Units.largeSpacing
        rowSpacing: Kirigami.Units.largeSpacing
        uniformCellWidths: true
        Repeater {
            id: cards
            model: section.health.overview.enrichments.length
            HealthCard {
                // By index, so each card updates in place with every reading.
                required property int index
                readonly property real rate: section.health.overview.enrichments[index]?.rate ?? -1
                title: section.health.overview.enrichments[index]?.name ?? ""
                iconName: "tools-wizard"
                value: section.health.overview.enrichments[index]?.speed ?? ""
                detail: qsTr("Average %1 · peak %2").arg(section.health.overview.enrichments[index]?.average ?? "")
                    .arg(section.health.overview.enrichments[index]?.peak ?? "")
                note: rate > 0 ? qsTr("%1 a second").arg(rate) : qsTr("Not running now")
                health: section.health
                series: section.health.overview.enrichments[index]?.series ?? ""
            }
        }
    }
    Controls.Label {
        Layout.fillWidth: true
        Layout.leftMargin: Kirigami.Units.largeSpacing
        Layout.rightMargin: Kirigami.Units.largeSpacing
        text: qsTr("How long each takes for one item, and how often it runs. %1.").arg(section.span)
        wrapMode: Text.Wrap
        font: Kirigami.Theme.smallFont
        opacity: 0.7
    }
}
