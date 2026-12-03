import QtQuick
import QtQuick.Controls
import "FormKeys.js" as FormKeys

// A choice among several (a kind, a project, a decision). The selected one
// is a neutral raised surface: the accent is kept for the primary action
// and "needs attention" (docs/design.md).
Button {
    id: control
    property var win
    Keys.onPressed: event => FormKeys.route(event, control.win)
    property bool selected: false
    // Optional colour dot before the label (projects, tags).
    property color dotColor: "transparent"
    readonly property bool hasDot: dotColor.a > 0
    implicitHeight: 40
    leftPadding: 15
    rightPadding: 15
    contentItem: Item {
        implicitWidth: chipRow.implicitWidth
        implicitHeight: chipRow.implicitHeight
        Row {
            id: chipRow
            anchors.centerIn: parent
            spacing: 8
            Rectangle {
                visible: control.hasDot
                width: 10
                height: 10
                radius: 5
                anchors.verticalCenter: parent.verticalCenter
                color: control.dotColor
                border.width: 0
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: control.text
                textFormat: Text.PlainText
                color: !control.enabled ? "#6f6b63" : (control.selected ? control.win.text : "#bdb8ae")
                font.pixelSize: 14
                font.weight: control.selected ? Font.Medium : Font.Normal
            }
        }
    }
    background: Rectangle {
        radius: Math.max(6, theme.radius)
        color: control.selected
            ? (control.down ? control.win.border : control.win.raised)
            : (control.down ? control.win.border : "transparent")
        border.width: 1
        border.color: control.selected ? control.win.raisedBorder : control.win.border
        opacity: control.enabled ? 1 : 0.6
    }
}
