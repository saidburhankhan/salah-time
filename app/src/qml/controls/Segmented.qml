import QtQuick
import QtQuick.Controls

// A neutral segmented control: one choice among a few (a report range, the
// bucket size). The selected segment is a subtle raised surface, never the
// accent (docs/design.md). `model`: [{ id, name, enabled }]; each segment is
// named `namePrefix + id` and has `selected`.
Rectangle {
    id: seg
    property var win
    property var model: []
    property string current: ""
    property string namePrefix: ""
    property int segmentHeight: 34
    property int fontSize: 13
    signal picked(string id)
    implicitWidth: row.implicitWidth + 2
    implicitHeight: segmentHeight
    radius: Math.max(6, theme.radius)
    color: "transparent"
    border.width: 1
    border.color: win.border

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 0
        Repeater {
            model: seg.model
            Button {
                id: segment
                required property var modelData
                required property int index
                readonly property bool selected: seg.current === String(modelData.id)
                objectName: seg.namePrefix + modelData.id
                text: String(modelData.name)
                enabled: modelData.enabled !== false
                implicitHeight: seg.segmentHeight - 2
                topInset: 0
                bottomInset: 0
                leftInset: 0
                rightInset: 0
                leftPadding: 12
                rightPadding: 12
                topPadding: 0
                bottomPadding: 0
                contentItem: Text {
                    text: segment.text
                    textFormat: Text.PlainText
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    color: !segment.enabled ? "#5c5850" : segment.selected ? seg.win.text : seg.win.muted
                    font.pixelSize: seg.fontSize
                    font.weight: segment.selected ? Font.Medium : Font.Normal
                }
                background: Rectangle {
                    radius: Math.max(4, theme.radius - 1)
                    color: segment.selected ? seg.win.raised
                        : segment.down ? seg.win.border
                        : segment.hovered && segment.enabled ? seg.win.hoverFill : "transparent"
                }
                onClicked: seg.picked(String(modelData.id))
            }
        }
    }
}
