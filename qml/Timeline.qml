pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A day from midnight to midnight: motion as bars, review segments as
// coloured spans, and the playing position. Click to pick a moment.
// Stacked one per camera, only the last shows the hours (`axis`).
Item {
    id: line
    property real dayStart: 0
    property var motion: []   // [{start_time, motion 0-100}]
    property var reviews: []  // review segments
    property real position: 0 // Unix seconds, 0 for none
    property bool axis: true   // hour labels under the line
    property bool highlighted: false
    property bool background: true
    readonly property real _axis: axis ? Kirigami.Units.gridUnit : 0
    readonly property real span: 86400

    signal picked(real time)

    implicitHeight: axis ? Kirigami.Units.gridUnit * 4 : Kirigami.Units.gridUnit * 1.6

    function posX(t: real): real { return (t - dayStart) / span * width }

    Rectangle {
        anchors.fill: parent
        visible: line.background
        color: line.highlighted ? Qt.alpha(Kirigami.Theme.highlightColor, 0.18) : Kirigami.Theme.alternateBackgroundColor
        radius: Kirigami.Units.cornerRadius
    }

    // Motion
    Repeater {
        model: line.motion
        Rectangle {
            required property var modelData
            x: line.posX(modelData.start_time)
            width: Math.max(1, line.width * 300 / line.span)
            height: (line.height - line._axis) * modelData.motion / 100
            anchors.bottom: parent.bottom
            anchors.bottomMargin: line._axis
            color: Kirigami.Theme.disabledTextColor
            opacity: 0.6
        }
    }

    // Review segments
    Repeater {
        model: line.reviews
        Rectangle {
            required property var modelData
            x: line.posX(modelData.start_time)
            width: Math.max(3, line.posX(modelData.end_time || Date.now() / 1000) - x)
            y: 0
            height: Kirigami.Units.smallSpacing * 2
            radius: height / 2
            color: modelData.severity === "alert" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
        }
    }

    // Hours
    Repeater {
        model: 25
        Item {
            id: tick
            required property int index
            x: line.width * index / 24
            height: line.height
            Rectangle {
                width: 1
                height: line.axis ? (tick.index % 6 === 0 ? Kirigami.Units.gridUnit * 0.6 : Kirigami.Units.gridUnit * 0.3) : line.height
                anchors.bottom: parent.bottom
                anchors.bottomMargin: line.axis ? line._axis - height : 0
                color: Kirigami.Theme.textColor
                opacity: line.axis ? 0.4 : (tick.index % 6 === 0 ? 0.35 : 0.12)
            }
            Controls.Label {
                visible: line.axis && tick.index % 3 === 0 && tick.index < 24
                text: (tick.index < 10 ? "0" : "") + tick.index + ":00"
                font: Kirigami.Theme.smallFont
                opacity: 0.7
                anchors.bottom: parent.bottom
                x: 2
            }
        }
    }

    // Position
    Rectangle {
        visible: line.position >= line.dayStart && line.position < line.dayStart + line.span
        x: line.posX(line.position) - 1
        width: 2
        height: line.height
        color: Kirigami.Theme.highlightColor
    }

    // Hover time
    Rectangle {
        visible: hover.hovered
        x: hover.point.position.x
        width: 1
        height: line.height
        color: Kirigami.Theme.textColor
        opacity: 0.5
        Controls.ToolTip.visible: hover.hovered
        Controls.ToolTip.text: App.time(line.dayStart + hover.point.position.x / line.width * line.span)
    }
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: (point) => line.picked(line.dayStart + point.position.x / line.width * line.span) }
}
