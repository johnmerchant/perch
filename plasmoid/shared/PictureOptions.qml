// How the widget and the wallpaper take pictures: snapshots or live video,
// how often, names, and the battery.
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Kirigami.FormLayout {
    id: options
    property bool live: false
    property int interval: 10
    property bool showNames: true
    property bool snapshotsOnBattery: true

    QQC2.RadioButton {
        Kirigami.FormData.label: i18n("Show:")
        text: i18n("Snapshots")
        checked: !options.live
        onToggled: options.live = !checked
    }
    RowLayout {
        enabled: !options.live
        QQC2.Label { text: i18n("Every") }
        QQC2.SpinBox {
            from: 1; to: 3600
            value: options.interval
            onValueModified: options.interval = value
        }
        QQC2.Label { text: i18n("seconds") }
    }
    QQC2.RadioButton {
        text: i18n("Live video")
        checked: options.live
        onToggled: options.live = checked
    }
    QQC2.CheckBox {
        enabled: options.live
        text: i18n("Snapshots instead on battery power")
        checked: options.snapshotsOnBattery
        onToggled: options.snapshotsOnBattery = checked
    }
    QQC2.CheckBox {
        Kirigami.FormData.label: i18n("Names:")
        text: i18n("Show camera names")
        checked: options.showNames
        onToggled: options.showNames = checked
    }
}
