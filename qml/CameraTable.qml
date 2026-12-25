pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Every camera's health in a line each, and Frigate's profile. Without room
// for the columns, only the heading: the cards below say the same.
ColumnLayout {
    id: section
    required property FrigateHealth health
    readonly property int attention: health.overview.camerasOffline + health.overview.camerasUnstable
    readonly property bool roomy: width > Kirigami.Units.gridUnit * 44

    Layout.fillWidth: true
    spacing: 0

    RowLayout {
        Layout.fillWidth: true
        Layout.margins: Kirigami.Units.largeSpacing
        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: section.attention > 0
                ? qsTr("%1 of %2 cameras need attention").arg(section.attention).arg(section.health.overview.camerasTotal - section.health.overview.camerasOff)
                : qsTr("Every camera is well")
        }
        ProfileButton { allowed: section.health.overview.role === "" || section.health.overview.role === "admin" }
    }

    component Cell: Controls.Label {
        Layout.preferredWidth: Kirigami.Units.gridUnit * 4.5
        elide: Text.ElideRight
        horizontalAlignment: Text.AlignRight
        font.features: { "tnum": 1 }
    }
    component Dot: Rectangle {
        implicitWidth: Kirigami.Units.gridUnit * 0.5
        implicitHeight: implicitWidth
        radius: implicitWidth / 2
    }

    FormCard.FormCard {
        visible: section.roomy
        maximumWidth: Kirigami.Units.gridUnit * 60
        FormCard.AbstractFormDelegate {
            background: null
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing
                RowLayout {
                    spacing: Kirigami.Units.largeSpacing
                    Dot { color: "transparent" }
                    Cell { Layout.fillWidth: true; text: qsTr("Camera"); font.bold: true; horizontalAlignment: Text.AlignLeft }
                    Cell { text: qsTr("Status"); font.bold: true; horizontalAlignment: Text.AlignLeft }
                    Cell { text: qsTr("FPS"); font.bold: true }
                    Cell { text: qsTr("Detections"); font.bold: true }
                    Cell { text: qsTr("Skipped"); font.bold: true }
                    Cell { text: qsTr("CPU"); font.bold: true }
                    Cell { text: qsTr("Connection"); font.bold: true }
                    Cell { text: qsTr("Reconnects"); font.bold: true }
                    Cell { text: qsTr("Stalls"); font.bold: true }
                }
                Kirigami.Separator { Layout.fillWidth: true }
                Repeater {
                    model: section.health.cameras.length
                    RowLayout {
                        id: row
                        // By index, so each row updates in place with every reading.
                        required property int index
                        readonly property string is: section.health.cameras[index]?.condition ?? ""
                        readonly property string quality: section.health.cameras[index]?.qualityName ?? ""
                        readonly property real fps: section.health.cameras[index]?.cameraFps ?? -1
                        readonly property real expected: section.health.cameras[index]?.expectedFps ?? -1
                        readonly property real detections: section.health.cameras[index]?.detectionFps ?? -1
                        readonly property real skipped: section.health.cameras[index]?.skippedFps ?? -1
                        readonly property real load: section.health.cameras[index]?.cpu ?? -1
                        readonly property real reconnects: section.health.cameras[index]?.reconnects ?? -1
                        readonly property real stalls: section.health.cameras[index]?.stalls ?? -1
                        spacing: Kirigami.Units.largeSpacing
                        Dot {
                            color: row.is === "online" ? Kirigami.Theme.positiveTextColor : row.is === "unstable" ? Kirigami.Theme.neutralTextColor
                                : row.is === "offline" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.disabledTextColor
                        }
                        Cell { Layout.fillWidth: true; text: section.health.cameras[row.index]?.name ?? ""; horizontalAlignment: Text.AlignLeft }
                        Cell {
                            horizontalAlignment: Text.AlignLeft
                            text: row.is === "online" ? qsTr("Online") : row.is === "unstable" ? qsTr("Unstable")
                                : row.is === "offline" ? qsTr("Offline") : qsTr("Turned off")
                        }
                        Cell { text: row.fps < 0 ? "—" : row.expected > 0 ? qsTr("%1 of %2").arg(row.fps.toFixed(1)).arg(row.expected) : row.fps.toFixed(1) }
                        Cell { text: row.detections < 0 ? "—" : row.detections.toFixed(1) }
                        Cell { text: row.skipped < 0 ? "—" : row.skipped.toFixed(1); color: row.skipped > 0 ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor }
                        Cell { text: row.load < 0 ? "—" : qsTr("%1%").arg(row.load.toFixed(1)) }
                        Cell { text: row.quality || "—" }
                        Cell { text: row.reconnects < 0 ? "—" : row.reconnects; color: row.reconnects > 0 ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor }
                        Cell { text: row.stalls < 0 ? "—" : row.stalls; color: row.stalls > 0 ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor }
                    }
                }
            }
        }
    }
    Controls.Label {
        Layout.fillWidth: true
        Layout.margins: Kirigami.Units.largeSpacing
        visible: section.roomy
        horizontalAlignment: Text.AlignHCenter
        text: qsTr("Frames a second; reconnects and stalls in the last hour.")
        font: Kirigami.Theme.smallFont
        opacity: 0.7
    }
}
