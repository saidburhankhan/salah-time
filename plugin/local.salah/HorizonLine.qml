import QtQuick
import qs.Commons
import qs.Ui

// The horizons under the next prayer: the day's colour, streak and the
// nearest checkpoint over every horizon, then one line per horizon (Day N of
// its length or "starts in n d", its next checkpoint), at most three then
// "+n more", and "Checkpoint due" when a review waits. Renders nothing
// without a live horizon.
Column {
  id: line

  required property var host
  readonly property var summary: host.horizonSummary
  readonly property string fontFamily: host.bar ? host.bar.fontFamily : Style.font.family

  visible: summary !== null
  spacing: Style.space(4)

  Row {
    visible: line.summary !== null && line.summary.line !== ""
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

  Repeater {
    model: line.summary ? line.summary.lines : []

    Text {
      required property var modelData
      required property int index
      objectName: "salahHorizonRow_" + index
      width: line.width
      leftPadding: Style.space(14)
      textFormat: Text.PlainText
      text: modelData.text
      color: modelData.running ? line.host.foreground : line.host.mutedForeground
      font.family: line.fontFamily
      font.pixelSize: Style.font.caption
      elide: Text.ElideRight
    }
  }

  Text {
    objectName: "salahHorizonMore"
    visible: line.summary !== null && line.summary.more !== ""
    width: parent.width
    leftPadding: Style.space(14)
    textFormat: Text.PlainText
    text: line.summary ? line.summary.more : ""
    color: line.host.mutedForeground
    font.family: line.fontFamily
    font.pixelSize: Style.font.caption
  }

  // A checkpoint waits for review: open the app's checkpoint page.
  Button {
    objectName: "salahCheckpointDue"
    visible: line.summary !== null && line.summary.due > 0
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
}
