import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// The horizon line under the next prayer: the day's colour, Day N · block ·
// streak · nearest goal checkpoint, and today's excuse (sick / travel /
// other) or its undo. Renders nothing without a horizon.
Column {
  id: line

  required property var host
  readonly property var summary: host.horizonSummary
  readonly property string fontFamily: host.bar ? host.bar.fontFamily : Style.font.family
  readonly property bool busy: host.excuseOp !== ""
  property bool choosing: false

  visible: summary !== null && summary.line !== ""
  spacing: Style.space(4)

  onSummaryChanged: if (!summary || summary.excused) choosing = false

  Row {
    width: parent.width
    spacing: Style.space(6)

    Rectangle {
      visible: line.summary !== null && line.summary.started
      y: Math.max(0, (Style.font.bodySmall * 1.4 - height) / 2)
      width: Style.space(8)
      height: width
      radius: width / 2
      color: line.summary && line.summary.tint !== "" ? line.summary.tint : line.host.mutedForeground
    }

    Text {
      objectName: "salahHorizonLine"
      width: parent.width - Style.space(14)
      textFormat: Text.PlainText
      text: line.summary ? line.summary.line : ""
      color: line.host.foreground
      font.family: line.fontFamily
      font.pixelSize: Style.font.bodySmall
      wrapMode: Text.WordWrap
      maximumLineCount: 2
      elide: Text.ElideRight
    }
  }

  // Excused: the reason and an undo. Otherwise one action that opens the
  // three reasons.
  Row {
    visible: line.summary !== null && line.summary.started
    spacing: Style.space(4)

    Text {
      visible: line.summary !== null && line.summary.excused
      anchors.verticalCenter: parent.verticalCenter
      textFormat: Text.PlainText
      text: line.summary && line.summary.excused ? line.host.tr.t("horizon.excusedAs").arg(line.summary.reason) : ""
      color: line.host.mutedForeground
      font.family: line.fontFamily
      font.pixelSize: Style.font.caption
    }

    Button {
      visible: line.summary !== null && line.summary.excused
      height: Style.space(24)
      text: line.host.tr.t("horizon.unexcuse")
      enabled: !line.busy
      bordered: true
      foreground: line.host.mutedForeground
      fontFamily: line.fontFamily
      fontSize: Style.font.caption
      horizontalPadding: Style.space(6)
      verticalPadding: 0
      onClicked: line.host.unexcuseToday()
    }

    // A goal checkpoint waits for review: open the app's checkpoint page.
    Button {
      objectName: "salahCheckpointDue"
      visible: line.summary !== null && line.summary.due > 0 && !line.choosing
      height: Style.space(24)
      text: line.host.tr.t("horizon.checkpointDue")
      tooltipText: line.host.tr.t("horizon.checkpointDueHint")
      bordered: true
      foreground: "#c49a45"
      fontFamily: line.fontFamily
      fontSize: Style.font.caption
      horizontalPadding: Style.space(6)
      verticalPadding: 0
      onClicked: line.host.openCheckpointReview()
    }

    Button {
      visible: line.summary !== null && !line.summary.excused && !line.choosing
      height: Style.space(24)
      text: line.host.tr.t("horizon.excuse")
      tooltipText: line.host.tr.t("horizon.excuseHint")
      enabled: !line.busy
      bordered: true
      foreground: line.host.mutedForeground
      fontFamily: line.fontFamily
      fontSize: Style.font.caption
      horizontalPadding: Style.space(6)
      verticalPadding: 0
      onClicked: line.choosing = true
    }

    Repeater {
      model: line.choosing ? ["sick", "travel", "other"] : []

      Button {
        required property string modelData
        height: Style.space(24)
        text: line.host.tr.t("horizon.reason." + modelData)
        enabled: !line.busy
        bordered: true
        foreground: line.host.foreground
        fontFamily: line.fontFamily
        fontSize: Style.font.caption
        horizontalPadding: Style.space(6)
        verticalPadding: 0
        onClicked: line.host.excuseToday(modelData)
      }
    }

    Button {
      visible: line.choosing
      height: Style.space(24)
      text: line.host.tr.t("horizon.cancel")
      foreground: line.host.mutedForeground
      fontFamily: line.fontFamily
      fontSize: Style.font.caption
      horizontalPadding: Style.space(6)
      verticalPadding: 0
      onClicked: line.choosing = false
    }
  }

  Text {
    visible: text !== ""
    width: parent.width
    textFormat: Text.PlainText
    text: line.host.horizonError
    color: Commons.Color.urgent
    font.family: line.fontFamily
    font.pixelSize: Style.font.caption
    wrapMode: Text.WrapAnywhere
    maximumLineCount: 2
    elide: Text.ElideRight
  }
}
