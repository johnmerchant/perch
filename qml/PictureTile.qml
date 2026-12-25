import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami

// A picture in a grid, with only its objects' icons and the time on it. What
// else there is to know shows when it is hovered or focused, or, if
// `captionHeight` leaves room, in two lines under it.
Controls.ItemDelegate {
    id: tile
    property url picture
    /// The objects' icons, comma-separated.
    property string icons
    /// Along the bottom: on the left, and on the right.
    property string note
    property string detail
    /// Everything about it, for the tooltip and screen readers.
    property string about
    /// Marks in the top right corner.
    property string mark
    property color markColor: "white"
    property bool reviewed: false
    /// The lines under the picture, and the height they have (0: none).
    property string caption
    property string captionDetail
    property real captionHeight: 0

    /// Focused by the keyboard, so its tooltip shows.
    property bool keyed: false
    onActiveFocusChanged: if (!activeFocus) keyed = false
    Keys.onReleased: keyed = true
    Keys.onReturnPressed: clicked()
    Keys.onEnterPressed: clicked()

    padding: Kirigami.Units.smallSpacing
    bottomPadding: Kirigami.Units.smallSpacing + captionHeight
    hoverEnabled: true
    Accessible.name: about
    Controls.ToolTip.text: about
    Controls.ToolTip.visible: hovered || visualFocus || keyed
    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay

    Column {
        visible: tile.captionHeight > 0
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: Kirigami.Units.smallSpacing * 1.5 }
        height: tile.captionHeight - Kirigami.Units.smallSpacing
        opacity: tile.reviewed ? 0.6 : 1
        Controls.Label {
            width: parent.width
            text: tile.caption
            textFormat: Text.PlainText
            elide: Text.ElideRight
            font.bold: true
        }
        Controls.Label {
            width: parent.width
            text: tile.captionDetail
            textFormat: Text.PlainText
            elide: Text.ElideRight
            font: Kirigami.Theme.smallFont
            opacity: 0.8
        }
    }

    background: null
    contentItem: Rectangle {
        radius: Kirigami.Units.cornerRadius
        color: "black"
        clip: true

        Image {
            anchors.fill: parent
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            source: tile.picture
            sourceSize.width: Kirigami.Units.gridUnit * 20 * Screen.devicePixelRatio
            opacity: tile.reviewed ? 0.5 : 1
        }
        Rectangle {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: noteLabel.implicitHeight + Kirigami.Units.largeSpacing * 2
            gradient: Gradient {
                GradientStop { position: 0; color: "transparent" }
                GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.7) }
            }
        }
        Controls.Label {
            id: noteLabel
            anchors { left: parent.left; bottom: parent.bottom; margins: Kirigami.Units.smallSpacing * 1.5 }
            width: Math.min(implicitWidth, parent.width - Kirigami.Units.smallSpacing * 3)
            text: tile.note
            color: "white"
            elide: Text.ElideRight
            font: Kirigami.Theme.smallFont
        }
        Controls.Label {
            anchors {
                left: noteLabel.right; right: parent.right; bottom: parent.bottom
                margins: Kirigami.Units.smallSpacing * 1.5
            }
            visible: width >= implicitWidth
            text: tile.detail
            color: "white"
            horizontalAlignment: Text.AlignRight
            font: Kirigami.Theme.smallFont
        }
        Rectangle {
            visible: tile.icons !== ""
            anchors { left: parent.left; top: parent.top; margins: Kirigami.Units.smallSpacing }
            width: iconRow.implicitWidth + Kirigami.Units.smallSpacing * 3
            height: iconRow.implicitHeight + Kirigami.Units.smallSpacing
            radius: height / 2
            color: Qt.rgba(0, 0, 0, 0.55)
            Row {
                id: iconRow
                anchors.centerIn: parent
                spacing: Kirigami.Units.smallSpacing
                Repeater {
                    model: tile.icons === "" ? [] : tile.icons.split(",")
                    Kirigami.Icon {
                        required property string modelData
                        source: modelData
                        color: "white"
                        isMask: true
                        width: Kirigami.Units.iconSizes.small; height: width
                    }
                }
            }
        }
        Rectangle {
            visible: tile.mark !== "" || tile.reviewed
            anchors { right: parent.right; top: parent.top; margins: Kirigami.Units.smallSpacing }
            width: markRow.implicitWidth + Kirigami.Units.smallSpacing * 3
            height: markRow.implicitHeight + Kirigami.Units.smallSpacing
            radius: height / 2
            color: Qt.rgba(0, 0, 0, 0.55)
            Row {
                id: markRow
                anchors.centerIn: parent
                spacing: Kirigami.Units.smallSpacing
                Kirigami.Icon {
                    visible: tile.mark !== ""
                    source: tile.mark
                    color: tile.markColor
                    isMask: true
                    width: Kirigami.Units.iconSizes.small; height: width
                }
                Kirigami.Icon {
                    visible: tile.reviewed
                    source: "checkmark"
                    color: "white"
                    isMask: true
                    width: Kirigami.Units.iconSizes.small; height: width
                }
            }
        }
        Rectangle {
            anchors.fill: parent
            visible: tile.hovered || tile.activeFocus
            radius: parent.radius
            color: "transparent"
            border.width: 2
            border.color: Kirigami.Theme.highlightColor
        }
    }
}
