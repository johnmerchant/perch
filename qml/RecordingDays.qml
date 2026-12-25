pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Which days Frigate has recordings of, and a camera's day by the hour:
// choose a day to see it, and an hour for its figures.
ColumnLayout {
    id: section
    property string camera: App.cameras.length > 0 ? App.cameras[0] : ""
    /// The hour chosen, or -1.
    property int hour: -1
    readonly property bool chosen: hour >= 0

    Layout.fillWidth: true
    spacing: 0

    readonly property alias times: time

    RecordedTime {
        id: time
        camera: section.camera
        onDayChanged: section.hour = -1
        onCameraChanged: section.hour = -1
    }

    FormCard.FormHeader { title: qsTr("Days Recorded") }
    FormCard.FormCard {
        FormCard.AbstractFormDelegate {
            background: null
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.largeSpacing
                Controls.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: time.error !== "" ? qsTr("Frigate did not say: %1").arg(time.error)
                        : time.all > 0 ? qsTr("%1 of the last %2 days have recordings, from all cameras together.").arg(time.recorded).arg(time.all)
                        : time.loading ? qsTr("Loading…") : qsTr("There are no recordings.")
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing
                    Repeater {
                        model: time.days.length
                        Controls.Button {
                            id: cell
                            required property int index
                            readonly property string day: time.days[index]?.day ?? ""
                            readonly property bool recorded: time.days[index]?.recorded ?? false
                            readonly property date date: new Date((time.days[index]?.start ?? 0) * 1000)
                            flat: true
                            checked: day === time.day
                            icon.name: recorded ? "checkmark" : "dialog-cancel"
                            icon.color: recorded ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.negativeTextColor
                            text: Qt.formatDate(date, "ddd d MMM")
                            Accessible.description: recorded ? qsTr("Recorded") : qsTr("Nothing recorded")
                            Controls.ToolTip.text: Accessible.description
                            Controls.ToolTip.visible: hovered
                            onClicked: time.day = cell.day
                        }
                    }
                }
            }
        }
    }

    component Figure: ColumnLayout {
        id: figure
        property string name
        property string value
        spacing: 0
        Kirigami.Heading { level: 2; text: figure.value }
        Controls.Label { text: figure.name; opacity: 0.7; font: Kirigami.Theme.smallFont }
    }

    FormCard.FormHeader { title: qsTr("Recordings by Hour"); visible: time.day !== "" }
    FormCard.FormCard {
        visible: time.day !== ""
        FormCard.AbstractFormDelegate {
            background: null
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.largeSpacing
                RowLayout {
                    Controls.ComboBox {
                        id: cameraBox
                        model: App.client.cameraNames(App.cameras)
                        currentIndex: App.cameras.indexOf(section.camera)
                        onActivated: section.camera = App.cameras[cameraBox.currentIndex]
                        Accessible.name: qsTr("Camera")
                    }
                    Controls.Label {
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        text: section.chosen ? qsTr("%1, for an hour").arg(App.dateTime(time.hours[section.hour]?.start ?? 0))
                            : Qt.formatDate(new Date((time.hours[0]?.start ?? 0) * 1000), Locale.LongFormat)
                    }
                    Controls.Button {
                        icon.name: "view-history"
                        text: qsTr("Open in History")
                        onClicked: App.window.openHistory(section.camera, time.hours[Math.max(0, section.hour)]?.start ?? 0)
                    }
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.gridUnit * 2
                    Figure { name: qsTr("Recorded"); value: App.duration(section.chosen ? time.hours[section.hour]?.seconds ?? 0 : time.seconds) }
                    Figure { name: qsTr("Tracked objects"); value: section.chosen ? time.hours[section.hour]?.events ?? 0 : time.events }
                    Figure { name: qsTr("Objects in frames"); value: section.chosen ? time.hours[section.hour]?.objects ?? 0 : time.objects }
                    Figure { name: qsTr("Motion"); value: section.chosen ? time.hours[section.hour]?.motion ?? 0 : time.motion }
                }
                // As high as the hour is recorded; a dot where something
                // was tracked.
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    uniformCellSizes: true
                    Repeater {
                        model: time.hours.length
                        Controls.AbstractButton {
                            id: bar
                            required property int index
                            readonly property real fraction: time.hours[index]?.fraction ?? 0
                            readonly property real seconds: time.hours[index]?.seconds ?? 0
                            readonly property real events: time.hours[index]?.events ?? 0
                            Layout.fillWidth: true
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 6
                            hoverEnabled: true
                            Accessible.name: App.time(time.hours[index]?.start ?? 0)
                            Accessible.description: qsTr("%1 recorded, %2 tracked objects").arg(App.duration(seconds)).arg(events)
                            Controls.ToolTip.text: Accessible.name + "\n" + Accessible.description
                            Controls.ToolTip.visible: hovered
                            onClicked: section.hour = section.hour === bar.index ? -1 : bar.index
                            contentItem: Item {
                                Rectangle {
                                    id: fill
                                    anchors { left: parent.left; right: parent.right; bottom: label.top; bottomMargin: 2 }
                                    height: Math.max(2, (parent.height - label.height - dot.height - 6) * bar.fraction)
                                    radius: 2
                                    color: Kirigami.Theme.highlightColor
                                    opacity: section.hour === bar.index ? 1 : bar.hovered || bar.visualFocus ? 0.8 : 0.5
                                }
                                Rectangle {
                                    id: dot
                                    anchors { horizontalCenter: parent.horizontalCenter; bottom: fill.top; bottomMargin: 2 }
                                    width: Kirigami.Units.smallSpacing
                                    height: width
                                    radius: width / 2
                                    visible: bar.events > 0
                                    color: Kirigami.Theme.textColor
                                }
                                Controls.Label {
                                    id: label
                                    anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom }
                                    // Every third, where all would run together.
                                    opacity: bar.width > implicitWidth || bar.index % 3 === 0 ? 0.7 : 0
                                    text: String(bar.index).padStart(2, "0")
                                    font: Kirigami.Theme.smallFont
                                }
                            }
                        }
                    }
                }
                Controls.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: qsTr("A bar is as high as its hour is recorded; a dot marks tracked objects. Choose an hour for its figures.")
                    font: Kirigami.Theme.smallFont
                    opacity: 0.7
                }
            }
        }
    }
}
