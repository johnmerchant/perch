import QtQuick
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A small chart of one series in `health.history`, drawn by FrigateHealth.
Item {
    id: chart
    property FrigateHealth health
    property string series
    /// The top of the chart; 0 for the series' own.
    property real most: 0
    property color color: Kirigami.Theme.highlightColor

    // An Image's own implicit size is its picture's.
    implicitWidth: Kirigami.Units.gridUnit * 8
    implicitHeight: Kirigami.Units.gridUnit * 2
    visible: series !== ""

    Image {
        anchors.fill: parent
        cache: false
        fillMode: Image.Stretch
        sourceSize: Qt.size(Math.max(1, width), Math.max(1, height))
        source: chart.series !== "" && chart.health && width > 1 && height > 1
            ? chart.health.chart(chart.health.history[chart.series], chart.most, width, height, chart.color) : ""
    }
}
