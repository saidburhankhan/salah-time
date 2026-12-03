import QtQuick
import Quickshell
import qs.Commons
import qs.Ui

// The next prayer's name, countdown and time at the top of the panel.
Item {
  required property var host
  implicitHeight: heroColumn.implicitHeight

  Column {
    id: heroColumn
    anchors.left: parent.left
    anchors.right: heroTime.left
    anchors.rightMargin: Style.space(12)
    spacing: Style.space(2)

    PanelSectionHeader {
      width: parent.width
      text: host.tr.t("panel.next")
      foreground: host.foreground
      fontFamily: host.bar ? host.bar.fontFamily : Style.font.family
    }

    Text {
      width: parent.width
      textFormat: Text.PlainText
      text: host.prayerName(host.report && host.report.next ? host.report.next.id : "", host.nextName)
        || host.tr.t("panel.noTimeSymbol")
      color: host.foreground
      font.family: host.bar ? host.bar.fontFamily : Style.font.family
      font.pixelSize: Style.font.display
      font.bold: true
      elide: Text.ElideRight
    }

    Text {
      width: parent.width
      textFormat: Text.PlainText
      text: host.tr.t("panel.beginsIn").arg(host.remainingLong)
      color: host.mutedForeground
      font.family: host.bar ? host.bar.fontFamily : Style.font.family
      font.pixelSize: Style.font.bodySmall
    }
  }

  Text {
    id: heroTime
    anchors.right: parent.right
    anchors.verticalCenter: heroColumn.verticalCenter
    textFormat: Text.PlainText
    text: host.nextTime || host.tr.t("panel.noTimeSymbol")
    color: host.foreground
    font.family: host.bar ? host.bar.fontFamily : Style.font.family
    font.pixelSize: Style.font.displayLarge
    font.bold: true
  }
}
