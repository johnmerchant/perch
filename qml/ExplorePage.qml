import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Tracked objects: everything Frigate followed, filterable and searchable.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Explore")

    property string camera: ""
    property string label: ""
    property string zone: ""
    /// One day's local midnight (Unix seconds), overriding the range; or 0.
    property real day: 0
    readonly property var zones: App.zonesFor(camera)
    property int range: 1 // index into ranges
    property string search: ""
    property bool loading: false
    property bool exhausted: false

    readonly property var ranges: [
        { text: qsTr("Last hour"), seconds: 3600 },
        { text: qsTr("Last 24 hours"), seconds: 86400 },
        { text: qsTr("Last 7 days"), seconds: 7 * 86400 },
        { text: qsTr("Last 30 days"), seconds: 30 * 86400 },
        { text: qsTr("All time"), seconds: 0 }
    ]

    ListModel { id: events }

    function reload() {
        events.clear()
        exhausted = false
        load()
    }
    function load() {
        if (loading || exhausted)
            return
        loading = true
        const secs = ranges[range].seconds
        const after = day > 0 ? day : secs ? Math.floor(Date.now() / 1000 - secs) : undefined
        const before = day > 0 ? day + 86400 : undefined
        let path
        if (search !== "") {
            // Semantic search ranks by similarity; it does not page.
            path = "/api/events/search" + App.query({
                query: search, search_type: "description,thumbnail", limit: 50,
                cameras: camera || "all", labels: label || "all", zones: zone || "all",
                after: after, before: before
            })
        } else {
            path = "/api/events" + App.query({
                cameras: camera || "all", labels: label || "all", zones: zone || "all", limit: 60,
                offset: events.count, after: after, before: before, include_thumbnails: 0
            })
        }
        App.get(path, (ok, data) => {
            loading = false
            if (!ok || !Array.isArray(data)) {
                exhausted = true
                return
            }
            for (const e of data)
                events.append({ event: e })
            exhausted = search !== "" || data.length < 60
        })
    }
    Component.onCompleted: reload()
    onCameraChanged: { if (zone !== "" && zones.indexOf(zone) < 0) zone = ""; reload() }
    onLabelChanged: reload()
    onZoneChanged: reload()
    onDayChanged: reload()
    onRangeChanged: reload()
    onSearchChanged: reload()

    actions: [
        Kirigami.Action { icon.name: "view-refresh"; text: qsTr("Refresh"); onTriggered: page.reload() }
    ]

    header: Controls.ToolBar {
        RowLayout {
            anchors.fill: parent
            Kirigami.SearchField {
                Layout.fillWidth: true
                visible: App.semanticSearch
                placeholderText: qsTr("Describe what you are looking for…")
                onAccepted: page.search = text
                onTextChanged: if (text === "") page.search = ""
            }
            Item { Layout.fillWidth: true; visible: !App.semanticSearch }
            Controls.ComboBox {
                model: [qsTr("All cameras")].concat(App.cameras.map(App.cameraName))
                onActivated: index => page.camera = index === 0 ? "" : App.cameras[index - 1]
            }
            Controls.ComboBox {
                model: [qsTr("All objects")].concat(App.labels.map(App.labelName))
                onActivated: index => page.label = index === 0 ? "" : App.labels[index - 1]
            }
            Controls.ComboBox {
                visible: page.zones.length > 0
                model: [qsTr("All zones")].concat(page.zones.map(App.labelName))
                currentIndex: page.zone === "" ? 0 : page.zones.indexOf(page.zone) + 1
                onActivated: index => page.zone = index === 0 ? "" : page.zones[index - 1]
            }
            Controls.ComboBox {
                visible: page.day === 0
                model: page.ranges.map(r => r.text)
                currentIndex: page.range
                onActivated: index => page.range = index
            }
            DayButton {
                day: page.day
                onDayChanged: page.day = day
            }
        }
    }

    GridView {
        id: grid
        readonly property int columns: Math.max(2, Math.floor(width / (Kirigami.Units.gridUnit * 11)))
        cellWidth: Math.floor(width / columns)
        cellHeight: cellWidth + Kirigami.Units.gridUnit * 2
        model: events
        onAtYEndChanged: if (atYEnd) page.load()

        delegate: Controls.ItemDelegate {
            id: tile
            required property var model
            readonly property var ev: model.event
            width: grid.cellWidth
            height: grid.cellHeight
            padding: Kirigami.Units.smallSpacing
            onClicked: applicationWindow().openEvent(ev)
            Controls.ToolTip.text: App.labelName(ev.label) + " · " + App.cameraName(ev.camera) + "\n" + App.dateTime(ev.start_time)
            Controls.ToolTip.visible: hovered
            Controls.ToolTip.delay: Kirigami.Units.toolTipDelay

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
                        source: App.image("/api/events/" + tile.ev.id + "/thumbnail.webp")
                    }
                    Kirigami.Icon {
                        visible: !!tile.ev.retain_indefinitely
                        source: "starred-symbolic"
                        anchors { right: parent.right; top: parent.top; margins: Kirigami.Units.smallSpacing }
                        width: Kirigami.Units.iconSizes.small; height: width
                        color: "gold"
                    }
                }
                Controls.Label {
                    Layout.fillWidth: true
                    text: (tile.ev.sub_label ? (Array.isArray(tile.ev.sub_label) ? tile.ev.sub_label[0] : tile.ev.sub_label) : App.labelName(tile.ev.label))
                        + " · " + App.ago(tile.ev.start_time)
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
            text: qsTr("No tracked objects")
            explanation: qsTr("Try a wider time range or other filters.")
        }
    }
}
