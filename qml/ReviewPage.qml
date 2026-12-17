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
    readonly property var zones: App.zonesFor(camera)
    property bool showReviewed: false
    property bool loading: false
    property bool exhausted: false

    ListModel { id: items }

    function reload() {
        items.clear()
        exhausted = false
        load()
    }
    function load() {
        if (loading || exhausted)
            return
        loading = true
        const last = items.count ? items.get(items.count - 1).item.start_time : undefined
        const dayEnd = day > 0 ? day + 86400 : undefined
        App.get("/api/review" + App.query({
            severity: severity, cameras: camera || "all", labels: label || "all", zones: zone || "all",
            limit: 50, reviewed: showReviewed ? undefined : 0,
            before: last !== undefined ? last : dayEnd, after: day > 0 ? day : undefined
        }), (ok, data) => {
            loading = false
            if (!ok || !Array.isArray(data)) {
                exhausted = true
                return
            }
            for (const r of data)
                items.append({ item: r, day: App.day(r.start_time) })
            exhausted = data.length < 50
        })
    }
    Component.onCompleted: reload()
    onSeverityChanged: reload()
    onCameraChanged: { if (zone !== "" && zones.indexOf(zone) < 0) zone = ""; reload() }
    onLabelChanged: reload()
    onZoneChanged: reload()
    onDayChanged: reload()
    onShowReviewedChanged: reload()

    Connections {
        target: App
        function onReviewUpdate(u) {
            const d = u.after.data || {}
            if (u.type === "new" && u.after.severity === page.severity && page.day === 0
                    && (page.camera === "" || u.after.camera === page.camera)
                    && (page.label === "" || (d.objects || []).indexOf(page.label) >= 0)
                    && (page.zone === "" || (d.zones || []).indexOf(page.zone) >= 0))
                items.insert(0, { item: u.after, day: App.day(u.after.start_time) })
        }
    }

    function markAllReviewed() {
        const ids = []
        for (let i = 0; i < items.count; i++)
            if (!items.get(i).item.has_been_reviewed)
                ids.push(items.get(i).item.id)
        App.markReviewed(ids, () => page.reload())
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
    function summarize() {
        const start = day > 0 ? day : Date.now() / 1000 - 86400
        const end = day > 0 ? day + 86400 : Date.now() / 1000
        summaryDialog.title = day > 0 ? qsTr("Summary of %1").arg(new Date(day * 1000).toLocaleDateString(Qt.locale(), Locale.LongFormat))
                                      : qsTr("The Last 24 Hours")
        summaryDialog.text = ""
        summaryDialog.loading = true
        summaryDialog.open()
        // Through stream(), which waits minutes for the answer to start;
        // the JSON comes back as one line.
        let summary = null
        App.stream("POST", "/api/review/summarize/start/" + Math.floor(start) + "/end/" + Math.ceil(end), null,
                   line => { summary = line }, (ok, data) => {
            summaryDialog.loading = false
            const answer = ok ? summary : data
            summaryDialog.text = answer && answer.summary ? answer.summary
                : (answer && answer.message) || qsTr("Frigate could not write a summary.")
        })
    }
    Kirigami.Dialog {
        id: summaryDialog
        property string text
        property bool loading: false
        preferredWidth: Kirigami.Units.gridUnit * 34
        preferredHeight: Kirigami.Units.gridUnit * 28
        standardButtons: Kirigami.Dialog.Close
        customFooterActions: Kirigami.Action {
            icon.name: "edit-copy"
            text: qsTr("Copy")
            enabled: summaryDialog.text !== "" && !summaryDialog.loading
            onTriggered: { summaryText.selectAll(); summaryText.copy(); summaryText.deselect() }
        }
        Controls.ScrollView {
            Kirigami.SelectableLabel {
                id: summaryText
                width: summaryDialog.preferredWidth - Kirigami.Units.gridUnit * 2
                padding: Kirigami.Units.largeSpacing
                text: summaryDialog.text
                textFormat: Text.MarkdownText
                wrapMode: Text.Wrap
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
                model: [qsTr("All cameras")].concat(App.cameras.map(App.cameraName))
                currentIndex: page.camera === "" ? 0 : App.cameras.indexOf(page.camera) + 1
                onActivated: index => page.camera = index === 0 ? "" : App.cameras[index - 1]
            }
            Controls.ComboBox {
                model: [qsTr("All objects")].concat(App.labels.map(App.labelName))
                currentIndex: page.label === "" ? 0 : App.labels.indexOf(page.label) + 1
                onActivated: index => page.label = index === 0 ? "" : App.labels[index - 1]
            }
            Controls.ComboBox {
                visible: page.zones.length > 0
                model: [qsTr("All zones")].concat(page.zones.map(App.labelName))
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
            text: section
        }
        delegate: ReviewCard {
            required property var model
            width: ListView.view.width
            item: model.item
            onClicked: applicationWindow().openReview(model.item)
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
