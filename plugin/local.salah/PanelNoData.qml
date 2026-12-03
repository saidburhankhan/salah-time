import QtQuick
import Quickshell
import qs.Commons
import qs.Ui

// Shown before the first report arrives, or when status keeps failing.
Column {
  required property var host
  spacing: Style.space(5)

  Text {
    width: parent.width
    textFormat: Text.PlainText
    text: host.tr.t("panel.noData")
    color: host.foreground
    font.family: host.bar ? host.bar.fontFamily : Style.font.family
    font.pixelSize: Style.font.body
    font.bold: true
    wrapMode: Text.WordWrap
  }

  Text {
    visible: host.errorMessage !== ""
    width: parent.width
    textFormat: Text.PlainText
    text: host.errorMessage
    color: host.mutedForeground
    font.family: host.bar ? host.bar.fontFamily : Style.font.family
    font.pixelSize: Style.font.caption
    wrapMode: Text.WrapAnywhere
    maximumLineCount: 3
    elide: Text.ElideRight
  }

  Text {
    width: parent.width
    textFormat: Text.PlainText
    text: host.tr.t("panel.retryHint")
    color: host.mutedForeground
    font.family: host.bar ? host.bar.fontFamily : Style.font.family
    font.pixelSize: Style.font.bodySmall
    wrapMode: Text.WordWrap
  }
}
