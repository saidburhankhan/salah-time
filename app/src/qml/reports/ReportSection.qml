import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// A card with a title row (optional colour dot and a muted detail on the
// right) above its content.
Pane {
    id: section
    property var win
    property string title: ""
    property string detail: ""
    property color dotColor: "transparent"
    default property alias content: body.data
    Layout.fillWidth: true
    padding: 16
    background: Card { win: section.win }
    contentItem: ColumnLayout {
        spacing: 8
        RowLayout {
            Layout.fillWidth: true
            visible: section.title !== ""
            spacing: 8
            Rectangle {
                visible: section.dotColor.a > 0
                width: 10
                height: 10
                radius: 5
                color: section.dotColor
            }
            Label {
                Layout.fillWidth: true
                text: section.title
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: section.win.text
                font.pixelSize: 15
                font.weight: Font.DemiBold
            }
            Label {
                text: section.detail
                textFormat: Text.PlainText
                color: section.win.muted
                font.pixelSize: 12
            }
        }
        ColumnLayout {
            id: body
            Layout.fillWidth: true
            spacing: 6
        }
    }
}
