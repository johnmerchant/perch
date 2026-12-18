import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Recordings exported on Frigate: play, save, rename, delete.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Exports")

    readonly property var exports: exportList.ok ? App.client.sortBy(exportList.result, "date", true) : []
    readonly property bool loading: exportList.loading

    function reload(): void { exportList.send() }
    FrigateRequest { id: exportList; auto: true; path: "/api/exports" }
    // Exports in progress finish on their own; look again now and then.
    Timer {
        interval: 5000; repeat: true
        running: page.visible && App.client.anyOf(page.exports, "in_progress")
        onTriggered: page.reload()
    }
    // Renames and deletes.
    FrigateRequest {
        id: change
        property string failure
        onFinished: change.ok ? page.reload() : App.errorRaised(change.failure)
    }

    actions: [
        Kirigami.Action { icon.name: "view-refresh"; text: qsTr("Refresh"); onTriggered: page.reload() },
        Kirigami.Action {
            icon.name: "list-add"; text: qsTr("New Export…")
            onTriggered: applicationWindow().exportRange(App.cameras[0], Date.now() / 1000 - 3600, Date.now() / 1000 - 3000)
        }
    ]

    property var renaming: null
    Kirigami.PromptDialog {
        id: renameDialog
        title: qsTr("Rename Export")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        Controls.TextField { id: renameField }
        onAccepted: {
            change.failure = qsTr("Could not rename the export.")
            change.sendTo("PATCH", "/api/export/" + page.renaming.id + "/rename", { name: renameField.text })
        }
    }
    property var deleting: null
    Kirigami.PromptDialog {
        id: deleteDialog
        title: qsTr("Delete this export?")
        subtitle: page.deleting ? page.deleting.name : ""
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: Kirigami.Action {
            text: qsTr("Delete"); icon.name: "edit-delete"
            onTriggered: {
                deleteDialog.close()
                change.failure = qsTr("Could not delete the export.")
                change.sendTo("POST", "/api/exports/delete", { ids: [page.deleting.id] })
            }
        }
    }

    GridView {
        id: grid
        readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 16)))
        cellWidth: Math.floor(width / columns)
        cellHeight: Math.floor(cellWidth * 9 / 16) + Kirigami.Units.gridUnit * 3.5
        model: page.exports

        delegate: Controls.ItemDelegate {
            id: card
            required property var modelData
            width: grid.cellWidth
            height: grid.cellHeight
            padding: Kirigami.Units.smallSpacing
            enabled: !modelData.in_progress
            onClicked: applicationWindow().fullscreen([App.client.mediaUrl(App.client.filePath(modelData.video_path))], false, 0, 0)

            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: Kirigami.Units.cornerRadius
                    color: "black"
                    clip: true
                    Image {
                        anchors.fill: parent
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        source: card.modelData.thumb_path ? App.client.image(App.client.filePath(card.modelData.thumb_path)) : ""
                    }
                    Controls.BusyIndicator { anchors.centerIn: parent; running: !!card.modelData.in_progress }
                    Kirigami.Icon {
                        anchors.centerIn: parent
                        visible: !card.modelData.in_progress && card.hovered
                        source: "media-playback-start"
                        width: Kirigami.Units.iconSizes.large; height: width
                    }
                }
                RowLayout {
                    ColumnLayout {
                        spacing: 0
                        Layout.fillWidth: true
                        Controls.Label { Layout.fillWidth: true; text: card.modelData.name; elide: Text.ElideRight; font.bold: true }
                        Controls.Label {
                            Layout.fillWidth: true
                            text: card.modelData.in_progress ? qsTr("Exporting…")
                                : App.client.cameraName(card.modelData.camera) + " · " + App.dateTime(card.modelData.date)
                            elide: Text.ElideRight; opacity: 0.7; font: Kirigami.Theme.smallFont
                        }
                    }
                    Controls.ToolButton {
                        icon.name: "document-save"; display: Controls.AbstractButton.IconOnly; text: qsTr("Save…")
                        onClicked: applicationWindow().saveFile(App.client.filePath(card.modelData.video_path), card.modelData.name + ".mp4")
                        Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        visible: App.shareAvailable
                        icon.name: "emblem-shared-symbolic"; display: Controls.AbstractButton.IconOnly; text: qsTr("Share…")
                        enabled: !card.modelData.in_progress
                        onClicked: applicationWindow().share(App.client.filePath(card.modelData.video_path), card.modelData.name + ".mp4", "video/mp4")
                        Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        icon.name: "overflow-menu"; display: Controls.AbstractButton.IconOnly; text: qsTr("More")
                        onClicked: more.popup()
                        Controls.Menu {
                            id: more
                            Controls.MenuItem {
                                icon.name: "edit-rename"; text: qsTr("Rename…")
                                onTriggered: { page.renaming = card.modelData; renameField.text = card.modelData.name; renameDialog.open() }
                            }
                            Controls.MenuItem {
                                icon.name: "edit-delete"; text: qsTr("Delete…")
                                onTriggered: { page.deleting = card.modelData; deleteDialog.open() }
                            }
                        }
                    }
                }
            }
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: grid.count === 0 && !page.loading
            icon.name: "document-export"
            text: qsTr("No exports")
            explanation: qsTr("Export a stretch of recording from History or from a review item.")
        }
    }
}
