import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "GoalLogic.js" as GoalLogic
import "HorizonLogic.js" as HorizonLogic

// The bar face: the prayer countdown button, the "+" bump button and the two
// colour dots painted into the label's gaps.
Item {
  id: buttons

  required property var host
  property alias button: barButton
  property alias bumpButton: bumpAction
  property alias bumpPulse: bumpPulseTimer
  anchors.fill: parent

  implicitWidth: host.vertical ? barButton.implicitWidth
    : (host.runningTimer ? Math.max(Style.space(250), barButton.implicitWidth + bumpAction.implicitWidth)
      : Math.max(Style.space(180), barButton.implicitWidth))
  implicitHeight: barButton.implicitHeight + (host.vertical && host.runningTimer ? bumpAction.implicitHeight : 0)

  WidgetButton {
    id: barButton
    x: !host.vertical && host.runningTimer ? (host.width - width - bumpAction.width) / 2 : 0
    width: !host.vertical && host.runningTimer ? implicitWidth : host.width
    height: host.vertical ? implicitHeight : host.height
    bar: host.bar
    text: host.vertical
      ? host.tr.t("bar.symbol") + (host.reminderBadge ? "\n" + host.reminderBadge : "")
      : host.displayText
    labelVisible: true
    horizontalMargin: host.runningTimer ? 2 : 8.75
    verticalPadding: 8.75
    tooltipText: (host.localizedNextName !== ""
      ? host.tr.t("bar.tooltip").arg(host.localizedNextName).arg(host.nextTime).arg(host.remainingLong)
      : host.tr.t("bar.unavailable"))
      + (host.dueReminders.length
        ? "\n" + host.tr.tn("reminder.count", host.dueReminders.length)
          .arg(Commons.I18n.formatNumber(host.dueReminders.length)) : "")
      + (host.runningTimer
        ? "\n" + host.tr.t("bar.runningTooltip").arg(host.runningTitle).arg(host.runningTotalMinutes) : "")
      + (HorizonLogic.summaryText(host.horizonSummary) !== "" ? "\n" + HorizonLogic.summaryText(host.horizonSummary) : "")
    pressFeedbackButtons: Qt.NoButton
    onPressed: function(mouseButton) {
      if (mouseButton === Qt.MiddleButton) host.syncLocation(true)
      else if (mouseButton === Qt.LeftButton) host.toggle()
    }
  }

  WidgetButton {
    id: bumpAction
    visible: host.runningTimer !== null
    bar: host.bar
    x: host.vertical ? 0 : barButton.x + barButton.width
    y: host.vertical ? barButton.height : 0
    width: host.vertical ? host.width : implicitWidth
    height: host.vertical ? implicitHeight : host.height
    horizontalMargin: 5
    verticalPadding: 2
    text: "+"
    tooltipText: host.tr.t("session.bumpHint")
    interactive: host.canAnnotateTimer
    dimmed: !host.canAnnotateTimer
    active: bumpPulseTimer.running
    activeColor: Commons.Color.accent
    onPressed: function(mouseButton) {
      if (!host.canAnnotateTimer || (mouseButton !== Qt.LeftButton && mouseButton !== Qt.RightButton)) return
      host.bump(1, true)
      if (mouseButton === Qt.RightButton) host.openNote("bar")
    }
  }

  Timer {
    id: bumpPulseTimer
    interval: 220
  }


  TextMetrics {
    id: barPrefixMetrics
    font.family: barButton.fontFamily
    font.pixelSize: barButton.fontSize
    text: host.barLead + "\u2002"
  }

  TextMetrics {
    id: horizonPrefixMetrics
    font.family: barButton.fontFamily
    font.pixelSize: barButton.fontSize
    text: host.barPrefix + "\u2002"
  }

  // The day's colour dot before "D12" (muted for a day without a scoring
  // goal). Horizontal bars only.
  Rectangle {
    objectName: "salahDayColourDot"
    readonly property real size: Math.max(5, Math.round(barButton.fontSize * 0.55))
    visible: host.horizonMark !== null && !host.vertical && barButton.visible
    width: size
    height: size
    radius: size / 2
    color: (host.horizonMark ? GoalLogic.stateTint(host.horizonMark.state) : "") || host.mutedForeground
    x: Math.round(barButton.x + (barButton.width - barButton.labelWidth) / 2 + horizonPrefixMetrics.advanceWidth
      + (barGapMetrics.advanceWidth - size) / 2)
    y: Math.round((barButton.height - size) / 2)
  }

  TextMetrics {
    id: barGapMetrics
    font.family: barButton.fontFamily
    font.pixelSize: barButton.fontSize
    text: "\u2002"
  }

  // The running session's project colour, painted into the gap the label
  // leaves for it (the label itself is one plain-text colour). A vertical
  // bar shows only the dot, in the corner of the symbol.
  Rectangle {
    readonly property real size: Math.max(5, Math.round(barButton.fontSize * 0.55))
    visible: host.runningTimer !== null && barButton.visible
    width: size
    height: size
    radius: size / 2
    color: host.runningColor
    x: host.vertical
      ? barButton.width - size - Style.space(3)
      : Math.round(barButton.x + (barButton.width - barButton.labelWidth) / 2 + barPrefixMetrics.advanceWidth
        + (barGapMetrics.advanceWidth - size) / 2)
    y: host.vertical ? Style.space(3) : Math.round((barButton.height - size) / 2)
  }
}
