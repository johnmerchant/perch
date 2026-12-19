pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// One figure on the System page's overview: what it is, its value large,
// a line under it, and either a bar (how full) or a small chart of its
// last hours, drawn by FrigateHealth.
Kirigami.AbstractCard {
    id: card

    property string title
    property string iconName
    property string value
    property string detail
    /// Something is wrong: the line under the value says what.
    property bool warning: false
    /// How full, from 0 to 1, as a bar; none when below 0.
    property real fraction: -1
    /// The chart: a series in `health.history` ("cpu", "detector", "gpu"),
    /// from 0 to `chartMax` (0: to the series' own top). None when empty.
    property FrigateHealth health
    property string series
    property real chartMax: 0

    Layout.fillWidth: true
    Layout.minimumWidth: Kirigami.Units.gridUnit * 11
    Layout.preferredHeight: Kirigami.Units.gridUnit * 7

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing
        RowLayout {
            spacing: Kirigami.Units.smallSpacing
            Kirigami.Icon {
                source: card.iconName
                implicitWidth: Kirigami.Units.iconSizes.small
                implicitHeight: Kirigami.Units.iconSizes.small
            }
            Controls.Label {
                Layout.fillWidth: true
                text: card.title
                elide: Text.ElideRight
                opacity: 0.8
            }
        }
        Kirigami.Heading {
            Layout.fillWidth: true
            level: 1
            text: card.value
            elide: Text.ElideRight
        }
        Controls.Label {
            Layout.fillWidth: true
            text: card.detail
            visible: card.detail !== ""
            elide: Text.ElideRight
            font: Kirigami.Theme.smallFont
            color: card.warning ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
            opacity: card.warning ? 1 : 0.7
        }
        Controls.ProgressBar {
            Layout.fillWidth: true
            visible: card.fraction >= 0
            from: 0; to: 1
            value: Math.max(0, card.fraction)
        }
        Image {
            id: chart
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: Kirigami.Units.gridUnit
            visible: card.series !== ""
            cache: false
            fillMode: Image.Stretch
            sourceSize: Qt.size(Math.max(1, width), Math.max(1, height))
            source: card.series !== "" && card.health && width > 1 && height > 1
                ? card.health.chart(card.health.history[card.series], card.chartMax, width, height,
                                    card.warning ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.highlightColor)
                : ""
        }
        Item {
            // Cards without a chart keep their figures at the top.
            Layout.fillHeight: true
            visible: card.series === ""
        }
    }
}
