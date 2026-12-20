pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Frigate's face library: the people it knows, when and where each was last
// seen, and the faces it saw but could not name. The library and every
// change to it are in Rust (FaceLibrary); changes need an admin account.
Kirigami.Page {
    id: page
    title: qsTr("People")
    padding: 0

    /// "unknown" to open on the unrecognised faces; "first" to open the
    /// first person (for the test hook).
    property string show: ""

    FaceLibrary {
        id: library
        version: App.client.version
        Component.onCompleted: refresh()
        onPeopleChanged: {
            peopleModel.clear()
            peopleModel.append(Array.from(library.people))
            if (page.show === "first" && peopleModel.count > 0) {
                page.show = ""
                App.window.pageStack.push(Qt.resolvedUrl("PersonPage.qml"), { name: peopleModel.get(0).name })
            }
        }
        onUnknownChanged: {
            unknownModel.clear()
            unknownModel.append(Array.from(library.unknown))
        }
        onDone: library.succeeded ? App.noticeRaised(library.message) : App.errorRaised(library.message)
    }
    ListModel { id: peopleModel }
    ListModel { id: unknownModel }
    // Back from a person: what changed there shows here.
    onIsCurrentPageChanged: if (isCurrentPage && library.loaded) library.refresh()

    actions: [
        Kirigami.Action {
            icon.name: "list-add-user"
            text: qsTr("Add Person…")
            enabled: library.admin
            onTriggered: { nameDialog.file = ""; nameDialog.image = ""; nameDialog.open() }
        },
        Kirigami.Action {
            icon.name: "view-refresh"
            text: qsTr("Refresh")
            onTriggered: library.refresh()
        }
    ]

    // A name: for a new person, or for an unknown face (one already known,
    // or a new one).
    Kirigami.PromptDialog {
        id: nameDialog
        property string file
        property string image
        title: file === "" ? qsTr("Add Person") : qsTr("Who Is This?")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        preferredWidth: Kirigami.Units.gridUnit * 20
        onOpened: { nameField.editText = ""; nameField.forceActiveFocus() }
        ColumnLayout {
            Image {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                Layout.preferredHeight: Kirigami.Units.gridUnit * 6
                visible: nameDialog.file !== ""
                fillMode: Image.PreserveAspectFit
                source: nameDialog.image !== "" ? App.client.image(nameDialog.image) : ""
            }
            Controls.ComboBox {
                id: nameField
                Layout.fillWidth: true
                editable: true
                model: nameDialog.file !== "" ? library.names : []
                Controls.ToolTip.text: qsTr("Pick someone Frigate knows, or type a new name")
                Controls.ToolTip.visible: hovered && nameDialog.file !== ""
            }
        }
        onAccepted: nameDialog.file === "" ? library.create(nameField.editText) : library.assign(nameDialog.file, nameField.editText)
    }

    // The unknown face a menu is for.
    property string menuFile
    property string menuEvent
    property string menuImage
    Controls.Menu {
        id: faceMenu
        Controls.MenuItem {
            text: qsTr("Who Is This?…")
            icon.name: "tag"
            enabled: library.admin
            onTriggered: { nameDialog.file = page.menuFile; nameDialog.image = page.menuImage; nameDialog.open() }
        }
        Controls.MenuItem {
            text: qsTr("Show Tracked Object")
            icon.name: "search"
            enabled: page.menuEvent !== ""
            onTriggered: App.window.openEventId(page.menuEvent)
        }
        Controls.MenuSeparator {}
        Controls.MenuItem {
            text: qsTr("Delete")
            icon.name: "edit-delete"
            enabled: library.admin
            onTriggered: library.remove("train", [page.menuFile])
        }
    }

    header: Controls.ToolBar {
        visible: !library.forbidden
        Controls.TabBar {
            id: tabs
            currentIndex: page.show === "unknown" ? 1 : 0
            Controls.TabButton {
                text: peopleModel.count > 0 ? qsTr("People (%1)").arg(peopleModel.count) : qsTr("People")
                width: implicitWidth
            }
            Controls.TabButton {
                text: unknownModel.count > 0 ? qsTr("Unrecognised Faces (%1)").arg(unknownModel.count) : qsTr("Unrecognised Faces")
                width: implicitWidth
            }
        }
    }

    Kirigami.InlineMessage {
        id: readOnly
        anchors { left: parent.left; right: parent.right; top: parent.top }
        visible: library.loaded && !library.admin && !library.forbidden
        type: Kirigami.MessageType.Information
        text: qsTr("Only a Frigate administrator can change the face library.")
    }

    StackLayout {
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; top: readOnly.visible ? readOnly.bottom : parent.top }
        currentIndex: tabs.currentIndex
        visible: !library.forbidden

        // ---- People ----
        Controls.ScrollView {
            GridView {
                id: peopleGrid
                readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 10)))
                cellWidth: Math.floor(width / columns)
                cellHeight: cellWidth + Kirigami.Units.gridUnit * 3
                model: peopleModel
                delegate: Controls.ItemDelegate {
                    id: person
                    required property string name
                    required property string image
                    required property int count
                    required property real lastSeen
                    required property string camera
                    width: peopleGrid.cellWidth
                    height: peopleGrid.cellHeight
                    padding: Kirigami.Units.smallSpacing
                    onClicked: App.window.pageStack.push(Qt.resolvedUrl("PersonPage.qml"), { name: person.name })
                    contentItem: ColumnLayout {
                        spacing: 0
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            radius: Kirigami.Units.cornerRadius
                            color: Kirigami.Theme.alternateBackgroundColor
                            clip: true
                            Image {
                                anchors.fill: parent
                                visible: person.image !== ""
                                fillMode: Image.PreserveAspectCrop
                                asynchronous: true
                                source: person.image !== "" ? App.client.image(person.image) : ""
                            }
                            Kirigami.Icon {
                                anchors.centerIn: parent
                                visible: person.image === ""
                                source: "user-identity"
                                width: Kirigami.Units.iconSizes.huge; height: width
                            }
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            Layout.topMargin: Kirigami.Units.smallSpacing
                            text: person.name
                            font.bold: true
                            elide: Text.ElideRight
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            text: person.lastSeen > 0
                                ? qsTr("Seen %1 · %2").arg(App.ago(person.lastSeen)).arg(App.client.cameraName(person.camera))
                                : qsTr("Not seen yet")
                            elide: Text.ElideRight
                            font: Kirigami.Theme.smallFont
                            opacity: 0.8
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            text: person.count === 1 ? qsTr("1 face image") : qsTr("%1 face images").arg(person.count)
                            elide: Text.ElideRight
                            font: Kirigami.Theme.smallFont
                            opacity: 0.6
                        }
                    }
                }
                Kirigami.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width - Kirigami.Units.gridUnit * 4
                    visible: library.loaded && peopleModel.count === 0
                    icon.name: "user-identity"
                    text: qsTr("No one in the face library yet")
                    explanation: qsTr("Add a person, then name the faces Frigate saw, or add pictures of them.")
                }
            }
        }

        // ---- Unrecognised faces ----
        Controls.ScrollView {
            GridView {
                id: unknownGrid
                readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 8)))
                cellWidth: Math.floor(width / columns)
                cellHeight: cellWidth + Kirigami.Units.gridUnit * 2.5
                model: unknownModel
                delegate: Controls.ItemDelegate {
                    id: face
                    required property string file
                    required property string image
                    required property string guess
                    required property real score
                    required property real time
                    required property string event
                    width: unknownGrid.cellWidth
                    height: unknownGrid.cellHeight
                    padding: Kirigami.Units.smallSpacing
                    onClicked: { page.menuFile = face.file; page.menuEvent = face.event; page.menuImage = face.image; faceMenu.popup() }
                    Controls.ToolTip.text: face.guess !== ""
                        ? qsTr("Closest match: %1 (%2%)").arg(face.guess).arg(Math.round(face.score * 100))
                        : qsTr("No close match")
                    Controls.ToolTip.visible: hovered
                    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                    contentItem: ColumnLayout {
                        spacing: 0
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
                                source: App.client.image(face.image)
                            }
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            Layout.topMargin: Kirigami.Units.smallSpacing
                            text: face.guess !== "" ? qsTr("%1? %2%").arg(face.guess).arg(Math.round(face.score * 100)) : qsTr("Unknown")
                            elide: Text.ElideRight
                            font: Kirigami.Theme.smallFont
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            visible: face.time > 0
                            text: App.ago(face.time)
                            elide: Text.ElideRight
                            font: Kirigami.Theme.smallFont
                            opacity: 0.7
                        }
                    }
                }
                Kirigami.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width - Kirigami.Units.gridUnit * 4
                    visible: library.loaded && unknownModel.count === 0
                    icon.name: "checkmark"
                    text: qsTr("No unrecognised faces")
                    explanation: qsTr("Faces Frigate sees but cannot name show up here, to name or delete.")
                }
            }
        }
    }

    Controls.BusyIndicator {
        anchors.centerIn: parent
        running: library.loading && !library.loaded
        visible: running
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: library.forbidden || library.error !== ""
        icon.name: library.forbidden ? "object-locked" : "dialog-error"
        text: library.forbidden ? qsTr("The face library needs an administrator") : qsTr("Could not load the face library")
        explanation: library.forbidden
            ? qsTr("Frigate shows its face library only to administrators. Recognised people still appear as sub-labels in Explore.")
            : library.error
    }
}
