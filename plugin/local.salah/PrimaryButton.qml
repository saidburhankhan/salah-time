import QtQuick
import QtQuick.Controls
import qs.Commons
import qs.Commons as Commons

// The popup's primary action: the filled accent with dark text, used only for
// what needs attention (docs/design.md). The kit's Button has no filled role
// (its hover fill would hide dark text), so this keeps its radius and size.
Rectangle {
  id: button

  property string text: ""
  property string tooltipText: ""
  property string fontFamily: Style.font.family
  property real fontSize: Style.font.caption
  property real horizontalPadding: Style.space(8)
  readonly property string role: "primary"

  signal clicked()

  implicitWidth: label.implicitWidth + horizontalPadding * 2
  implicitHeight: Style.space(24)
  width: implicitWidth
  radius: Style.cornerRadius
  color: Commons.Color.accent
  opacity: area.pressed ? 0.75 : area.containsMouse ? 0.88 : 1

  Text {
    id: label
    anchors.centerIn: parent
    textFormat: Text.PlainText
    text: button.text
    color: Commons.Color.background
    font.family: button.fontFamily
    font.pixelSize: button.fontSize
    font.bold: true
  }

  MouseArea {
    id: area
    anchors.fill: parent
    hoverEnabled: true
    cursorShape: Qt.PointingHandCursor
    onClicked: button.clicked()
  }

  ToolTip {
    visible: button.tooltipText !== "" && area.containsMouse
    text: button.tooltipText
    delay: 400
  }
}
