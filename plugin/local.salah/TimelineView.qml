import QtQuick
import Quickshell
import qs.Commons
import qs.Ui

// The day's rows in a ListView, plus the floating row that follows a drag.
Item {
  id: view

  required property var host
  required property var controller
  required property bool composing
  required property real limit
  property alias list: timelineList
  height: composing ? Math.min(timelineList.contentHeight, Math.max(Style.space(96), limit))
    : timelineList.contentHeight

  ListView {
    id: timelineList
    anchors.fill: parent
    interactive: composing && contentHeight > height
    model: controller.timelineModel
    clip: composing
    focus: controller.dragKey !== ""

    move: Transition {
      NumberAnimation {
        properties: "y"
        duration: Style.duration(120)
        easing.type: Easing.OutCubic
      }
    }
    displaced: Transition {
      NumberAnimation {
        properties: "y"
        duration: Style.duration(120)
        easing.type: Easing.OutCubic
      }
    }

    Keys.onEscapePressed: function(event) {
      if (controller.dragKey !== "") {
        controller.cancelDrag()
        event.accepted = true
      }
    }

    delegate: TimelineRow {
      host: view.host
      controller: view.controller
      timeline: timelineList
      strings: view.host.tr
      fontFamily: view.host.bar ? view.host.bar.fontFamily : Style.font.family
      foreground: view.host.foreground
      mutedForeground: view.host.mutedForeground
    }
  }

  Rectangle {
    visible: controller.dragKey !== ""
    x: Style.space(28)
    y: Math.max(0, Math.min(view.height - height,
      controller.dragPointerY - timelineList.contentY - height / 2))
    width: view.width - Style.space(28)
    height: Style.space(38)
    z: 20
    radius: Style.cornerRadius
    color: Commons.Color.background
    border.width: Style.spacing.hairline
    border.color: Style.selectedStateColor(host.foreground, Commons.Color.accent)
    scale: 1.02

    Text {
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.leftMargin: Style.space(12)
      anchors.rightMargin: Style.space(12)
      anchors.verticalCenter: parent.verticalCenter
      textFormat: Text.PlainText
      text: controller.dragTitle
      color: host.foreground
      font.family: host.bar ? host.bar.fontFamily : Style.font.family
      font.pixelSize: Style.font.bodySmall
      elide: Text.ElideRight
    }
  }
}
