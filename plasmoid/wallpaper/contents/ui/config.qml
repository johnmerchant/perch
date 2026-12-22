import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

PictureOptions {
    id: options
    // Lines up with the rest of Plasma's own page.
    twinFormLayouts: typeof parentLayout === "undefined" ? [] : parentLayout

    property alias cfg_cameras: picker.selected
    property alias cfg_live: options.live
    property alias cfg_interval: options.interval
    property alias cfg_showNames: options.showNames
    property alias cfg_snapshotsOnBattery: options.snapshotsOnBattery
    property alias cfg_keepAwake: awake.checked

    QQC2.CheckBox {
        id: awake
        Kirigami.FormData.label: i18n("Screen:")
        text: i18n("Keep on while the cameras show")
    }
    QQC2.Label {
        Layout.maximumWidth: Kirigami.Units.gridUnit * 20
        wrapMode: Text.Wrap
        opacity: 0.7
        text: i18n("Plasma keeps every screen on, not only this one. The screen still locks as set in Screen Locking.")
    }
    CameraPicker {
        id: picker
        Kirigami.FormData.label: i18n("Cameras:")
        Kirigami.FormData.labelAlignment: Qt.AlignTop
        whenNone: i18n("None chosen: every camera is shown.")
    }
    QQC2.Label {
        Layout.maximumWidth: Kirigami.Units.gridUnit * 20
        wrapMode: Text.Wrap
        opacity: 0.7
        text: i18n("On the lock screen none of this applies: it shows only pictures of the cameras allowed in Perch's settings, under Lock Screen.")
    }
}
