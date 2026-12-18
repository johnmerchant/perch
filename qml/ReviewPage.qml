pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Alerts and detections to review, newest first, grouped by day.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Review")

    property string severity: "alert"
    property string camera: ""
    property string label: ""
    property string zone: ""
    /// One day's local midnight (Unix seconds), or 0 for any.
    property real day: 0
    readonly property var zones: App.client.zonesFor(camera)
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
        RowLayout {
            anchors.fill: parent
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
            Item { Layout.fillWidth: true }
            Controls.ComboBox {
                model: [qsTr("All cameras")].concat(App.client.cameraNames(App.cameras))
                currentIndex: page.camera === "" ? 0 : App.cameras.indexOf(page.camera) + 1
                onActivated: index => page.camera = index === 0 ? "" : App.cameras[index - 1]
            }
            Controls.ComboBox {
                model: [qsTr("All objects")].concat(App.client.labelNames(App.labels))
                currentIndex: page.label === "" ? 0 : App.labels.indexOf(page.label) + 1
                onActivated: index => page.label = index === 0 ? "" : App.labels[index - 1]
            }
            Controls.ComboBox {
                visible: page.zones.length > 0
                model: [qsTr("All zones")].concat(App.client.labelNames(page.zones))
                currentIndex: page.zone === "" ? 0 : page.zones.indexOf(page.zone) + 1
                onActivated: index => page.zone = index === 0 ? "" : page.zones[index - 1]
            }
            DayButton {
                day: page.day
                onDayChanged: page.day = day
            }
            Controls.Switch {
                text: qsTr("Show reviewed")
                checked: page.showReviewed
                onToggled: page.showReviewed = checked
            }
        }
    }

    ListView {
        id: list
        model: items
        section.property: "day"
        section.delegate: Kirigami.ListSectionHeader {
            required property string section
            width: ListView.view.width
            text: App.day(Number(section))
        }
        delegate: ReviewCard {
            required property var model
            width: ListView.view.width
            item: model.item
            onClicked: App.window.openReview(model.item)
        }
        onAtYEndChanged: if (atYEnd) page.load()
        footer: Controls.BusyIndicator {
            width: ListView.view.width
            running: page.loading
            visible: running
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: list.count === 0 && !page.loading
            icon.name: "checkmark"
            text: page.showReviewed ? qsTr("Nothing here") : qsTr("All caught up")
            explanation: page.showReviewed ? "" : qsTr("There is nothing left to review.")
        }
    }
}
