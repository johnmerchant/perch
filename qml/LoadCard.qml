pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// The server's CPU and memory over the last hours, on one chart.
Kirigami.AbstractCard {
    id: card
    required property FrigateHealth health
    /// How long the chart covers, in words.
    property string span

    Layout.fillWidth: true

    component Figure: ColumnLayout {
        id: figure
        property string name
        property real value: -1
        property color color
        property bool dashed: false
        spacing: 0
        RowLayout {
            spacing: Kirigami.Units.smallSpacing
            Row {
                spacing: 2
                Repeater {
                    model: figure.dashed ? 2 : 1
                    Rectangle { width: Kirigami.Units.gridUnit / (figure.dashed ? 2.5 : 1); height: 2; color: figure.color }
                }
            }
            Controls.Label { text: figure.name; opacity: 0.8 }
        }
        Kirigami.Heading { level: 1; text: figure.value >= 0 ? qsTr("%1%").arg(Math.round(figure.value)) : "—" }
    }

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing
        RowLayout {
            spacing: Kirigami.Units.gridUnit * 2
            Figure { name: qsTr("CPU"); value: card.health.overview.cpu; color: Kirigami.Theme.highlightColor }
            Figure { name: qsTr("Memory"); value: card.health.overview.mem; color: Kirigami.Theme.textColor; dashed: true }
            Item { Layout.fillWidth: true }
            Controls.Label { Layout.alignment: Qt.AlignTop; text: card.span; font: Kirigami.Theme.smallFont; opacity: 0.7 }
        }
        RowLayout {
            spacing: Kirigami.Units.smallSpacing
            Image {
                id: chart
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 7
                cache: false
                sourceSize: Qt.size(Math.max(1, width), Math.max(1, height))
                source: width > 1 ? card.health.loadChart(card.health.history, width, height,
                    Kirigami.Theme.highlightColor, Kirigami.Theme.textColor, Kirigami.Theme.textColor) : ""
            }
            ColumnLayout {
                Layout.fillHeight: true
                Layout.fillWidth: false
                spacing: 0
                Controls.Label { text: qsTr("%1%").arg(100); font: Kirigami.Theme.smallFont; opacity: 0.7 }
                Item { Layout.fillHeight: true }
                Controls.Label { text: qsTr("%1%").arg(50); font: Kirigami.Theme.smallFont; opacity: 0.7 }
                Item { Layout.fillHeight: true }
                Controls.Label { text: qsTr("%1%").arg(0); font: Kirigami.Theme.smallFont; opacity: 0.7 }
            }
        }
        Item {
            Layout.preferredWidth: chart.width
            Layout.preferredHeight: Kirigami.Units.gridUnit
            Repeater {
                model: card.health.history.ticks.length
                Controls.Label {
                    required property int index
                    readonly property real at: card.health.history.ticks[index]?.at ?? 0
                    x: Math.max(0, Math.min(chart.width - width, at * chart.width - width / 2))
                    text: App.time(card.health.history.ticks[index]?.time ?? 0)
                    font: Kirigami.Theme.smallFont
                    opacity: 0.7
                }
            }
        }
    }
}
