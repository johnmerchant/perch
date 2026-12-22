// The columns and rows that make `count` pictures of one shape largest in
// a space. Qt Quick alone: the lock screen uses it too.
import QtQuick

QtObject {
    property int count: 0
    property real aspect: 16 / 9
    property real width: 0
    property real height: 0

    readonly property int columns: {
        let best = 1, size = 0
        for (let c = 1; c <= count; c++) {
            const room = Math.min(width / c / aspect, height / Math.ceil(count / c))
            if (room > size) { best = c; size = room }
        }
        return best
    }
    readonly property int rows: Math.max(1, Math.ceil(count / columns))
}
