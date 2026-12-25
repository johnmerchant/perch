pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Tracked objects: everything Frigate followed, filterable and searchable.
// With no filter it is an overview, a row for each label. What to ask Frigate
// for is worked out by `query` (ExploreQuery, in Rust).
Kirigami.Page {
    id: page
    title: query.similarTo !== "" ? qsTr("Similar Objects")
        : label !== "" ? qsTr("Explore · %1").arg(App.client.labelName(label)) : qsTr("Explore")
    padding: 0
    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false
    background: Rectangle { color: Kirigami.Theme.backgroundColor }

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
    /// Index into `sorts`.
    property alias sort: query.sort
    /// A tracked object to find others like, by Frigate's semantic search.
    property alias similarTo: query.similarTo
    readonly property list<string> zones: Array.from(App.client.zonesFor(camera))
    readonly property list<string> subLabelNames: subLabels.ok ? Array.from(subLabels.result) : []
    readonly property list<string> plateNames: plates.ok ? Array.from(plates.result) : []
    readonly property bool loading: eventList.loading
    property bool exhausted: false
    /// Showing the overview, not a list.
    property bool overview: true
    readonly property alias filterButton: filterButton

    // In the order ExploreQuery's ranges are.
    readonly property list<string> ranges: [
        qsTr("Last hour"), qsTr("Last 24 hours"), qsTr("Last 7 days"), qsTr("Last 30 days"), qsTr("All time")
    ]

    // In the order ExploreQuery's sorts are. A search has the best first
    // unless asked otherwise.
    readonly property list<string> sorts: [
        search !== "" || similarTo !== "" ? qsTr("Best Match First") : qsTr("Newest First"),
        qsTr("Oldest First"), qsTr("Highest Score First"), qsTr("Lowest Score First")
    ]
    component SortChoice: Kirigami.Action {
        property int choice
        text: page.sorts[choice]
        checkable: true
        checked: page.sort === choice
        onTriggered: page.sort = choice
    }

    ExploreQuery { id: query; range: 4 }
    ListModel { id: events }
    // The overview: {label, name, count, events}, from labelRows.
    ListModel { id: labelRows }

    // Filters given when the page is made change before it is ready.
    property bool ready: false
    function reload(): void {
        if (!ready)
            return
        events.clear()
        labelRows.clear()
        overview = query.isOverview()
        exhausted = false
        eventList.sendTo("GET", query.firstPage(), undefined)
    }
    FrigateRequest {
        id: eventList
        onFinished: {
            if (eventList.ok && page.overview)
                labelRows.append(Array.from(App.client.labelRows(eventList.result)))
            else if (eventList.ok)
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
    onSortChanged: reload()

    actions: [
        Kirigami.Action {
            icon.name: "view-sort"
            text: page.sort > 0 ? page.sorts[page.sort] : qsTr("Sort")
            SortChoice { choice: 0 }
            SortChoice { choice: 1 }
            SortChoice { choice: 2 }
            SortChoice { choice: 3 }
        },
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
                Controls.ComboBox {
                    id: cameraBox
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 10
                    model: [qsTr("All cameras")].concat(App.client.cameraNames(App.cameras))
                    currentIndex: page.camera === "" ? 0 : App.cameras.indexOf(page.camera) + 1
                    onActivated: page.camera = cameraBox.currentIndex === 0 ? "" : App.cameras[cameraBox.currentIndex - 1]
                }
                DayButton {
                    day: page.day
                    onDayChanged: page.day = day
                }
                FilterButton {
                    id: filterButton
                    count: (page.label !== "" ? 1 : 0) + (page.zone !== "" ? 1 : 0) + (page.subLabel !== "" ? 1 : 0)
                        + (page.plate !== "" ? 1 : 0) + (page.day === 0 && page.range !== 4 ? 1 : 0) + (page.favorites ? 1 : 0)
                    onCleared: {
                        page.label = ""; page.zone = ""; page.subLabel = ""; page.plate = ""
                        page.range = 4; page.favorites = false
                    }
                    filters: exploreFilters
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

    Component {
        id: exploreFilters
        ColumnLayout {
            Controls.Label { text: qsTr("Object") }
            Controls.ComboBox {
                id: labelBox
                Layout.fillWidth: true
                model: [qsTr("All objects")].concat(App.client.labelNames(App.labels))
                currentIndex: page.label === "" ? 0 : App.labels.indexOf(page.label) + 1
                onActivated: page.label = labelBox.currentIndex === 0 ? "" : App.labels[labelBox.currentIndex - 1]
            }
            Controls.Label { text: qsTr("Zone"); visible: zoneBox.visible }
            Controls.ComboBox {
                id: zoneBox
                Layout.fillWidth: true
                visible: page.zones.length > 0
                model: [qsTr("All zones")].concat(App.client.labelNames(page.zones))
                currentIndex: page.zone === "" ? 0 : page.zones.indexOf(page.zone) + 1
                onActivated: page.zone = zoneBox.currentIndex === 0 ? "" : page.zones[zoneBox.currentIndex - 1]
            }
            Controls.Label { text: qsTr("Sub-label"); visible: subLabelBox.visible }
            Controls.ComboBox {
                id: subLabelBox
                Layout.fillWidth: true
                visible: page.subLabelNames.length > 0
                model: [qsTr("All names")].concat(page.subLabelNames)
                currentIndex: page.subLabel === "" ? 0 : page.subLabelNames.indexOf(page.subLabel) + 1
                onActivated: page.subLabel = subLabelBox.currentIndex === 0 ? "" : page.subLabelNames[subLabelBox.currentIndex - 1]
                Controls.ToolTip.text: qsTr("Sub-label: a recognised person, or another name Frigate gave")
                Controls.ToolTip.visible: hovered
                Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
            Controls.Label { text: qsTr("License plate"); visible: plateBox.visible }
            Controls.ComboBox {
                id: plateBox
                Layout.fillWidth: true
                visible: App.client.plateRecognition && page.plateNames.length > 0
                model: [qsTr("All plates")].concat(page.plateNames)
                currentIndex: page.plate === "" ? 0 : page.plateNames.indexOf(page.plate) + 1
                onActivated: page.plate = plateBox.currentIndex === 0 ? "" : page.plateNames[plateBox.currentIndex - 1]
            }
            Controls.Label { text: qsTr("Time"); visible: rangeBox.visible }
            Controls.ComboBox {
                id: rangeBox
                Layout.fillWidth: true
                visible: page.day === 0
                model: page.ranges
                currentIndex: page.range
                onActivated: page.range = rangeBox.currentIndex
            }
            Controls.CheckBox {
                id: keptBox
                text: qsTr("Kept forever")
                checked: page.favorites
                onToggled: page.favorites = keptBox.checked
            }
        }
    }

    footer: ThumbnailSizeBar {
        id: sizeBar
        visible: !page.overview
        from: 6; to: 20
        count: events.count
        all: page.exhausted
        value: App.settings.exploreTileSize
        onMoved: App.settings.exploreTileSize = sizeBar.value
    }

    /// Open the menu for a tracked object; `index` is its place in the list.
    function openMenu(id: string, camera: string, time: real, kept: bool, index: int): void {
        menuId = id
        menuCamera = camera
        menuTime = time
        menuKept = kept
        menuIndex = index
        tileMenu.popup()
    }

    // One or the other: the pictures of the one not shown are let go.
    Loader {
        anchors.fill: parent
        focus: true
        sourceComponent: page.overview ? overviewComponent : gridComponent
    }
    Controls.BusyIndicator {
        anchors.centerIn: parent
        visible: page.loading && events.count === 0
        running: visible
    }
    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: events.count === 0 && labelRows.count === 0 && !page.loading
        icon.name: "search"
        text: page.similarTo !== "" ? qsTr("Nothing similar found") : qsTr("No tracked objects")
        explanation: page.overview ? "" : qsTr("Try a wider time range or other filters.")
    }

    Component {
        id: overviewComponent
        Controls.ScrollView {
            ListView {
                id: rows
                model: labelRows
                reuseItems: true
                spacing: Kirigami.Units.largeSpacing
                topMargin: Kirigami.Units.largeSpacing
                bottomMargin: Kirigami.Units.largeSpacing
                delegate: ColumnLayout {
                    id: row
                    required property string label
                    required property string name
                    required property int count
                    required property ListModel events
                    width: ListView.view.width
                    spacing: 0
                    RowLayout {
                        Layout.leftMargin: Kirigami.Units.largeSpacing
                        Layout.rightMargin: Kirigami.Units.largeSpacing
                        Kirigami.Heading { level: 3; text: row.name }
                        Controls.Label {
                            Layout.fillWidth: true
                            text: row.count === 1 ? qsTr("1 tracked object") : qsTr("%1 tracked objects").arg(row.count)
                            opacity: 0.7
                            elide: Text.ElideRight
                        }
                        Controls.ToolButton {
                            icon.name: "go-next"
                            text: qsTr("Show All")
                            display: Controls.AbstractButton.TextBesideIcon
                            LayoutMirroring.enabled: true
                            Accessible.name: qsTr("Show all: %1").arg(row.name)
                            onClicked: page.label = row.label
                        }
                    }
                    // As many as fit; the rest are not made.
                    ListView {
                        id: strip
                        readonly property int cell: Math.floor(width / Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 7))))
                        Layout.fillWidth: true
                        Layout.leftMargin: Kirigami.Units.smallSpacing
                        Layout.rightMargin: Kirigami.Units.smallSpacing
                        Layout.preferredHeight: cell
                        orientation: ListView.Horizontal
                        interactive: false
                        clip: true
                        cacheBuffer: 0
                        model: row.events
                        delegate: PictureTile {
                            id: recent
                            required property int index
                            required property string eventId
                            required property string camera
                            required property real start
                            required property bool hasClip
                            required property bool hasSnapshot
                            required about
                            width: strip.cell
                            height: strip.cell
                            picture: App.client.image("/api/events/" + eventId + "/thumbnail.webp")
                            note: App.ago(start)
                            Controls.ToolTip.text: about + "\n" + App.dateTime(start)
                            Accessible.name: Controls.ToolTip.text
                            onClicked: App.window.openEventId(eventId)
                            onPressAndHold: page.openMenu(eventId, camera, start, false, events.count)
                            TapHandler {
                                acceptedButtons: Qt.RightButton
                                onTapped: page.openMenu(recent.eventId, recent.camera, recent.start, false, events.count)
                            }
                            ClipDrag {
                                enabled: recent.hasClip || recent.hasSnapshot
                                picture: recent.picture
                                onPulled: App.window.dragOut.source.trackedObject({
                                    id: recent.eventId, label: row.label, start_time: recent.start,
                                    has_clip: recent.hasClip, has_snapshot: recent.hasSnapshot
                                }, App.client.cameraName(recent.camera), false)
                            }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: gridComponent
        Controls.ScrollView {
            GridView {
                id: grid
                readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * App.settings.exploreTileSize)))
                cellWidth: Math.floor(width / columns)
                readonly property real captionHeight: App.settings.tileCaptions ? Math.round(Kirigami.Units.gridUnit * 2.25) : 0
                cellHeight: cellWidth + captionHeight
                model: events
                reuseItems: true
                focus: true
                activeFocusOnTab: true
                onAtYEndChanged: if (atYEnd && !page.loading && !page.exhausted)
                    eventList.sendTo("GET", query.nextPage(events.count), undefined)

                delegate: PictureTile {
                    id: tile
                    required property var event
                    required property int index
                    readonly property string plate: App.client.plate(event)
                    readonly property string name: App.client.subLabel(event)
                    readonly property real score: App.client.eventScore(event)
                    readonly property bool starred: !!event.retain_indefinitely
                    width: grid.cellWidth
                    height: grid.cellHeight
                    focus: GridView.isCurrentItem
                    picture: App.client.image("/api/events/" + event.id + "/thumbnail.webp")
                    icons: App.client.labelIcon(event.label)
                    note: App.ago(event.start_time)
                    detail: name || plate
                    captionHeight: grid.captionHeight
                    caption: App.client.labelName(event.label) + (detail ? " · " + detail : "")
                    captionDetail: App.client.cameraName(event.camera) + " · " + App.time(event.start_time)
                        + (score > 0 ? " · " + qsTr("%1%").arg(Math.round(score * 100)) : "")
                        + " · " + App.duration(App.client.eventDuration(event))
                    mark: starred ? "starred-symbolic" : ""
                    markColor: "gold"
                    about: App.client.labelName(event.label) + (name ? " · " + name : "") + (plate ? " · " + plate : "")
                        + " · " + App.client.cameraName(event.camera) + "\n" + App.dateTime(event.start_time)
                        + " · " + App.duration(App.client.eventDuration(event))
                        + (score > 0 ? " · " + qsTr("%1%").arg(Math.round(score * 100)) : "")
                    onClicked: { grid.currentIndex = index; App.window.openEvent(event) }
                    onPressAndHold: page.openMenu(event.id, event.camera, event.start_time, starred, index)
                    TapHandler {
                        acceptedButtons: Qt.RightButton
                        onTapped: page.openMenu(tile.event.id, tile.event.camera, tile.event.start_time, tile.starred, tile.index)
                    }
                    ClipDrag {
                        enabled: tile.event.has_clip || tile.event.has_snapshot
                        picture: tile.picture
                        onPulled: App.window.dragOut.source.trackedObject(tile.event, App.client.cameraName(tile.event.camera), false)
                    }
                }

                footer: Controls.BusyIndicator {
                    width: GridView.view.width
                    running: page.loading && events.count > 0
                    visible: running
                }
            }
        }
    }
}
