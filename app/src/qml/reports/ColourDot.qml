import QtQuick
import "ReportText.js" as ReportText

// One day's colour: a filled dot (or square), an outline without a colour.
Rectangle {
    id: dot
    property var win
    property var colour: null
    property bool over: false
    property bool square: false
    property int size: 12
    width: size
    height: size
    radius: square ? 3 : size / 2
    color: colour ? ReportText.dayTint(colour, over, win.muted) : "transparent"
    border.width: colour ? 0 : 1
    border.color: win.muted
}
