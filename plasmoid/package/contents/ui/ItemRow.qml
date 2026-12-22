// One review item in the applet's lists, or one notification about one:
// its thumbnail, what and where, and a button to mark it reviewed.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

PlasmaComponents3.ItemDelegate {
    id: row

    property var item
    property string title: item.labels || ""
    property string subtitle: (item.cameraTitle || "") + (item.ago ? " · " + item.ago : "")
    readonly property bool playable: !!item.clip
    /// The camera's live stream and shape, while the item is still going
    /// on; empty once it is over.
    property string liveUrl
    property real liveAspect: 0
    /// The popup is open.
    property bool shown: true

    /// Play it in the popup.
    signal opened(var item)
    signal markReviewed(string id)

    enabled: playable || item.severity === "connection"
    onClicked: if (playable) opened(item)
    Accessible.name: title + ", " + subtitle

    // Rest the pointer on a row to see it move in its thumbnail; passing
    // over the list opens nothing.
    Timer {
        id: rest
        interval: 400
        running: row.hovered && row.shown && row.playable
        onTriggered: video.active = true
    }
    Connections {
        target: row
        function onHoveredChanged() { if (!row.hovered) video.active = false }
        function onShownChanged() { if (!row.shown) video.active = false }
    }

    contentItem: RowLayout {
        spacing: Kirigami.Units.largeSpacing
        Rectangle {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 6
            Layout.preferredHeight: Kirigami.Units.gridUnit * 3.375
            color: "black"
            radius: Kirigami.Units.cornerRadius
            clip: true
            visible: row.item.severity !== "connection"
            Image {
                anchors.fill: parent
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                source: row.item.thumb || ""
            }
            Loader {
                id: video
                anchors.fill: parent
                active: false
                // The thumbnail shows until there is a picture.
                opacity: item && (item as VideoPreview).started ? 1 : 0
                sourceComponent: VideoPreview {
                    compact: true
                    live: row.liveUrl !== ""
                    source: live ? row.liveUrl : row.item.clip || ""
                    aspect: live ? row.liveAspect : 0
                }
            }
            Rectangle {
                anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
                width: 3
                color: row.item.severity === "alert" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
            }
        }
        Kirigami.Icon {
            visible: row.item.severity === "connection"
            source: "network-disconnect"
            Layout.preferredWidth: Kirigami.Units.iconSizes.medium
            Layout.preferredHeight: Kirigami.Units.iconSizes.medium
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0
            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: row.title
                font.weight: row.item.reviewed === false ? Font.Bold : Font.Normal
                elide: Text.ElideRight
            }
            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: row.subtitle
                opacity: 0.7
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }
        }
        PlasmaComponents3.ToolButton {
            visible: row.item.reviewed === false
            icon.name: "checkmark"
            text: i18n("Mark reviewed")
            display: PlasmaComponents3.AbstractButton.IconOnly
            onClicked: row.markReviewed(row.item.id)
            PlasmaComponents3.ToolTip { text: parent.text }
        }
    }
}
