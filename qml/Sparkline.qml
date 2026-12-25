import QtQuick
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Item {
    id: chart
    property FrigateHealth health
    property string series
    property real most: 0
    property color color: Kirigami.Theme.highlightColor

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
