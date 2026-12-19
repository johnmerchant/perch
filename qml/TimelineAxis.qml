pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// History's time axis: over the lanes, the ticks down them and the
// playhead; under them (`labels`), the times. Steps follow the zoom; a
// day's first tick names the day.
Item {
    id: axis
    required property TimelineView timeline
    /// The playhead (Unix seconds), 0 for none.
    property real position: 0
    /// Times along the bottom, with short marks, in place of lines.
    property bool labels: false

    Repeater {
        model: axis.timeline.ticks
        Item {
            id: tick
            required property real time
            required property bool major
            required property bool midnight
            x: (time - axis.timeline.start) * axis.timeline.scale
            height: axis.height
            Rectangle {
                width: 1
                height: axis.labels ? Kirigami.Units.smallSpacing * (tick.major ? 2 : 1) : axis.height
                color: Kirigami.Theme.textColor
                opacity: axis.labels ? 0.5 : tick.midnight ? 0.5 : tick.major ? 0.25 : 0.1
            }
            Controls.Label {
                // Whole, or not at all.
                visible: axis.labels && tick.major && tick.x + x + implicitWidth <= axis.width
                anchors.bottom: parent.bottom
                x: 2
                text: tick.midnight ? Qt.formatDate(new Date(tick.time * 1000), "ddd d") : App.time(tick.time)
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                font.bold: tick.midnight
                opacity: 0.7
            }
        }
    }

    Rectangle {
        visible: !axis.labels && axis.position >= axis.timeline.start && axis.position <= axis.timeline.start + axis.timeline.span
        x: (axis.position - axis.timeline.start) * axis.timeline.scale - 1
        width: 2
        height: axis.height
        color: Kirigami.Theme.highlightColor
    }
}
