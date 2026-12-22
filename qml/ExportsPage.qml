pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Recordings exported on Frigate: play, save, rename, delete; and, from
// Frigate 0.18, cases that group them: file exports in a case, show one
// case, and save a whole case to a folder.
Kirigami.ScrollablePage {
    id: page
    title: lib.caseName !== "" ? qsTr("Exports: %1").arg(lib.caseName) : qsTr("Exports")

    /// The exports and cases shown (F5 reloads it).
    readonly property ExportLibrary library: lib
    ExportLibrary {
        id: lib
        version: App.client.version
        allText: qsTr("All exports")
        unfiledText: qsTr("Unfiled")
        onCasesAvailableChanged: lib.reload()
        onFailed: App.errorRaised(lib.error)
        onDownloaded: App.noticeRaised(qsTr("Saved the case's exports in %1").arg(lib.folder))
    }
    /// The case to show first (`ExportLibrary.filter`).
    property string initialFilter
    Component.onCompleted: { lib.filter = initialFilter; lib.reload() }
    // Exports in progress finish on their own, and new ones start from
    // other pages: look again now and then.
    Timer {
        interval: lib.anyInProgress ? 4000 : 15000; repeat: true
        running: page.visible
        onTriggered: lib.reload()
    }

    actions: [
        Kirigami.Action { icon.name: "view-refresh"; text: qsTr("Refresh"); onTriggered: lib.reload() },
        Kirigami.Action {
            icon.name: "list-add"; text: qsTr("New Export…")
            onTriggered: App.window.exportRange(App.cameras[0], Date.now() / 1000 - 3600, Date.now() / 1000 - 3000)
        },
        Kirigami.Action {
            icon.name: "folder-new"; text: qsTr("New Case…")
            visible: lib.casesAvailable
            onTriggered: { caseDialog.caseId = ""; caseName.text = ""; caseDialog.open() }
        },
        Kirigami.Action {
            icon.name: "folder-download"; text: qsTr("Save Case…")
            visible: lib.caseName !== ""
            enabled: lib.count > 0 && !lib.downloading
            onTriggered: folderDialog.open()
        },
        Kirigami.Action {
            icon.name: "edit-rename"; text: qsTr("Rename Case…")
            visible: lib.caseName !== ""
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: { caseDialog.caseId = lib.filter; caseName.text = lib.caseName; caseDialog.open() }
        },
        Kirigami.Action {
            icon.name: "edit-delete"; text: qsTr("Delete Case…")
            visible: lib.caseName !== ""
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: { alsoExports.checked = false; deleteCaseDialog.open() }
        }
    ]

    header: Controls.ToolBar {
        visible: lib.casesAvailable
        RowLayout {
            anchors.fill: parent
            Controls.Label { text: qsTr("Case:") }
            Controls.ComboBox {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 14
                model: lib.filters
                textRole: "label"
                valueRole: "key"
                currentIndex: lib.filterIndex
                onActivated: lib.filter = currentValue
            }
            Item { Layout.fillWidth: true }
            Controls.ProgressBar {
                visible: lib.downloading
                from: 0; to: Math.max(1, lib.downloadTotal)
                value: lib.downloadDone
            }
            Controls.Label {
                visible: lib.downloading
                text: qsTr("Saving %1 of %2").arg(lib.downloadDone + 1).arg(lib.downloadTotal)
            }
        }
    }

    // The export a dialog is about.
    property string targetId
    property string targetName

    Kirigami.PromptDialog {
        id: renameDialog
        title: qsTr("Rename Export")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        Controls.TextField { id: renameField }
        onAccepted: lib.renameExport(page.targetId, renameField.text)
    }
    Kirigami.PromptDialog {
        id: deleteDialog
        title: qsTr("Delete this export?")
        subtitle: page.targetName
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: Kirigami.Action {
            text: qsTr("Delete"); icon.name: "edit-delete"
            onTriggered: { deleteDialog.close(); lib.deleteExport(page.targetId) }
        }
    }
    Kirigami.PromptDialog {
        id: fileDialog
        title: qsTr("File in Case")
        subtitle: page.targetName
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        Controls.ComboBox {
            id: fileCase
            model: lib.choices
            textRole: "label"
            valueRole: "key"
        }
        onAccepted: lib.fileExport(page.targetId, fileCase.currentValue)
    }
    Kirigami.PromptDialog {
        id: caseDialog
        property string caseId
        title: caseId === "" ? qsTr("New Case") : qsTr("Rename Case")
        subtitle: caseId === "" ? qsTr("A case groups exports, such as everything about one incident.") : ""
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        Controls.TextField { id: caseName; placeholderText: qsTr("Name"); maximumLength: 100 }
        onAccepted: caseDialog.caseId === "" ? lib.createCase(caseName.text) : lib.renameCase(caseDialog.caseId, caseName.text)
    }
    Kirigami.PromptDialog {
        id: deleteCaseDialog
        title: qsTr("Delete the case “%1”?").arg(lib.caseName)
        subtitle: alsoExports.checked ? qsTr("Its exports are deleted too.") : qsTr("Its exports stay, unfiled.")
        standardButtons: Kirigami.Dialog.Cancel
        Controls.CheckBox { id: alsoExports; text: qsTr("Also delete its exports") }
        customFooterActions: Kirigami.Action {
            text: qsTr("Delete"); icon.name: "edit-delete"
            onTriggered: { deleteCaseDialog.close(); lib.deleteCase(lib.filter, alsoExports.checked) }
        }
    }
    FolderDialog {
        id: folderDialog
        title: qsTr("Save the Case's Exports In")
        onAccepted: lib.downloadCase(lib.filter, selectedFolder.toString())
    }

    GridView {
        id: grid
        readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 16)))
        cellWidth: Math.floor(width / columns)
        cellHeight: Math.floor(cellWidth * 9 / 16) + Kirigami.Units.gridUnit * 3.5
        model: lib.rows

        delegate: Controls.ItemDelegate {
            id: card
            required property string exportId
            required property string name
            required property string camera
            required property real date
            required property bool inProgress
            required property string video
            required property string thumb
            required property string caseId
            required property string caseName
            width: grid.cellWidth
            height: grid.cellHeight
            padding: Kirigami.Units.smallSpacing
            enabled: !inProgress
            onClicked: App.window.fullscreen([App.client.mediaUrl(card.video)], false, 0, 0, card.name, card.camera)
            ClipDrag {
                picture: App.client.image(card.thumb)
                onPulled: App.window.dragOut.source.exported(card.video, card.exportId, card.name)
            }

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
                        source: App.client.image(card.thumb)
                    }
                    Controls.BusyIndicator { anchors.centerIn: parent; running: card.inProgress }
                    Kirigami.Icon {
                        anchors.centerIn: parent
                        visible: !card.inProgress && card.hovered
                        source: "media-playback-start"
                        width: Kirigami.Units.iconSizes.large; height: width
                    }
                    Kirigami.Chip {
                        anchors { left: parent.left; top: parent.top; margins: Kirigami.Units.smallSpacing }
                        visible: card.caseName !== "" && lib.filter === ""
                        text: card.caseName
                        icon.name: "folder"
                        closable: false
                        checkable: false
                        onClicked: lib.filter = card.caseId
                    }
                }
                RowLayout {
                    ColumnLayout {
                        spacing: 0
                        Layout.fillWidth: true
                        Controls.Label { Layout.fillWidth: true; text: card.name; elide: Text.ElideRight; font.bold: true }
                        Controls.Label {
                            Layout.fillWidth: true
                            text: card.inProgress ? qsTr("Exporting…")
                                : App.client.cameraName(card.camera) + " · " + App.dateTime(card.date)
                            elide: Text.ElideRight; opacity: 0.7; font: Kirigami.Theme.smallFont
                        }
                    }
                    Controls.ToolButton {
                        icon.name: "document-save"; display: Controls.AbstractButton.IconOnly; text: qsTr("Save…")
                        onClicked: App.window.saveFile(card.video, card.name + ".mp4")
                        Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        visible: App.shareAvailable
                        icon.name: "emblem-shared-symbolic"; display: Controls.AbstractButton.IconOnly; text: qsTr("Share…")
                        enabled: !card.inProgress
                        onClicked: App.window.share(card.video, card.name + ".mp4", "video/mp4")
                        Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        icon.name: "overflow-menu"; display: Controls.AbstractButton.IconOnly; text: qsTr("More")
                        onClicked: more.popup()
                        Controls.Menu {
                            id: more
                            Controls.MenuItem {
                                icon.name: "edit-rename"; text: qsTr("Rename…")
                                onTriggered: { page.targetId = card.exportId; renameField.text = card.name; renameDialog.open() }
                            }
                            Controls.MenuItem {
                                visible: lib.casesAvailable
                                height: visible ? implicitHeight : 0
                                icon.name: "folder"; text: qsTr("File in Case…")
                                onTriggered: {
                                    page.targetId = card.exportId
                                    page.targetName = card.name
                                    fileCase.currentIndex = Math.max(0, fileCase.indexOfValue(card.caseId))
                                    fileDialog.open()
                                }
                            }
                            Controls.MenuItem {
                                icon.name: "edit-delete"; text: qsTr("Delete…")
                                onTriggered: { page.targetId = card.exportId; page.targetName = card.name; deleteDialog.open() }
                            }
                        }
                    }
                }
            }
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: grid.count === 0 && !lib.loading
            icon.name: "document-export"
            text: lib.filter === "" ? qsTr("No exports") : qsTr("No exports here")
            explanation: lib.filter === "" ? qsTr("Export a stretch of recording from History, from a review item, or with New Export.")
                : qsTr("File exports here from their menu.")
        }
    }
}
