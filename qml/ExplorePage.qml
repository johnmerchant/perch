pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Tracked objects: everything Frigate followed, filterable and searchable.
// What to ask Frigate for is worked out by `query` (ExploreQuery, in Rust).
Kirigami.ScrollablePage {
    id: page
    title: query.similarTo !== "" ? qsTr("Similar Objects") : qsTr("Explore")

    property alias camera: query.camera
    property alias label: query.label
    property alias zone: query.zone
    property alias subLabel: query.subLabel
    property alias plate: query.plate
    /// One day's local midnight (Unix seconds), overriding the range; or 0.
    property alias day: query.day
    property alias range: query.range
    property alias favorites: query.favorites
    property alias search: query.search
    /// A tracked object to find others like, by Frigate's semantic search.
    property alias similarTo: query.similarTo
    readonly property list<string> zones: Array.from(App.client.zonesFor(camera))
    readonly property list<string> subLabelNames: subLabels.ok ? Array.from(subLabels.result) : []
    readonly property list<string> plateNames: plates.ok ? Array.from(plates.result) : []
    readonly property bool loading: eventList.loading
    property bool exhausted: false

    // In the order ExploreQuery's ranges are.
    readonly property list<string> ranges: [
        qsTr("Last hour"), qsTr("Last 24 hours"), qsTr("Last 7 days"), qsTr("Last 30 days"), qsTr("All time")
    ]

    ExploreQuery { id: query; range: 1 }
    ListModel { id: events }

    // Filters given when the page is made change before it is ready.
    property bool ready: false
    function reload(): void {
        if (!ready)
            return
        events.clear()
        exhausted = false
        eventList.sendTo("GET", query.firstPage(), undefined)
    }
    function load(): void {
        if (!loading && !exhausted && query.nextPage(events.count) !== "")
            eventList.sendTo("GET", query.nextPage(events.count), undefined)
    }
    FrigateRequest {
        id: eventList
        onFinished: {
            if (eventList.ok)
                events.append(Array.from(App.client.wrapEach(eventList.result, "event")))
            page.exhausted = query.isLast(eventList.ok, eventList.ok ? eventList.result.length : 0)
        }
    }
    // The names and plates Frigate has seen, for the filters.
    // (Bound, so `auto` is set by the time the path is.)
    FrigateRequest { id: subLabels; auto: true; path: App.connected ? "/api/sub_labels?split_joined=1" : "" }
    FrigateRequest {
        id: plates
        auto: true
        path: App.client.plateRecognition ? "/api/recognized_license_plates?split_joined=1" : ""
    }
    Component.onCompleted: { ready = true; reload() }
    onCameraChanged: { if (zone !== "" && zones.indexOf(zone) < 0) zone = ""; reload() }
    onLabelChanged: reload()
    onZoneChanged: reload()
    onSubLabelChanged: reload()
    onPlateChanged: reload()
    onDayChanged: reload()
    onRangeChanged: reload()
    onFavoritesChanged: reload()
    onSearchChanged: reload()
    onSimilarToChanged: reload()

    actions: [
        Kirigami.Action { icon.name: "view-refresh"; text: qsTr("Refresh"); onTriggered: page.reload() }
    ]

    // The tracked object a tile's menu is for.
    property string menuId
    property string menuCamera
    property real menuTime
    property bool menuKept
    property int menuIndex: -1
    Controls.Menu {
        id: tileMenu
        Controls.MenuItem {
            text: qsTr("Find Similar")
            icon.name: "search"
            visible: App.semanticSearch
            height: visible ? implicitHeight : 0
            onTriggered: { page.search = ""; page.range = 4; page.day = 0; page.similarTo = page.menuId }
        }
        Controls.MenuItem {
            text: qsTr("Show in History")
            icon.name: "view-history"
            onTriggered: App.window.openHistory(page.menuCamera, page.menuTime)
        }
        Controls.MenuItem {
            text: page.menuKept ? qsTr("Stop Keeping Forever") : qsTr("Keep Forever")
            icon.name: page.menuKept ? "non-starred-symbolic" : "starred-symbolic"
            onTriggered: keep.sendTo(page.menuKept ? "DELETE" : "POST", "/api/events/" + page.menuId + "/retain", undefined)
        }
        Controls.MenuItem {
            text: qsTr("Copy ID")
            icon.name: "edit-copy"
            onTriggered: { clipboard.text = page.menuId; clipboard.selectAll(); clipboard.copy() }
        }
    }
    // QML has no clipboard but a text editor's.
    TextEdit { id: clipboard; visible: false }
    // Keep forever (or not), then show the tile's new state.
    FrigateRequest {
        id: keep
        onFinished: keep.ok ? kept.sendTo("GET", "/api/events/" + page.menuId, undefined)
                            : App.errorRaised(qsTr("Could not change the tracked object: %1").arg(keep.error))
    }
    FrigateRequest {
        id: kept
        onFinished: if (kept.ok && kept.result.id === page.menuId && page.menuIndex < events.count)
            events.set(page.menuIndex, { event: kept.result })
    }

    header: Controls.ToolBar {
        ColumnLayout {
            anchors.fill: parent
            spacing: Kirigami.Units.smallSpacing
            RowLayout {
                Layout.fillWidth: true
                Kirigami.SearchField {
                    Layout.fillWidth: true
                    visible: App.semanticSearch
                    placeholderText: qsTr("Describe what you are looking for…")
                    onAccepted: { page.similarTo = ""; page.search = text }
                    onTextChanged: if (text === "") page.search = ""
                }
                Item { Layout.fillWidth: true; visible: !App.semanticSearch }
                Controls.ToolButton {
                    icon.name: page.favorites ? "starred-symbolic" : "non-starred-symbolic"
                    text: qsTr("Kept Forever")
                    checkable: true
                    checked: page.favorites
                    onToggled: page.favorites = checked
                    Controls.ToolTip.text: qsTr("Only tracked objects kept forever")
                    Controls.ToolTip.visible: hovered
                    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
                Kirigami.Icon {
                    source: "zoom-out"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                }
                Controls.Slider {
                    id: sizeSlider
                    from: 6; to: 20; stepSize: 1
                    value: App.settings.exploreTileSize
                    onMoved: App.settings.exploreTileSize = value
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                    Controls.ToolTip.text: qsTr("Thumbnail size")
                    Controls.ToolTip.visible: hovered || pressed
                    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
                Kirigami.Icon {
                    source: "zoom-in"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                }
            }
            Flow {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing
                Controls.ComboBox {
                    id: cameraBox
                    model: [qsTr("All cameras")].concat(App.client.cameraNames(App.cameras))
                    currentIndex: page.camera === "" ? 0 : App.cameras.indexOf(page.camera) + 1
                    onActivated: page.camera = cameraBox.currentIndex === 0 ? "" : App.cameras[cameraBox.currentIndex - 1]
                }
                Controls.ComboBox {
                    id: labelBox
                    model: [qsTr("All objects")].concat(App.client.labelNames(App.labels))
                    currentIndex: page.label === "" ? 0 : App.labels.indexOf(page.label) + 1
                    onActivated: page.label = labelBox.currentIndex === 0 ? "" : App.labels[labelBox.currentIndex - 1]
                }
                Controls.ComboBox {
                    id: zoneBox
                    visible: page.zones.length > 0
                    model: [qsTr("All zones")].concat(App.client.labelNames(page.zones))
                    currentIndex: page.zone === "" ? 0 : page.zones.indexOf(page.zone) + 1
                    onActivated: page.zone = zoneBox.currentIndex === 0 ? "" : page.zones[zoneBox.currentIndex - 1]
                }
                Controls.ComboBox {
                    id: subLabelBox
                    visible: page.subLabelNames.length > 0
                    model: [qsTr("All names")].concat(page.subLabelNames)
                    currentIndex: page.subLabel === "" ? 0 : page.subLabelNames.indexOf(page.subLabel) + 1
                    onActivated: page.subLabel = subLabelBox.currentIndex === 0 ? "" : page.subLabelNames[subLabelBox.currentIndex - 1]
                    Controls.ToolTip.text: qsTr("Sub-label: a recognised person, or another name Frigate gave")
                    Controls.ToolTip.visible: hovered
                    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
                Controls.ComboBox {
                    id: plateBox
                    visible: App.client.plateRecognition && page.plateNames.length > 0
                    model: [qsTr("All plates")].concat(page.plateNames)
                    currentIndex: page.plate === "" ? 0 : page.plateNames.indexOf(page.plate) + 1
                    onActivated: page.plate = plateBox.currentIndex === 0 ? "" : page.plateNames[plateBox.currentIndex - 1]
                }
                Controls.ComboBox {
                    id: rangeBox
                    visible: page.day === 0
                    model: page.ranges
                    currentIndex: page.range
                    onActivated: page.range = rangeBox.currentIndex
                }
                DayButton {
                    day: page.day
                    onDayChanged: page.day = day
                }
            }
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                visible: page.similarTo !== ""
                type: Kirigami.MessageType.Information
                text: qsTr("Tracked objects that look like the one you chose, most alike first.")
                actions: Kirigami.Action {
                    text: qsTr("Show All")
                    icon.name: "edit-clear"
                    onTriggered: page.similarTo = ""
                }
            }
        }
    }

    GridView {
        id: grid
        readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * sizeSlider.value)))
        cellWidth: Math.floor(width / columns)
        cellHeight: cellWidth + Kirigami.Units.gridUnit * 2
        model: events
        onAtYEndChanged: if (atYEnd) page.load()

        delegate: Controls.ItemDelegate {
            id: tile
            required property var model
            required property int index
            readonly property var ev: model.event
            readonly property string plate: App.client.plate(ev)
            readonly property string name: App.client.subLabel(ev)
            readonly property real score: App.client.eventScore(ev)
            readonly property real length: App.client.eventDuration(ev)
            width: grid.cellWidth
            height: grid.cellHeight
            padding: Kirigami.Units.smallSpacing
            onClicked: App.window.openEvent(ev)
            onPressAndHold: {
                page.menuId = tile.ev.id
                page.menuCamera = tile.ev.camera
                page.menuTime = tile.ev.start_time
                page.menuKept = !!tile.ev.retain_indefinitely
                page.menuIndex = tile.index
                tileMenu.popup()
            }
            Controls.ToolTip.text: App.client.labelName(ev.label) + (name ? " · " + name : "") + (plate ? " · " + plate : "")
                + " · " + App.client.cameraName(ev.camera) + "\n" + App.dateTime(ev.start_time)
            Controls.ToolTip.visible: hovered
            Controls.ToolTip.delay: Kirigami.Units.toolTipDelay

            TapHandler {
                id: menuArea
                acceptedButtons: Qt.RightButton
                onTapped: {
                    page.menuId = tile.ev.id
                    page.menuCamera = tile.ev.camera
                    page.menuTime = tile.ev.start_time
                    page.menuKept = !!tile.ev.retain_indefinitely
                    page.menuIndex = tile.index
                    tileMenu.popup()
                }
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
                        source: App.client.image("/api/events/" + tile.ev.id + "/thumbnail.webp")
                    }
                    Kirigami.Icon {
                        visible: !!tile.ev.retain_indefinitely
                        source: "starred-symbolic"
                        anchors { right: parent.right; top: parent.top; margins: Kirigami.Units.smallSpacing }
                        width: Kirigami.Units.iconSizes.small; height: width
                        color: "gold"
                    }
                    // The plate, as on a plate.
                    Rectangle {
                        visible: tile.plate !== ""
                        anchors { left: parent.left; top: parent.top; margins: Kirigami.Units.smallSpacing }
                        width: plateText.implicitWidth + Kirigami.Units.smallSpacing * 2
                        height: plateText.implicitHeight + 2
                        radius: 2
                        color: "white"
                        border.color: "black"
                        Controls.Label {
                            id: plateText
                            anchors.centerIn: parent
                            text: tile.plate
                            color: "black"
                            font.family: "monospace"
                            font.pointSize: Kirigami.Theme.smallFont.pointSize
                            font.bold: true
                        }
                    }
                    // Score and how long it was followed.
                    Rectangle {
                        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                        height: badges.implicitHeight + Kirigami.Units.smallSpacing
                        color: Qt.rgba(0, 0, 0, 0.55)
                        visible: tile.width > Kirigami.Units.gridUnit * 6
                        RowLayout {
                            id: badges
                            anchors { fill: parent; leftMargin: Kirigami.Units.smallSpacing; rightMargin: Kirigami.Units.smallSpacing }
                            Controls.Label {
                                text: tile.score > 0 ? qsTr("%1%").arg(Math.round(tile.score * 100)) : ""
                                color: "white"
                                font: Kirigami.Theme.smallFont
                            }
                            Item { Layout.fillWidth: true }
                            Controls.Label {
                                text: App.duration(tile.length)
                                color: "white"
                                font: Kirigami.Theme.smallFont
                            }
                        }
                    }
                }
                Controls.Label {
                    Layout.fillWidth: true
                    text: (tile.name || App.client.labelName(tile.ev.label)) + " · " + App.ago(tile.ev.start_time)
                    elide: Text.ElideRight
                    font: Kirigami.Theme.smallFont
                }
            }
        }

        footer: Controls.BusyIndicator {
            width: GridView.view.width
            running: page.loading
            visible: running
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: grid.count === 0 && !page.loading
            icon.name: "search"
            text: page.similarTo !== "" ? qsTr("Nothing similar found") : qsTr("No tracked objects")
            explanation: qsTr("Try a wider time range or other filters.")
        }
    }
}
