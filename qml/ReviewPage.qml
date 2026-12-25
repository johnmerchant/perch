pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Alerts and detections to review, newest first.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Review")

    property string severity: "alert"
    property string camera: ""
    property string label: ""
    property string zone: ""
    /// One day's local midnight (Unix seconds), or 0 for any.
    property real day: 0
    readonly property list<string> zones: Array.from(App.client.zonesFor(camera))
    readonly property alias filterButton: filterButton
    property bool showReviewed: false
    readonly property bool loading: reviewList.loading
    property bool exhausted: false
    /// Every review item loaded, for Mark All Reviewed.
    property var loaded: []

    ListModel { id: items }

    function reload(): void {
        items.clear()
        loaded = []
        exhausted = false
        load()
    }
    // Pages back from the oldest item loaded.
    function load(): void {
        if (loading || exhausted)
            return
        const before = items.count ? items.get(items.count - 1).item.start_time : day > 0 ? day + 86400 : undefined
        reviewList.sendTo("GET", "/api/review" + App.client.query({
            severity: severity, cameras: camera, labels: label, zones: zone,
            limit: 50, reviewed: showReviewed ? undefined : 0,
            before: before, after: day > 0 ? day : undefined
        }), undefined)
    }
    FrigateRequest {
        id: reviewList
        onFinished: {
            if (reviewList.ok) {
                items.append(Array.from(App.client.reviewRows(reviewList.result)))
                page.loaded = page.loaded.concat(reviewList.result)
            }
            page.exhausted = !reviewList.ok || reviewList.result.length < 50
        }
    }
    Component.onCompleted: reload()
    onSeverityChanged: reload()
    onCameraChanged: { if (zone !== "" && zones.indexOf(zone) < 0) zone = ""; reload() }
    onLabelChanged: reload()
    onZoneChanged: reload()
    onDayChanged: reload()
    onShowReviewedChanged: reload()

    Connections {
        target: App.client
        function onReviewUpdate(u: var): void {
            if (u.type === "new" && page.day === 0
                    && App.client.reviewMatches(u.after, page.severity, page.camera, page.label, page.zone))
                items.insert(0, App.client.reviewRows([u.after])[0])
        }
    }

    function markAllReviewed(): void {
        marking.sendTo("POST", "/api/reviews/viewed", { ids: App.client.unreviewedIds(loaded), reviewed: true })
    }
    FrigateRequest {
        id: marking
        onFinished: { App.client.refreshSummary(); page.reload() }
    }

    actions: [
        Kirigami.Action {
            icon.name: "dialog-ok-apply"
            text: qsTr("Mark All Reviewed")
            enabled: items.count > 0 && !page.showReviewed
            onTriggered: page.markAllReviewed()
        },
        Kirigami.Action {
            icon.name: "view-refresh"
            text: qsTr("Refresh")
            // New items arrive by themselves.
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: page.reload()
        },
        Kirigami.Action {
            icon.name: "document-preview-archive"
            text: page.day > 0 ? qsTr("Summarize the Day") : qsTr("Summarize the Last Day")
            visible: App.descriptionsAvailable
            enabled: !summaryDialog.loading
            onTriggered: page.summarize()
        }
    ]

    // Frigate's generative AI over every review item in the period: the
    // chosen day, or the last 24 hours.
    function summarize(): void {
        const start = day > 0 ? day : Date.now() / 1000 - 86400
        const end = day > 0 ? day + 86400 : Date.now() / 1000
        summaryDialog.title = day > 0 ? qsTr("Summary of %1").arg(new Date(day * 1000).toLocaleDateString(Qt.locale(), Locale.LongFormat))
                                      : qsTr("The Last 24 Hours")
        summary.path = "/api/review/summarize/start/" + Math.floor(start) + "/end/" + Math.ceil(end)
        summary.start()
        summaryDialog.open()
    }
    // A stream, which waits minutes for the answer to start; the JSON comes
    // back as one line.
    FrigateStream { id: summary; method: "POST" }
    Kirigami.Dialog {
        id: summaryDialog
        readonly property var answer: summary.ok ? summary.last : summary.result
        readonly property string text: summary.running ? ""
            : answer && answer.summary ? answer.summary
            : (answer && answer.message) || summary.error || qsTr("Frigate could not write a summary.")
        readonly property bool loading: summary.running
        preferredWidth: Kirigami.Units.gridUnit * 34
        preferredHeight: Kirigami.Units.gridUnit * 28
        standardButtons: Kirigami.Dialog.Close
        customFooterActions: Kirigami.Action {
            icon.name: "edit-copy"
            text: qsTr("Copy")
            enabled: summaryDialog.text !== "" && !summaryDialog.loading
            onTriggered: { clipboard.text = summaryDialog.text; clipboard.selectAll(); clipboard.copy() }
        }
        Controls.ScrollView {
            Kirigami.SelectableLabel {
                width: summaryDialog.preferredWidth - Kirigami.Units.gridUnit * 2
                padding: Kirigami.Units.largeSpacing
                text: summaryDialog.text
                textFormat: Text.MarkdownText
                wrapMode: Text.Wrap
                // Copies as shown: QML has no clipboard but a text editor's.
                TextEdit { id: clipboard; visible: false; textFormat: TextEdit.MarkdownText }
            }
        }
        Controls.BusyIndicator {
            anchors.centerIn: parent
            running: summaryDialog.loading
            visible: running
        }
    }

    header: Controls.ToolBar {
        // The filters go below the tabs where there isn't room beside them.
        GridLayout {
            anchors.fill: parent
            columns: page.width < Kirigami.Units.gridUnit * 38 ? 1 : 2
            Controls.TabBar {
                Controls.TabButton {
                    text: App.unreviewedAlerts > 0 ? qsTr("Alerts (%1)").arg(App.unreviewedAlerts) : qsTr("Alerts")
                    checked: page.severity === "alert"
                    onClicked: page.severity = "alert"
                    width: implicitWidth
                }
                Controls.TabButton {
                    text: App.unreviewedDetections > 0 ? qsTr("Detections (%1)").arg(App.unreviewedDetections) : qsTr("Detections")
                    checked: page.severity === "detection"
                    onClicked: page.severity = "detection"
                    width: implicitWidth
                }
            }
            RowLayout {
                Item { Layout.fillWidth: true }
                Controls.ComboBox {
                    Layout.fillWidth: true
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 4
                    Layout.maximumWidth: implicitWidth
                    model: [qsTr("All cameras")].concat(App.client.cameraNames(App.cameras))
                    currentIndex: page.camera === "" ? 0 : App.cameras.indexOf(page.camera) + 1
                    onActivated: index => page.camera = index === 0 ? "" : App.cameras[index - 1]
                }
                DayButton {
                    day: page.day
                    onDayChanged: page.day = day
                }
                FilterButton {
                    id: filterButton
                    count: (page.label !== "" ? 1 : 0) + (page.zone !== "" ? 1 : 0)
                    onCleared: { page.label = ""; page.zone = "" }
                    filters: ColumnLayout {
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
                    }
                }
                Controls.Switch {
                    text: qsTr("Show reviewed")
                    checked: page.showReviewed
                    onToggled: page.showReviewed = checked
                }
            }
        }
    }

    footer: ThumbnailSizeBar {
        id: sizeBar
        from: 8; to: 32
        count: items.count
        all: page.exhausted
        value: App.settings.reviewTileSize
        onMoved: App.settings.reviewTileSize = sizeBar.value
    }

    GridView {
        id: grid
        readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * App.settings.reviewTileSize)))
        cellWidth: Math.floor(width / columns)
        readonly property real captionHeight: App.settings.tileCaptions ? Math.round(Kirigami.Units.gridUnit * 2.25) : 0
        cellHeight: Math.round(cellWidth * 9 / 16) + captionHeight
        model: items
        reuseItems: true
        focus: true
        activeFocusOnTab: true
        onAtYEndChanged: if (atYEnd) page.load()

        delegate: PictureTile {
            id: tile
            required property var item
            required property int index
            required property string thumb
            required property real start
            required property real length
            required property real threat
            required reviewed
            required icons
            required about
            width: grid.cellWidth
            height: grid.cellHeight
            focus: GridView.isCurrentItem
            picture: App.client.image(thumb)
            note: App.ago(start)
            detail: App.dateTime(start)
            captionHeight: grid.captionHeight
            caption: about.split("\n")[0] || qsTr("Motion")
            captionDetail: App.client.cameraName(item.camera) + " · " + App.time(start) + " · " + (length < 0 ? qsTr("ongoing") : App.duration(length))
            mark: threat > 1 ? "security-low" : threat > 0 ? "security-medium" : ""
            markColor: threat > 1 ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
            Controls.ToolTip.text: about + " · " + App.duration(length)
                + (threat > 1 ? "\n" + qsTr("Frigate's AI rates this a threat")
                 : threat > 0 ? "\n" + qsTr("Frigate's AI rates this suspicious") : "")
            Accessible.name: Controls.ToolTip.text + "\n" + detail + (reviewed ? "\n" + qsTr("Reviewed") : "")
            onClicked: { grid.currentIndex = index; App.window.openReview(item) }
            ClipDrag {
                picture: tile.picture
                onPulled: App.window.dragOut.source.reviewItem(tile.item, App.client.cameraName(tile.item.camera), App.client.labelsText(tile.item))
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
            icon.name: "checkmark"
            text: page.showReviewed ? qsTr("Nothing here") : qsTr("All caught up")
            explanation: page.showReviewed ? "" : qsTr("There is nothing left to review.")
        }
    }
}
