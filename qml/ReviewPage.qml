import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.perch

// Alerts and detections to review, newest first, grouped by day.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Review")

    property string severity: "alert"
    property string camera: ""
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
        App.get("/api/review" + App.query({
            severity: severity, cameras: camera || "all", limit: 50,
            reviewed: showReviewed ? undefined : 0, before: last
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
    onCameraChanged: reload()
    onShowReviewedChanged: reload()

    Connections {
        target: App
        function onReviewUpdate(u) {
            if (u.type === "new" && u.after.severity === page.severity
                    && (page.camera === "" || u.after.camera === page.camera))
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
        }
    ]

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
