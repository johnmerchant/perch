pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A review item on a camera's lane, or several that would overlap there
// (with their count): a span over its time, and unless the lane is small,
// a card with its thumbnail and objects. Red for alerts, orange for
// detections. Click plays from just before it; double-click opens it.
Item {
    id: card
    required property TimelineView timeline
    required property string camera
    required property bool small
    required property real laneWidth
    required property string review
    required property real start
    required property real end
    required property bool alert
    required property int count
    required property string labels
    required property string zones
    required property string thumb

    readonly property color color: alert ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
    readonly property real spanWidth: Math.max(3, (end - start) * timeline.scale)
    readonly property bool shown: x + width > 0 && x < laneWidth

    /// Clicked: play from just before it.
    signal activated()

    x: (start - timeline.start) * timeline.scale
    width: small ? spanWidth : Math.max(timeline.cardWidth, spanWidth)
    visible: shown

    // The span.
    Rectangle {
        width: card.spanWidth
        height: Kirigami.Units.smallSpacing * (card.small ? 2 : 1)
        radius: height / 2
        color: card.color
    }

    // The card.
    Rectangle {
        id: body
        visible: !card.small
        y: Kirigami.Units.smallSpacing + 1
        width: card.timeline.cardWidth
        height: card.height - y - 2
        radius: Kirigami.Units.cornerRadius
        color: Qt.alpha(card.color, 0.2)
        border.color: card.color
        border.width: hover.hovered ? 2 : 1
        clip: true

        Image {
            anchors { fill: parent; margins: body.border.width }
            source: card.shown && !card.small && card.thumb !== "" ? App.client.image(card.thumb) : ""
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            sourceSize.width: card.timeline.cardWidth * 2
        }
        Rectangle {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: body.border.width }
            height: caption.implicitHeight + 2
            color: Qt.rgba(0, 0, 0, 0.6)
            Controls.Label {
                id: caption
                anchors { fill: parent; leftMargin: 3; rightMargin: 3 }
                text: card.labels || qsTr("Motion")
                font: Kirigami.Theme.smallFont
                color: "white"
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
            }
        }
        // How many items this card stands for.
        Rectangle {
            visible: card.count > 1
            anchors { right: parent.right; top: parent.top; margins: 2 }
            width: Math.max(height, badge.implicitWidth + 6)
            height: badge.implicitHeight + 2
            radius: height / 2
            color: card.color
            Controls.Label {
                id: badge
                anchors.centerIn: parent
                text: card.count
                font: Kirigami.Theme.smallFont
                color: "white"
            }
        }
    }

    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        // Exclusive: the lane under the card mustn't take the click too.
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: card.activated()
        onDoubleTapped: App.window.openReview(card.timeline.review(card.review))
    }
    ClipDrag {
        enabled: !card.small
        picture: App.client.image(card.thumb)
        onPulled: App.window.dragOut.source.reviewItem(card.timeline.review(card.review), App.client.cameraName(card.camera), card.labels)
    }
    Controls.ToolTip.visible: hover.hovered
    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
    Controls.ToolTip.text: (card.count > 1 ? qsTr("%1 items: %2").arg(card.count).arg(card.labels || qsTr("Motion")) : (card.labels || qsTr("Motion")))
        + "\n" + App.client.cameraName(card.camera) + " · " + App.time(card.start) + " · " + App.duration(card.end - card.start)
        + (card.zones !== "" ? "\n" + qsTr("Zones: %1").arg(card.zones) : "")
        + "\n" + qsTr("Click to play from here, double-click to open")
}
