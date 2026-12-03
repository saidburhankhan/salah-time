import QtQuick
import qs.Commons
import "CreationLogic.js" as CreationLogic
import "DragLogic.js" as DragLogic
import "GoalLogic.js" as GoalLogic
import "HorizonLogic.js" as HorizonLogic
import "ResourceLogic.js" as ResourceLogic

// The day timeline's rows and drag-to-reorder state. It owns the ListModel
// and rebuilds it from each status report; the panel owns the list view.
Item {
  id: timeline

  required property var host
  required property var list
  property string expandedItemId: ""
  readonly property var model: timelineModel
  property string dragKey: ""
  property var dragSnapshot: []
  property real dragPointerY: 0
  property string dragTitle: ""
  signal expandedItemRemoved()

  ListModel {
    id: timelineModel
    dynamicRoles: true
  }

  function baseRow(type, key, block) {
    return {
      "rowType": type, "rowKey": key, "block": block || "", "itemId": "",
      "title": "", "time": "", "itemState": "", "projectId": "", "projectColor": "transparent", "epicName": "", "plannedMinutes": 0,
      "minutes": 0, "count": 0, "resourceCount": 0, "hasResourceSupport": false,
      "repeat": "none", "timerRunning": false,
      "detailText": "", "goalText": "", "goalTint": "",
      "scheduleText": "", "nextOccurrence": "", "carried": false,
      "current": false, "marked": false, "passed": false, "pending": false
    }
  }

  function blockName(block, fallback) {
    return host.prayerName(block, fallback || block)
  }

  function desiredRows(status) {
    var result = []
    var plan = status && status.planner ? status.planner : null
    var items = plan && plan.items ? plan.items : []
    var prayers = status && status.prayers ? status.prayers : []
    var blocks = ["night", "fajr", "dhuhr", "asr", "maghrib", "isha"]
    var currentBlock = plan ? String(plan.block || "") : ""
    if (currentBlock === "" && status && status.current_block && status.current_block.start)
      currentBlock = String(status.current_block.start.id || "")
    for (var b = 0; b < blocks.length; b++) {
      var block = blocks[b]
      var prayer = null
      for (var p = 0; p < prayers.length; p++)
        if (String(prayers[p].id || "") === block) prayer = prayers[p]
      var header = baseRow("header", "header:" + block, block)
      header.title = blockName(block, prayer ? prayer.name : block)
      header.time = block === "night"
        ? String((plan && (plan.night_start || plan.sleep_time))
            || status.night_start || status.sleep_time || "")
        : String(prayer ? prayer.time || "" : "")
      header.current = currentBlock === block
      header.marked = block !== "night" && host.isPrayerMarked(block)
      header.passed = prayer ? prayer.passed === true : false
      result.push(header)

      // The core returns rows ordered by block then position; grouping a
      // block's rows is row assembly, not a re-sort.
      for (var i = 0; i < items.length; i++) {
        var source = items[i]
        if (String(source.block || "") !== block) continue
        var item = baseRow("item", "item:" + String(source.id), block)
        item.itemId = String(source.id || "")
        item.title = String(source.title || "")
        item.itemState = source.done === true ? "done" : "open"
        item.projectId = source.project ? String(source.project.id || "") : ""
        item.projectColor = source.project ? String(source.project.color || "transparent") : "transparent"
        item.epicName = CreationLogic.epicName(host.epics, String(source.epic_id || ""))
        item.plannedMinutes = Number(source.planned_minutes) || 0
        item.minutes = Number(source.actual_minutes) || 0
        item.hasResourceSupport = !!source.resources
        item.resourceCount = ResourceLogic.resourceCount(source.resources)
        item.repeat = String(source.repeat || "none")
        item.timerRunning = status.running !== null && status.running !== undefined
          && String(status.running.item_id || "") === item.itemId
        item.detailText = String(source.detail_text || "")
        var routineGoal = HorizonLogic.routineGoal(status.goals, item.itemId, {
          tiers: host.tr.t("goal.routineTiers"), atMost: host.tr.t("goal.routineAtMost") })
        item.goalText = routineGoal ? routineGoal.text : ""
        item.goalTint = routineGoal ? GoalLogic.stateTint(routineGoal.state) : ""
        item.scheduleText = String(source.schedule_text || "")
        item.nextOccurrence = source.next_occurrence ? String(source.next_occurrence) : ""
        item.carried = source.carried === true
        result.push(item)
      }
      var add = baseRow("add", "add:" + block, block)
      add.title = host.tr.t("panel.addTo").arg(header.title)
      result.push(add)
      if (block === "fajr" && host.boundary("sunrise")) {
        var sunrise = baseRow("marker", "marker:sunrise", block)
        sunrise.title = host.tr.t("boundary.sunrise")
        sunrise.time = String(host.boundary("sunrise").time || "")
        result.push(sunrise)
      }
    }
    var sleep = baseRow("marker", "marker:sleep", "isha")
    sleep.title = host.tr.t("boundary.sleep")
    var sleepBoundary = host.boundary("sleep")
    sleep.time = String(sleepBoundary ? sleepBoundary.time || "" : status.sleep_time || "")
    result.push(sleep)
    return result
  }

  function indexOfKey(key) {
    for (var i = 0; i < timelineModel.count; i++)
      if (timelineModel.get(i).rowKey === key) return i
    return -1
  }

  function syncTimeline(status) {
    var desired = desiredRows(status)
    var desiredKeys = ({})
    for (var k = 0; k < desired.length; k++) desiredKeys[desired[k].rowKey] = true
    if (dragKey !== "") {
      // Keep the local drag order unless the latest plan removes a task.
      if (!dragSnapshot.some(key => key.indexOf("item:") === 0 && !desiredKeys[key])) return
      dragKey = ""
      dragSnapshot = []
    }
    for (var extra = timelineModel.count - 1; extra >= 0; extra--) {
      var key = timelineModel.get(extra).rowKey
      if (!desiredKeys[key] && String(key).indexOf("pending:") !== 0)
        timelineModel.remove(extra)
    }
    for (var i = 0; i < desired.length; i++) {
      var found = indexOfKey(desired[i].rowKey)
      if (found < 0) timelineModel.insert(i, desired[i])
      else {
        if (found !== i) timelineModel.move(found, i, 1)
        var row = desired[i]
        for (var role in row)
          if (timelineModel.get(i)[role] !== row[role]) timelineModel.setProperty(i, role, row[role])
      }
    }
    reapplyPending()
    if (expandedItemId !== "" && indexOfKey("item:" + expandedItemId) < 0)
      expandedItemRemoved()
  }

  function setRowPending(key, value) {
    var index = indexOfKey(key)
    if (index >= 0) timelineModel.setProperty(index, "pending", value)
  }

  function reapplyPending() {
    for (var opId in host.pendingOps) {
      var pending = host.pendingOps[opId]
      if (!pending) continue
      if (pending.rowKey) setRowPending(pending.rowKey, true)
      if (pending.tempKey) {
        var temp = indexOfKey(pending.tempKey)
        if (temp >= 0) {
          var block = timelineModel.get(temp).block
          var addIndex = indexOfKey("add:" + block)
          if (addIndex >= 0) {
            var target = temp < addIndex ? addIndex - 1 : addIndex
            if (temp !== target) timelineModel.move(temp, target, 1)
          }
        }
      }
    }
  }

  function removeItem(key) {
    var index = indexOfKey(key)
    if (index < 0) index = indexOfKey("item:" + key)
    if (index >= 0) timelineModel.remove(index)
  }


  function addPendingItem(title, requestedBlock, key) {
    var block = String(requestedBlock || "")
    if (block === "" && host.planner) {
      var planning = host.planner.planning_block
      block = String(planning && planning.start || host.planner.block || "")
    }
    var addIndex = indexOfKey("add:" + block)
    if (addIndex < 0) return
    var pending = baseRow("item", key || ("pending:" + Date.now()), block)
    pending.title = title
    pending.itemId = pending.rowKey
    pending.pending = true
    timelineModel.insert(addIndex, pending)
  }

  function timelineRows() {
    var rows = []
    for (var i = 0; i < timelineModel.count; i++) rows.push(timelineModel.get(i))
    return rows
  }

  function beginDrag(key, title, pointerY) {
    if (dragKey !== "" || key.indexOf("item:") !== 0) return
    dragSnapshot = []
    for (var i = 0; i < timelineModel.count; i++) dragSnapshot.push(timelineModel.get(i).rowKey)
    dragKey = key
    dragTitle = title
    dragPointerY = pointerY
    list.forceActiveFocus()
  }

  function moveDrag(pointerY) {
    if (dragKey === "") return
    var height = list.contentHeight
    var outside = pointerY < 0 ? "above" : (pointerY >= height ? "below" : "")
    dragPointerY = Math.max(0, Math.min(height, pointerY))
    var from = indexOfKey(dragKey)
    if (from < 0) return
    var hit = -1
    var afterHit = false
    if (outside === "") {
      hit = list.indexAt(Style.space(10), dragPointerY)
      if (hit < 0) outside = dragPointerY <= 0 ? "above" : "below"
    }
    if (hit >= 0) {
      var delegate = list.itemAtIndex(hit)
      afterHit = delegate ? dragPointerY > delegate.y + delegate.height / 2 : false
    }
    var target = DragLogic.targetIndex(timelineRows(), dragKey, hit, afterHit, outside)
    if (target >= 0 && target !== from && target < timelineModel.count)
      timelineModel.move(from, target, 1)
  }

  function restoreDragOrder() {
    for (var i = 0; i < dragSnapshot.length; i++) {
      var found = indexOfKey(dragSnapshot[i])
      if (found >= 0 && found !== i) timelineModel.move(found, i, 1)
    }
  }

  // Rebuild the visual order from the latest server rows. Every drop,
  // cancel, and failed move ends here so the list can never stay in a
  // position the server would not accept.
  function restoreServerOrder() {
    if (host.report) syncTimeline(host.report)
    else restoreDragOrder()
  }

  function cancelDrag() {
    if (dragKey === "") return
    dragKey = ""
    dragSnapshot = []
    restoreServerOrder()
  }

  function finishDrag(inside) {
    if (dragKey === "") return
    if (!inside) {
      cancelDrag()
      return
    }
    var key = dragKey
    var from = indexOfKey(key)
    var id = from >= 0 ? String(timelineModel.get(from).itemId || "") : ""
    var target = DragLogic.destination(timelineRows(), key)
    dragKey = ""
    dragSnapshot = []
    // Invalid final positions cancel: never send a move and never leave
    // the row where the drag happened to stop.
    if (id === "" || !target || target.valid !== true || target.block === "") {
      restoreServerOrder()
      return
    }
    // Show the authoritative server order while the move is in flight;
    // the response (or changed notification) rebuilds it again.
    restoreServerOrder()
    var opId = host.beginOp("move", "item:" + id)
    setRowPending("item:" + id, true)
    host.resourceClient.moveItem(opId, id, target.block, target.index,
      String(target.after_id || ""), String(target.before_id || ""))
  }
}
