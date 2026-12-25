import QtQuick
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A small chart of one series in `health.history`, drawn by FrigateHealth.
Image {
    id: chart
    property FrigateHealth health
    property string series
    /// The top of the chart; 0 for the series' own.
    property real most: 0
    property color color: Kirigami.Theme.highlightColor

    implicitWidth: Kirigami.Units.gridUnit * 8
    implicitHeight: Kirigami.Units.gridUnit * 2
    visible: series !== ""
    cache: false
    fillMode: Image.Stretch
    sourceSize: Qt.size(Math.max(1, width), Math.max(1, height))
    source: series !== "" && health && width > 1 && height > 1
        ? health.chart(health.history[series], most, width, height, color) : ""
}
