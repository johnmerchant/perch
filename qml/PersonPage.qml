pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// One person in Frigate's face library: their face images, and what an
// administrator can do with them (add, move, delete, rename).
Kirigami.ScrollablePage {
    id: page
    required property string name
    title: name

    FaceLibrary {
        id: library
        version: App.client.version
        person: page.name
        Component.onCompleted: refresh()
        onPersonImagesChanged: {
            images.clear()
            images.append(Array.from(library.personImages))
        }
        onDone: {
            if (library.succeeded && page.leaveAfter) App.window.pageStack.pop()
            page.leaveAfter = false
            library.succeeded ? App.noticeRaised(library.message) : App.errorRaised(library.message)
        }
    }
    ListModel { id: images }
    /// Go back to People once the change is made (renamed, or deleted).
    property bool leaveAfter: false

    actions: [
        Kirigami.Action {
            icon.name: "list-add"
            text: qsTr("Add Image…")
            enabled: library.admin && !library.busy
            onTriggered: uploadDialog.open()
        },
        Kirigami.Action {
            icon.name: "search"
            text: qsTr("Show in Explore")
            onTriggered: App.window.go("explore", { subLabel: page.name, range: 4 })
        },
        Kirigami.Action {
            icon.name: "edit-rename"
            text: qsTr("Rename…")
            enabled: library.admin && !library.busy
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: renameDialog.open()
        },
        Kirigami.Action {
            icon.name: "edit-delete"
            text: qsTr("Delete Person…")
            enabled: library.admin && !library.busy
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: deleteDialog.open()
        }
    ]

    FileDialog {
        id: uploadDialog
        title: qsTr("Add a Picture of %1").arg(page.name)
        nameFilters: [qsTr("Images (*.jpg *.jpeg *.png *.webp)")]
        onAccepted: library.upload(page.name, selectedFile.toString())
    }

    Kirigami.PromptDialog {
        id: renameDialog
        title: qsTr("Rename %1").arg(page.name)
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        onOpened: { renameField.text = page.name; renameField.selectAll(); renameField.forceActiveFocus() }
        Controls.TextField { id: renameField }
        onAccepted: { page.leaveAfter = true; library.rename(page.name, renameField.text) }
    }

    Kirigami.PromptDialog {
        id: deleteDialog
        title: qsTr("Delete %1?").arg(page.name)
        subtitle: qsTr("Their face images are deleted from Frigate, and it stops recognising them.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: Kirigami.Action {
            text: qsTr("Delete"); icon.name: "edit-delete"
            onTriggered: { deleteDialog.close(); page.leaveAfter = true; library.removePerson(page.name) }
        }
    }

    // Move one image to someone else.
    property string menuFile
    Kirigami.PromptDialog {
        id: moveDialog
        title: qsTr("Move to Another Person")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        onOpened: { moveField.editText = ""; moveField.forceActiveFocus() }
        Controls.ComboBox { id: moveField; editable: true; model: library.names }
        onAccepted: library.moveImage(page.name, page.menuFile, moveField.editText)
    }
    Controls.Menu {
        id: imageMenu
        Controls.MenuItem {
            text: qsTr("Move to Another Person…")
            icon.name: "go-next"
            visible: library.canMove
            height: visible ? implicitHeight : 0
            enabled: library.admin
            onTriggered: moveDialog.open()
        }
        Controls.MenuItem {
            text: qsTr("Delete Image")
            icon.name: "edit-delete"
            enabled: library.admin
            onTriggered: library.remove(page.name, [page.menuFile])
        }
    }

    header: Controls.ToolBar {
        RowLayout {
            anchors.fill: parent
            Kirigami.Icon {
                source: "user-identity"
                implicitWidth: Kirigami.Units.iconSizes.smallMedium
                implicitHeight: implicitWidth
            }
            Controls.Label {
                Layout.fillWidth: true
                text: library.personSeen > 0
                    ? qsTr("Last seen %1 on %2").arg(App.dateTime(library.personSeen)).arg(App.client.cameraName(library.personCamera))
                    : qsTr("Not seen yet")
                elide: Text.ElideRight
            }
            Controls.Label {
                text: images.count === 1 ? qsTr("1 face image") : qsTr("%1 face images").arg(images.count)
                opacity: 0.7
            }
        }
    }

    GridView {
        id: grid
        readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 9)))
        cellWidth: Math.floor(width / columns)
        cellHeight: cellWidth
        model: images
        delegate: Controls.ItemDelegate {
            id: tile
            required property string file
            required property string image
            width: grid.cellWidth
            height: grid.cellHeight
            padding: Kirigami.Units.smallSpacing
            onClicked: { page.menuFile = tile.file; imageMenu.popup() }
            contentItem: Rectangle {
                radius: Kirigami.Units.cornerRadius
                color: "black"
                clip: true
                Image {
                    anchors.fill: parent
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    source: App.client.image(tile.image)
                }
            }
        }
        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: library.loaded && images.count === 0
            icon.name: "user-identity"
            text: qsTr("No face images yet")
            explanation: qsTr("Add a clear picture of their face, or name their faces among the unrecognised ones.")
            helpfulAction: Kirigami.Action {
                icon.name: "list-add"
                text: qsTr("Add Image…")
                enabled: library.admin
                onTriggered: uploadDialog.open()
            }
        }
    }
}
