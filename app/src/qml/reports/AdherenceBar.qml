import QtQuick

// The share of green / yellow / red days of an Adherence row as one stacked
// bar; an empty track when nothing was scored.
Item {
    id: bar
    property var win
    property var adherence: ({})
    readonly property real total: Number(adherence.scored || 0)
    implicitHeight: 8
    implicitWidth: 120

    Rectangle {
        anchors.fill: parent
        radius: 3
        color: bar.win.border
    }
    Row {
        anchors.fill: parent
        visible: bar.total > 0
        Repeater {
            model: [
                { n: Number(bar.adherence.green || 0), tint: bar.win.stateGreen },
                { n: Number(bar.adherence.yellow || 0), tint: bar.win.stateYellow },
                { n: Number(bar.adherence.red || 0), tint: bar.win.stateRed }
            ]
            Rectangle {
                required property var modelData
                width: bar.total > 0 ? bar.width * modelData.n / bar.total : 0
                height: bar.height
                color: modelData.tint
            }
        }
    }
}
