import QtQuick

QtObject {
    property int count: 0
    property real aspect: 16 / 9
    property real width: 0
    property real height: 0

    readonly property int columns: {
        let columnsForLargest = 1, largestHeight = 0
        for (let c = 1; c <= count; c++) {
            const pictureHeight = Math.min(width / c / aspect, height / Math.ceil(count / c))
            if (pictureHeight > largestHeight) { columnsForLargest = c; largestHeight = pictureHeight }
        }
        return columnsForLargest
    }
    readonly property int rows: Math.max(1, Math.ceil(count / columns))
}
