import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// One row in the day timeline: a prayer header, an item, an add row, or a
// boundary marker. Drag, expand, and edit state live in the panel controller
// passed in as `controller`.
Item {
  id: timelineRow

  required property int index
  required property string rowType
  required property string rowKey
  required property string block
  required property string itemId
  required property string title
  required property string time
  required property string itemState
  required property string projectId
  required property color projectColor
  required property string epicName
  required property int plannedMinutes
  required property int minutes
  required property int count
  required property int resourceCount
  required property bool hasResourceSupport
  required property string repeat
  required property bool timerRunning
  required property string detailText
  // A routine's day goal: "floor / standard" and its state tint ("" neutral).
  required property string goalText
  required property string goalTint
  required property string scheduleText
  required property string nextOccurrence
  required property bool carried
  required property bool current
  required property bool marked
  required property bool passed
  required property bool pending

  property var host
  property var controller
  property var timeline
  property var strings
  property string fontFamily
  property color foreground
  property color mutedForeground

  readonly property bool dragging: controller !== null && controller.dragKey === rowKey
  readonly property bool done: itemState === "done"
  readonly property bool expanded: rowType === "item"
    && controller !== null && controller.expandedItemId === itemId
  property bool editing: false

  onExpandedChanged: if (!expanded) editing = false

  function selectRow() {
    timeline.currentIndex = index
    if (controller.expandedItemId !== ""
        && controller.expandedItemId !== itemId
        && controller.leaveRowNote())
      controller.collapseExpanded()
  }

  function cancelForm() {
    if (!editing) return actions.cancelForm()
    endTitleEdit()
    return true
  }

  function saveForm() {
    if (!editing) return actions.saveForm()
    host.editItem(itemData, itemLine.titleEditor.text)
    endTitleEdit()
    return true
  }

  function endTitleEdit() {
    editing = false
    controller.editingKey = ""
    controller.forceActiveFocus()
  }

  function beginTitleEdit() {
    if (repeat !== "none" || !controller.leaveRowNote()) return
    editing = true
    itemLine.titleEditor.text = title
    controller.editingKey = rowKey
    itemLine.titleEditor.forceActiveFocus()
    itemLine.titleEditor.selectAll()
  }

  readonly property var itemData: ({
    "id": itemId, "title": title, "block": block, "state": itemState,
    "projectId": projectId, "projectColor": projectColor, "epicName": epicName, "plannedMinutes": plannedMinutes, "minutes": minutes,
    "count": count, "repeat": repeat, "timerRunning": timerRunning,
    "detailText": detailText, "scheduleText": scheduleText,
    "nextOccurrence": nextOccurrence, "carried": carried
  })
  // Today's sessions of this item, read from the latest status report.
  readonly property var sessions: rowType === "item" && expanded && host
    ? host.itemSessions(itemId, host.report) : []

  width: timeline ? timeline.width : 0
  height: rowType === "header" ? Style.space(40)
    : (rowType === "item" ? (expanded ? Style.space(48) + actions.implicitHeight : Style.space(42))
      : (rowType === "marker" ? Style.space(24) : Style.space(27)))
  Behavior on height {
    NumberAnimation { duration: Style.duration(120); easing.type: Easing.OutCubic }
  }
  opacity: dragging ? 0 : (pending ? 0.5 : (passed && !current ? 0.58 : 1))

  PrayerRow {
    anchors.fill: parent
    visible: timelineRow.rowType === "header"
    strings: timelineRow.strings
    fontFamily: timelineRow.fontFamily
    foreground: timelineRow.foreground
    mutedForeground: timelineRow.mutedForeground
    block: timelineRow.block
    title: timelineRow.host ? timelineRow.host.prayerName(timelineRow.block, timelineRow.title) : timelineRow.title
    time: timelineRow.time
    current: timelineRow.current
    marked: timelineRow.marked
    onToggleRequested: timelineRow.host.togglePrayer({ "id": timelineRow.block })
  }

  Rectangle {
    visible: timelineRow.rowType === "item" && timelineRow.expanded
    anchors.fill: parent
    anchors.leftMargin: Style.space(28)
    radius: Style.cornerRadius
    color: Style.hoverFillFor(timelineRow.foreground, Commons.Color.accent)
    border.width: Style.spacing.hairline
    border.color: Style.normalBorderFor(timelineRow.foreground, Commons.Color.accent)
  }

  ItemLine {
    id: itemLine
    row: timelineRow
  }

  RowActions {
    id: actions
    visible: timelineRow.rowType === "item" && timelineRow.expanded
    anchors.left: parent.left
    anchors.leftMargin: Style.space(58)
    anchors.right: parent.right
    anchors.rightMargin: Style.space(3)
    anchors.top: parent.top
    anchors.topMargin: Style.space(44)
    strings: timelineRow.strings
    controller: timelineRow.controller
    rowKey: timelineRow.rowKey
    resourceHost: timelineRow.host
    resourceItemId: timelineRow.hasResourceSupport ? timelineRow.itemId : ""
    fontFamily: timelineRow.fontFamily
    foreground: timelineRow.foreground
    mutedForeground: timelineRow.mutedForeground
    repeat: timelineRow.repeat
    sessions: timelineRow.sessions
    runningElapsed: timelineRow.host ? timelineRow.host.runningElapsedText : ""
    errorText: timelineRow.host && timelineRow.host.rowErrorKey === timelineRow.rowKey ? timelineRow.host.rowErrorText : ""
    onBeginEdit: timelineRow.beginTitleEdit()
    onRemoveConfirmed: {
      timelineRow.controller.collapseExpanded()
      timelineRow.host.removeItem(timelineRow.itemData)
    }
    onAddTimeRequested: timelineRow.host.openLogPanel("item:" + timelineRow.itemId)
    onRemoveSessionRequested: function(sessionId) { timelineRow.host.removeSession(timelineRow.itemData, sessionId) }
    onMinutesEdited: function(sessionId, minutes) {
      timelineRow.host.editSessionMinutes(timelineRow.itemData, sessionId, minutes)
    }
  }

  Button {
    visible: timelineRow.rowType === "add"
    anchors.left: parent.left
    anchors.leftMargin: Style.space(34)
    anchors.verticalCenter: parent.verticalCenter
    height: Style.space(25)
    text: timelineRow.strings.t("panel.addRow").arg(timelineRow.host.prayerName(timelineRow.block, timelineRow.block))
    tooltipText: timelineRow.strings.t("panel.addTo").arg(timelineRow.host.prayerName(timelineRow.block, timelineRow.block))
    foreground: timelineRow.mutedForeground
    fontFamily: timelineRow.fontFamily
    horizontalPadding: Style.space(5)
    verticalPadding: Style.space(1)
    onClicked: timelineRow.host.presetQuickAdd(timelineRow.block)
  }

  Item {
    visible: timelineRow.rowType === "marker"
    anchors.fill: parent

    Text {
      anchors.left: parent.left
      anchors.leftMargin: Style.space(38)
      anchors.verticalCenter: parent.verticalCenter
      textFormat: Text.PlainText
      text: timelineRow.rowKey === "marker:sunrise"
        ? timelineRow.strings.t("boundary.sunrise") : timelineRow.strings.t("boundary.sleep")
      color: timelineRow.mutedForeground
      font.family: timelineRow.fontFamily
      font.pixelSize: Style.font.caption
    }
    Text {
      anchors.right: parent.right
      anchors.rightMargin: Style.space(10)
      anchors.verticalCenter: parent.verticalCenter
      textFormat: Text.PlainText
      text: timelineRow.time
      color: timelineRow.mutedForeground
      font.family: timelineRow.fontFamily
      font.pixelSize: Style.font.caption
    }
  }
}
