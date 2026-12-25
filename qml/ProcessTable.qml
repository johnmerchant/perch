pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Frigate's processes, the busiest first.
ColumnLayout {
    id: section
    required property FrigateHealth health
    readonly property int count: health.overview.processes.length

    Layout.fillWidth: true
    spacing: 0

    component Cell: Controls.Label {
        elide: Text.ElideRight
        font.features: { "tnum": 1 }
    }
    component Cells: RowLayout {
        id: cells
        property string name
        property string kind
        property string pid
        property string cpu
        property string mem
        property bool heading: false
        spacing: Kirigami.Units.largeSpacing
        Cell { font.bold: cells.heading; Layout.fillWidth: true; text: cells.name }
        Cell { font.bold: cells.heading; Layout.preferredWidth: Kirigami.Units.gridUnit * 5; text: cells.kind; opacity: 0.7 }
        Cell { font.bold: cells.heading; Layout.preferredWidth: Kirigami.Units.gridUnit * 4; text: cells.pid; opacity: 0.7; horizontalAlignment: Text.AlignRight }
        Cell { font.bold: cells.heading; Layout.preferredWidth: Kirigami.Units.gridUnit * 4; text: cells.cpu; horizontalAlignment: Text.AlignRight }
        Cell { font.bold: cells.heading; Layout.preferredWidth: Kirigami.Units.gridUnit * 4; text: cells.mem; horizontalAlignment: Text.AlignRight }
    }

    FormCard.FormHeader { title: qsTr("Processes") }
    FormCard.FormCard {
        FormCard.AbstractFormDelegate {
            background: null
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing
                Cells {
                    heading: true
                    name: qsTr("Process"); kind: qsTr("Kind"); pid: qsTr("PID"); cpu: qsTr("CPU"); mem: qsTr("Memory")
                }
                Kirigami.Separator { Layout.fillWidth: true }
                Repeater {
                    model: section.count
                    Cells {
                        // By index, so each row updates in place with every reading.
                        required property int index
                        readonly property string is: section.health.overview.processes[index]?.kind ?? ""
                        readonly property real load: section.health.overview.processes[index]?.cpu ?? -1
                        readonly property real share: section.health.overview.processes[index]?.mem ?? -1
                        name: section.health.overview.processes[index]?.name ?? ""
                        kind: is === "camera" ? qsTr("Camera") : is === "detector" ? qsTr("Detector") : qsTr("Service")
                        pid: section.health.overview.processes[index]?.pid ?? ""
                        cpu: load >= 0 ? qsTr("%1%").arg(load.toFixed(1)) : "—"
                        mem: share >= 0 ? qsTr("%1%").arg(share.toFixed(1)) : "—"
                    }
                }
            }
        }
    }
}
