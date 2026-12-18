import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A review segment (alert or detection): thumbnail, what and where.
Controls.ItemDelegate {
    id: card
    required property var item
    property bool compact: false

    readonly property bool alert: item.severity === "alert"
    readonly property bool reviewed: !!item.has_been_reviewed
    readonly property bool ongoing: item.end_time === null || item.end_time === undefined
    /// Frigate's generative AI summary, once written: {title, shortSummary,
    /// scene, potential_threat_level (0 normal, 1 suspicious, 2 threat), ...}.
    readonly property var summary: (item.data && item.data.metadata) || null
    readonly property int threat: summary ? (summary.potential_threat_level || 0) : 0

    hoverEnabled: true
    padding: Kirigami.Units.smallSpacing

    contentItem: RowLayout {
        spacing: Kirigami.Units.largeSpacing

        Rectangle {
            Layout.preferredWidth: card.compact ? Kirigami.Units.gridUnit * 5 : Kirigami.Units.gridUnit * 9
            Layout.preferredHeight: Layout.preferredWidth * 9 / 16
            radius: Kirigami.Units.cornerRadius
            color: "black"
            clip: true
            Image {
                anchors.fill: parent
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                source: App.client.image(App.client.filePath(card.item.thumb_path))
                opacity: card.reviewed ? 0.6 : 1
            }
            Rectangle {
                anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
                width: 3
                color: card.alert ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing
                Kirigami.Icon {
                    visible: card.threat > 0
                    source: card.threat > 1 ? "security-low" : "security-medium"
                    color: card.threat > 1 ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
                    isMask: true
                    Layout.preferredWidth: Kirigami.Units.iconSizes.small
                    Layout.preferredHeight: Layout.preferredWidth
                    Controls.ToolTip.text: card.threat > 1 ? qsTr("Frigate's AI rates this a threat") : qsTr("Frigate's AI rates this suspicious")
                    Controls.ToolTip.visible: threatHover.hovered
                    HoverHandler { id: threatHover }
                }
                Controls.Label {
                    Layout.fillWidth: true
                    text: card.summary && card.summary.title ? card.summary.title : (App.client.labelsText(card.item) || qsTr("Motion"))
                    font.bold: !card.reviewed
                    elide: Text.ElideRight
                }
            }
            Controls.Label {
                Layout.fillWidth: true
                visible: !card.compact && !!(card.summary && card.summary.shortSummary)
                text: card.summary ? (card.summary.shortSummary || "") : ""
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                opacity: 0.8
                font: Kirigami.Theme.smallFont
            }
            Controls.Label {
                Layout.fillWidth: true
                text: App.client.cameraName(card.item.camera)
                    + ((card.item.data && card.item.data.zones && card.item.data.zones.length)
                       ? " · " + App.client.labelNames(card.item.data.zones).join(", ") : "")
                elide: Text.ElideRight
                opacity: 0.8
            }
            Controls.Label {
                Layout.fillWidth: true
                text: App.time(card.item.start_time) + " · "
                    + (card.ongoing ? qsTr("ongoing") : App.duration(card.item.end_time - card.item.start_time))
                opacity: 0.7
                font: Kirigami.Theme.smallFont
            }
        }

        Kirigami.Icon {
            visible: !card.compact
            source: card.alert ? "dialog-warning" : "view-visible"
            Layout.preferredWidth: Kirigami.Units.iconSizes.small
            Layout.preferredHeight: Layout.preferredWidth
            opacity: card.reviewed ? 0.4 : 1
        }
    }
}
