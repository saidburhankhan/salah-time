import QtQuick
import "CreationLogic.js" as CreationLogic
import "SessionLogic.js" as SessionLogic

// The widget's mutations: pending ops, per-row errors, and what each daemon
// success or failure does to the panel.
QtObject {
  required property var host

  property string quickAddBlock: ""
  property var pendingOps: ({})
  property var pendingReminders: ({})
  property string reminderError: ""
  property string actionError: ""
  property string rowErrorKey: ""
  property string rowErrorText: ""

  function beginOp(kind, rowKey, tempKey, retryId) {
    actionError = ""
    if (rowErrorKey === String(rowKey || "")) {
      rowErrorKey = ""
      rowErrorText = ""
    }
    var opId = retryId || host.resourceClient.newOpId()
    var entry = { "kind": String(kind || ""), "rowKey": String(rowKey || "") }
    if (tempKey) entry.tempKey = String(tempKey)
    pendingOps[opId] = entry
    return opId
  }

  function clearPending(opId) {
    var pending = pendingOps[opId]
    if (!pending) return
    delete pendingOps[opId]
    if (pending.reminderId) {
      var remaining = Object.assign({}, pendingReminders)
      delete remaining[pending.reminderId]
      pendingReminders = remaining
    }
    var content = host.panelContent
    if (content && pending.rowKey) content.setRowPending(pending.rowKey, false)
    if (content && pending.tempKey) content.removeItem(pending.tempKey)
  }

  function completeReminder(id, itemId, version) {
    if (!id || pendingReminders[id]) return
    if (!itemId) reminderError = ""
    var opId = beginOp("resource.edit", itemId ? "item:" + itemId : "")
    pendingOps[opId].reminderId = id
    var next = Object.assign({}, pendingReminders)
    next[id] = true
    pendingReminders = next
    var params = { "id": id, "done": true }
    if (version) params.expected_version = version
    host.resourceClient.rpcMutation(opId, "resource.edit", params)
  }

  function addResource(opId, params) {
    beginOp("resource.add", "item:" + params.item_id, "", opId)
    host.resourceClient.rpcMutation(opId, "resource.add", params)
  }

  function addItem(title) {
    var text = String(title || "").trim()
    if (text === "") return
    var content = host.panelContent
    var opId = beginOp("add", "")
    var tempKey = "pending:" + opId
    pendingOps[opId].rowKey = tempKey
    pendingOps[opId].tempKey = tempKey
    if (content) content.addPendingItem(text, quickAddBlock, tempKey)
    host.resourceClient.addItem(opId, text, quickAddBlock)
  }

  function presetQuickAdd(block) {
    if (!host.leaveNote()) return
    quickAddBlock = String(block || "")
    var content = host.panelContent
    if (content && content.quickField) {
      content.revealQuickField()
      content.quickField.forceActiveFocus()
      content.quickField.cursorPosition = content.quickField.text.length
    }
  }

  function clearQuickAddPreset() {
    quickAddBlock = ""
  }

  function togglePrayer(prayer) {
    var id = String(prayer.id)
    var marked = !host.isPrayerMarked(id)
    var opId = beginOp("prayer", "header:" + id)
    host.resourceClient.markPrayer(opId, id, marked)
  }

  // Done box (plan.md, user decisions): an item with a tick is unticked
  // (its tick sessions removed, timed sessions kept); otherwise the done
  // panel opens to tick it with optional metrics.
  function toggleItem(row) {
    var rowKey = "item:" + String(row.id)
    var item = host.plannerItem(row.id)
    var decision = SessionLogic.doneAction(item)
    if (decision.action === "untick") {
      for (var i = 0; i < decision.ids.length; i++)
        host.resourceClient.removeSession(beginOp("untick", rowKey), "untick", decision.ids[i])
    } else if (item) {
      host.openDonePanel(item)
    }
  }

  function toggleTimer(row) {
    if (host.runningTimer && String(host.runningTimer.item_id || "") === String(row.id)) {
      host.pauseRunning()
      return
    }
    var opId = beginOp("startSession", "item:" + String(row.id))
    host.resourceClient.startSession(opId, String(row.id), "")
  }

  function bump(delta, fromBar) {
    if (!host.canAnnotateTimer) return
    var opId = beginOp("bump", "")
    pendingOps[opId].pulse = fromBar
    host.resourceClient.rpcMutation(opId, "session.bump", {
      "id": host.runningTimer.id, "metric_id": "distractions", "delta": delta
    })
  }

  function removeSession(row, sessionId) {
    var opId = beginOp("removeSession", "item:" + String(row.id))
    host.resourceClient.removeSession(opId, "removeSession", sessionId)
  }

  function editSessionMinutes(row, sessionId, minutes) {
    var opId = beginOp("editSession", "item:" + String(row.id))
    host.resourceClient.editSessionMinutes(opId, sessionId, minutes)
  }

  function editItem(row, title) {
    var text = String(title || "").trim()
    if (text === "" || text === String(row.title || "")) return
    var opId = beginOp("edit", "item:" + String(row.id))
    host.resourceClient.editItem(opId, String(row.id), text)
  }

  function removeItem(row) {
    var opId = beginOp("remove", "item:" + String(row.id))
    host.resourceClient.removeItem(opId, String(row.id))
  }

  function handleMutationSuccess(opId, kind, result) {
    var reminderId = pendingOps[opId] && pendingOps[opId].reminderId
    if (reminderId)
      host.dueReminders = host.dueReminders.filter(function(row) { return row.id !== reminderId })
    if (pendingOps[opId] && pendingOps[opId].pulse) host.pulseBump()
    if (opId === host.noteOp) {
      host.noteOp = ""
      host.closeNote()
    }
    if (opId === host.sessionPanelOp) host.closeSessionPanel()
    if (kind === "add") {
      var item = CreationLogic.addedItem(result)
      var target = host.panelContent
      if (target && item) target.showNextOccurrence(item)
    }
    clearPending(opId)
    host.resourceClient.refreshStatus()
  }

  // Daemon errors are shown where the action was taken: inside the session
  // panel, inside an expanded row, or under the quick-add field.
  function handleMutationFailure(opId, kind, message, data) {
    var pending = pendingOps[opId] || {}
    clearPending(opId)
    var detail = String(message || "").trim().replace(/[\r\n]+/g, " ")
    detail = detail === "" ? host.tr.t("panel.commandFailed") : detail.slice(0, 240)
    var content = host.panelContent
    if (pending.reminderId && !pending.rowKey) {
      reminderError = detail
    } else if (opId === host.noteOp) {
      host.noteOp = ""
      host.noteError = detail
    } else if (opId === host.sessionPanelOp) {
      host.sessionPanelOp = ""
      host.sessionPanelError = detail
    } else if (pending.rowKey && content
        && "item:" + content.expandedItemId === pending.rowKey) {
      rowErrorKey = pending.rowKey
      rowErrorText = detail
    } else if (kind !== "creationResource") {
      actionError = detail
    }
    host.resourceClient.refreshStatus()
  }
}
