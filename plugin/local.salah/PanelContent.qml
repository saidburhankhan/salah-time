import QtQuick
import qs.Commons
import qs.Ui

// The open panel: key handling, the scrolling day column and the timeline
// controller. Everything it needs from the widget comes through `host`.
PanelKeyCatcher {
  id: keyCatcher

  required property var host
  required property var shell
  property alias quickField: quickAdd.quickField
  property alias sessionEditor: sessionEditor
  readonly property var timelineModel: timeline.model
  readonly property var timelineList: flatTimeline.list
  property alias dragKey: timeline.dragKey
  property alias dragPointerY: timeline.dragPointerY
  property alias dragTitle: timeline.dragTitle
  property string editingKey: ""
  property string expandedItemId: ""
  property bool returnHandled: false
  property string occurrenceHint: ""
  anchors.fill: parent
  readonly property real maxContentHeight: Math.max(Style.space(240), shell.availableCardHeight - shell.padding * 2)
  implicitHeight: Math.min(dayColumn.implicitHeight, maxContentHeight)
  blocked: quickAdd.textFocus || editingKey !== "" || sessionEditor.textFocus
    || host.focusedNoteField !== null && host.focusedNoteField.textFocus
  function revealSessionEditor() {
    if (host.sessionPanelMode === "pause")
      dayScroll.contentY = Math.max(0, Math.min(sessionEditor.y, dayScroll.contentHeight - dayScroll.height))
  }
  function revealQuickField() {
    quickAdd.blockChoice = ""
    quickAdd.whenChoice = ""
    if (quickAdd.y < dayScroll.contentY || quickAdd.y + quickField.height > dayScroll.contentY + dayScroll.height)
      dayScroll.contentY = Math.min(quickAdd.y, Math.max(0, dayScroll.contentHeight - dayScroll.height))
  }
  readonly property string currentBlock: host.planner ? host.planner.block : ""
  onCurrentBlockChanged: if (quickAdd && quickAdd.expanded) Qt.callLater(keyCatcher.revealCreationBlock)

  // While composing, the timeline has its own viewport directly below
  // the sheet. Keep the active block in view even late in a busy day.
  function revealCreationBlock() {
    if (!quickAdd.expanded) {
      timelineList.positionViewAtBeginning()
      return
    }
    dayColumn.forceLayout()
    var index = indexOfKey("header:" + currentBlock)
    if (index >= 0) timelineList.positionViewAtIndex(index, ListView.Beginning)
    var bottom = flatTimeline.y + Math.min(flatTimeline.height, Style.space(96))
    dayScroll.contentY = Math.min(quickAdd.y, Math.max(0, dayScroll.contentHeight - dayScroll.height),
      Math.max(dayScroll.contentY, bottom - dayScroll.height))
  }
  function collapseExpanded() {
    if (host.noteSource.indexOf("row:") === 0 || host.noteSource.indexOf("resource:") === 0)
      host.closeNote()
    expandedItemId = ""
    editingKey = ""
  }

  function toggleExpanded(id) {
    if (!leaveRowNote()) return
    expandedItemId = expandedItemId === id ? "" : id
    editingKey = ""
  }

  function leaveRowNote() {
    var source = host.noteSource
    return source.indexOf("row:") !== 0 && source.indexOf("resource:") !== 0 || host.leaveNote()
  }

  function expandedRow() {
    return expandedItemId ? timelineList.itemAtIndex(indexOfKey("item:" + expandedItemId)) : null
  }

  onCloseRequested: {
    if (host.noteSource !== "") host.closeNote()
    else if (dragKey !== "") cancelDrag()
    else if (host.sessionPanelMode !== "") sessionEditor.cancel()
    else {
      var row = expandedRow()
      if (row && row.cancelForm()) return
      if (quickAdd.expanded) quickAdd.cancelLayer()
      else if (expandedItemId !== "") collapseExpanded()
      else host.close()
    }
  }
  onReturnRequested: {
    returnHandled = true
    if (host.noteSource !== "") host.saveNote()
    else if (host.sessionPanelMode !== "") sessionEditor.save(false)
    else {
      var row = expandedRow()
      if (row && row.saveForm()) return
      if (quickAdd.expanded) quickAdd.saveLayer()
      else returnHandled = false
    }
  }
  onTabRequested: function(direction) {
    if (host.bar && typeof host.bar.switchPanelFrom === "function")
      host.bar.switchPanelFrom(host, direction)
  }
  onActivateRequested: {
    if (returnHandled) {
      returnHandled = false
      return
    }
    var row = timelineModel.get(timelineList.currentIndex)
    if (row && row.rowType === "item" && !row.pending) toggleExpanded(row.itemId)
    else host.refresh()
  }

  function indexOfKey(key) { return timeline.indexOfKey(key) }
  function syncTimeline(status) { timeline.syncTimeline(status) }
  function setRowPending(key, value) { timeline.setRowPending(key, value) }
  function removeItem(key) { timeline.removeItem(key) }
  function addPendingItem(title, requestedBlock, key) { timeline.addPendingItem(title, requestedBlock, key) }
  function beginDrag(key, title, pointerY) { timeline.beginDrag(key, title, pointerY) }
  function moveDrag(pointerY) { timeline.moveDrag(pointerY) }
  function cancelDrag() { timeline.cancelDrag() }
  function finishDrag(inside) { timeline.finishDrag(inside) }

  function weekdayName(index) {
    var keys = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"]
    return host.tr.t("weekday." + keys[index])
  }

  function showNextOccurrence(item) {
    var next = item ? String(item.next_occurrence || "") : ""
    var today = host.planner ? String(host.planner.day || "") : ""
    if (next === "" || today === "" || next <= today) return
    var parts = next.split("-")
    if (parts.length !== 3) return
    var date = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]))
    occurrenceHint = host.tr.t("panel.nextOccurrence")
      .arg(String(item.title || "")).arg(weekdayName(date.getDay()))
    occurrenceHintTimer.restart()
  }

  TimelineController {
    id: timeline
    host: keyCatcher.host
    list: flatTimeline.list
    expandedItemId: keyCatcher.expandedItemId
    onExpandedItemRemoved: keyCatcher.collapseExpanded()
  }

  Timer {
    interval: 16
    repeat: true
    running: keyCatcher.dragKey !== ""
    onTriggered: {
      var edge = Style.space(40)
      var scroll = quickAdd.expanded ? timelineList : dayScroll
      var viewportY = keyCatcher.dragPointerY - scroll.contentY
      if (!quickAdd.expanded) viewportY += flatTimeline.y
      var delta = 0
      if (viewportY < edge) delta = -Math.min(Style.space(8), edge - viewportY)
      else if (viewportY > scroll.height - edge)
        delta = Math.min(Style.space(8), viewportY - (scroll.height - edge))
      var nextY = Math.max(0, Math.min(scroll.contentHeight - scroll.height, scroll.contentY + delta))
      var applied = nextY - scroll.contentY
      if (applied !== 0) {
        scroll.contentY = nextY
        keyCatcher.moveDrag(keyCatcher.dragPointerY + applied)
      }
    }
  }

  Timer {
    id: occurrenceHintTimer
    interval: 5000
    onTriggered: keyCatcher.occurrenceHint = ""
  }

  Component.onCompleted: if (host.report) syncTimeline(host.report)

  Connections {
    target: host
    function onEpicsChanged() { if (host.report) keyCatcher.syncTimeline(host.report) }
  }

  Flickable {
    id: dayScroll
    anchors.fill: parent
    contentWidth: width
    contentHeight: dayColumn.implicitHeight
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    interactive: contentHeight > height

    Column {
      id: dayColumn
      width: dayScroll.width
      spacing: Style.space(10)

      // Brand motto, centred.
      Text {
        objectName: "salahBrandMotto"
        anchors.horizontalCenter: parent.horizontalCenter
        textFormat: Text.PlainText
        text: "فصبر جميل"
        color: keyCatcher.host.mutedForeground
        font.pixelSize: Style.font.body
      }

      DueReminders {
        width: parent.width
        host: keyCatcher.host
        fontFamily: keyCatcher.host.bar ? keyCatcher.host.bar.fontFamily : Style.font.family
      }

      PanelNextPrayer {
        width: parent.width
        host: keyCatcher.host
      }

      HorizonLine {
        width: parent.width
        host: keyCatcher.host
      }

      GoalChips {
        id: goalChips
        host: keyCatcher.host
      }

      RunningCard {
        id: runningCard
        width: parent.width
        visible: keyCatcher.host.runningTimer !== null
        host: keyCatcher.host
      }

      SessionPanel {
        id: sessionEditor
        visible: keyCatcher.host.sessionPanelMode !== ""
        mode: keyCatcher.host.sessionPanelMode
        doneItem: keyCatcher.host.doneItem
        pauseTitle: keyCatcher.host.runningTitle
        pauseSession: keyCatcher.host.runningTimer && keyCatcher.host.runningTimer.id === keyCatcher.host.pauseId ? keyCatcher.host.runningTimer : null
        pauseMetrics: keyCatcher.host.runningItem && keyCatcher.host.runningItem.metrics ? keyCatcher.host.runningItem.metrics
          : (keyCatcher.host.report && keyCatcher.host.report.prompt || [])
        elapsed: keyCatcher.host.workedMinutes
        items: keyCatcher.host.planner && keyCatcher.host.planner.items ? keyCatcher.host.planner.items : []
        projects: keyCatcher.host.projects
        epics: keyCatcher.host.epics
        metricCatalogue: keyCatcher.host.metricCatalogue
        busy: keyCatcher.host.sessionPanelOp !== ""
        errorText: keyCatcher.host.sessionPanelError
        strings: keyCatcher.host.tr
        fontFamily: keyCatcher.host.bar ? keyCatcher.host.bar.fontFamily : Style.font.family
        foreground: keyCatcher.host.foreground
        mutedForeground: keyCatcher.host.mutedForeground
        onDoneRequested: function(item, values, note) { keyCatcher.host.tickDone(item, values, note) }
        onPauseRequested: function(params) { keyCatcher.host.savePause(params) }
        onLogRequested: function(target, minutes, values, note, epicId) {
          keyCatcher.host.logTime(target, minutes, values, note, epicId)
        }
        onCancelRequested: keyCatcher.host.closeSessionPanel()
        onOpenAppRequested: keyCatcher.host.openApp()
      }

      QuickAdd {
        id: quickAdd
        transport: keyCatcher.host.resourceClient
        onExpandedChanged: Qt.callLater(keyCatcher.revealCreationBlock)
        onHeightChanged: if (expanded) Qt.callLater(keyCatcher.revealCreationBlock)
        strings: keyCatcher.host.tr
        host: keyCatcher.host
        fontFamily: keyCatcher.host.bar ? keyCatcher.host.bar.fontFamily : Style.font.family
        foreground: keyCatcher.host.foreground
        mutedForeground: keyCatcher.host.mutedForeground
        occurrenceHint: keyCatcher.occurrenceHint
        actionError: keyCatcher.host.actionError
      }

      Button {
        visible: keyCatcher.host.sessionPanelMode !== "log"
        height: Style.space(26)
        text: keyCatcher.host.tr.t("panel.log")
        foreground: keyCatcher.host.foreground
        fontFamily: keyCatcher.host.bar ? keyCatcher.host.bar.fontFamily : Style.font.family
        fontSize: Style.font.bodySmall
        horizontalPadding: Style.space(8)
        verticalPadding: 0
        bordered: true
        onClicked: keyCatcher.host.openLogPanel("")
      }

      PanelSeparator {
        visible: keyCatcher.host.report !== null
        foreground: keyCatcher.host.foreground
      }

      TimelineView {
        id: flatTimeline
        visible: keyCatcher.host.report !== null
        width: parent.width
        host: keyCatcher.host
        controller: keyCatcher
        composing: quickAdd.expanded
        limit: keyCatcher.maxContentHeight - (y - quickAdd.y)
      }

      Text {
        visible: keyCatcher.host.report && keyCatcher.host.report.planner_error
        width: parent.width
        textFormat: Text.PlainText
        text: keyCatcher.host.tr.t("panel.plannerUnavailable")
        color: keyCatcher.host.mutedForeground
        font.family: keyCatcher.host.bar ? keyCatcher.host.bar.fontFamily : Style.font.family
        font.pixelSize: Style.font.caption
        wrapMode: Text.WordWrap
      }

      PanelNoData {
        visible: keyCatcher.host.report === null
        width: parent.width
        host: keyCatcher.host
      }

      PanelSeparator {
        foreground: keyCatcher.host.foreground
      }

      Text {
        visible: keyCatcher.host.locationWarning !== ""
          || (keyCatcher.host.officialWarning !== "" && keyCatcher.host.report && keyCatcher.host.report.source !== "official")
        width: parent.width
        textFormat: Text.PlainText
        text: keyCatcher.host.locationWarning !== ""
          ? keyCatcher.host.tr.t("panel.usingSavedLocation").arg(keyCatcher.host.locationWarning)
          : keyCatcher.host.tr.t("panel.usingCalculatedTimes").arg(keyCatcher.host.officialWarning)
        color: keyCatcher.host.mutedForeground
        font.family: keyCatcher.host.bar ? keyCatcher.host.bar.fontFamily : Style.font.family
        font.pixelSize: Style.font.caption
        wrapMode: Text.WrapAnywhere
        maximumLineCount: 2
        elide: Text.ElideRight
      }

      PanelLocationRow {
        visible: keyCatcher.host.report !== null
        width: parent.width
        host: keyCatcher.host
      }
    }
  }
}
