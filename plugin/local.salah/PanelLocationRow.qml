import QtQuick
import Quickshell
import qs.Commons
import qs.Ui

// Location source line with its network notice, the weekly-review link and the refresh button.
Item {
  required property var host
  implicitHeight: Math.max(locationLine.implicitHeight, refreshButton.implicitHeight)

  Text {
    id: locationLine
    anchors.left: parent.left
    anchors.right: weeklyReviewLink.visible ? weeklyReviewLink.left : refreshButton.left
    anchors.rightMargin: Style.space(6)
    anchors.verticalCenter: parent.verticalCenter
    textFormat: Text.PlainText
    text: host.report
      ? host.tr.t("panel.locationSource")
          .arg(String(host.report.location || ""))
          .arg(String(host.report.source_name || host.report.method_name || host.report.method || ""))
      : ""
    color: host.mutedForeground
    font.family: host.bar ? host.bar.fontFamily : Style.font.family
    font.pixelSize: Style.font.caption
    elide: Text.ElideRight

    MouseArea {
      id: locationHover
      anchors.fill: parent
      hoverEnabled: host.autoLocation
      acceptedButtons: Qt.NoButton
    }

    PanelToolTip {
      visible: host.autoLocation && locationHover.containsMouse
      text: host.tr.t("panel.networkLocationNotice")
      fontFamily: host.bar ? host.bar.fontFamily : Style.font.family
    }
  }

  Button {
    id: weeklyReviewLink
    visible: host.showWeeklyReview
    anchors.right: refreshButton.left
    anchors.rightMargin: Style.space(5)
    anchors.verticalCenter: parent.verticalCenter
    text: host.tr.t("panel.weeklyReview")
    foreground: host.mutedForeground
    fontFamily: host.bar ? host.bar.fontFamily : Style.font.family
    fontSize: Style.font.caption
    horizontalPadding: Style.space(5)
    verticalPadding: Style.space(2)
    focusable: true
    onClicked: {
      Quickshell.execDetached(host.weeklyReviewCommand)
      host.close()
    }
  }

  Button {
    id: refreshButton
    anchors.right: parent.right
    anchors.verticalCenter: parent.verticalCenter
    width: Style.space(32)
    height: Style.space(28)
    iconText: host.tr.t("panel.refreshSymbol")
    tooltipText: host.tr.t("panel.refreshNow")
    foreground: host.foreground
    fontFamily: host.bar ? host.bar.fontFamily : Style.font.family
    horizontalPadding: Style.space(5)
    verticalPadding: Style.space(2)
    onClicked: host.syncLocation(true)
  }
}
