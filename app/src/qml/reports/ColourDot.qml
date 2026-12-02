import QtQuick
import "ReportText.js" as ReportText

// One day's colour: a filled dot (or square), an outline without a colour,
// a muted dash for an excused day.
Rectangle {
    id: dot
    property var win
    property var colour: null
    property bool over: false
    property bool excused: false
    property bool square: false
    property int size: 12
    width: size
    height: size
    radius: square ? 3 : size / 2
    color: colour && !excused ? ReportText.dayTint(colour, over, win.muted) : "transparent"
    border.width: colour && !excused ? 0 : 1
    border.color: win.muted
    opacity: excused ? 0.6 : 1
    Rectangle {
        visible: dot.excused
        anchors.centerIn: parent
        width: dot.size - 4
        height: 1
        color: dot.win.muted
    }
}
