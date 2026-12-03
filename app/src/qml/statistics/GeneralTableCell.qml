import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// One value cell of the General table: a minutes bar or a scale tint behind right-aligned text.
Item {
    required property var owner
    id: cell
    property var column: ({})
    property var cellValue
    property bool total: false
    readonly property real textRoom: 80
    width: column.id === "minutes" ? owner.minutesWidth : owner.cellWidth
    height: parent ? parent.height : 34
    Rectangle {
        visible: cell.column.id === "minutes" && !cell.total && Number(cell.cellValue || 0) > 0
        anchors.left: parent.left
        anchors.leftMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        height: 14
        radius: 3
        width: Math.max(2, (parent.width - cell.textRoom - 12) * Number(cell.cellValue || 0) / Math.max(1, owner.minutesMax))
        color: Qt.rgba(owner.win.accentColor.r, owner.win.accentColor.g, owner.win.accentColor.b, 0.16)
    }
    Rectangle {
        visible: cell.column.kind === "scale" && owner.present(cell.cellValue)
        anchors.fill: parent
        anchors.margins: 4
        radius: 4
        color: owner.win.scaleTint(cell.cellValue, cell.column.scale_max)
    }
    Label {
        anchors.fill: parent
        anchors.rightMargin: 12
        horizontalAlignment: Text.AlignRight
        verticalAlignment: Text.AlignVCenter
        text: owner.cellText(cell.column, cell.cellValue)
        textFormat: Text.PlainText
        color: owner.present(cell.cellValue) ? owner.win.text : owner.win.muted
        font.family: owner.win.mono
        font.pixelSize: 12
        font.features: { "tnum": 1 }
        font.weight: cell.total ? Font.DemiBold : Font.Normal
    }
}
