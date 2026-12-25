import QtQuick
import org.kde.kcmutils as KCM
import org.kde.kirigami as Kirigami

KCM.SimpleKCM {
    id: page
    property alias cfg_cameras: picker.selected
    property alias cfg_live: options.live
    property alias cfg_interval: options.interval
    property alias cfg_showNames: options.showNames
    property alias cfg_snapshotsOnBattery: options.snapshotsOnBattery

    PictureOptions {
        id: options
        CameraPicker {
            id: picker
            Kirigami.FormData.label: i18n("Cameras:")
            Kirigami.FormData.labelAlignment: Qt.AlignTop
            textWhenNoneTicked: i18n("None chosen: the first camera is shown.")
        }
    }
}
