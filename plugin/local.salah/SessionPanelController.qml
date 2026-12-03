import QtQuick

// The done / pause / log panel: which mode is open and its in-flight op.
QtObject {
  required property var host

  property string sessionPanelMode: ""
  property var doneItem: null
  property string pauseId: ""
  property string sessionPanelOp: ""
  property string sessionPanelError: ""

  function pauseRunning() {
    if (!host.runningTimer || sessionPanelOp !== "" || !host.leaveNote()) return
    if (sessionPanelMode !== "pause" || pauseId !== host.runningTimer.id) {
      pauseId = host.runningTimer.id
      sessionPanelMode = "pause"
      sessionPanelError = ""
      sessionEditorReset("")
      host.refresh()
    }
    var content = host.panelContent
    if (content) Qt.callLater(content.revealSessionEditor)
  }

  function savePause(params) {
    if (sessionPanelOp || !host.runningTimer || params.id !== pauseId || params.id !== host.runningTimer.id) return
    sessionPanelError = ""
    var opId = host.beginOp("stopSession", host.runningTimer.item_id ? "item:" + host.runningTimer.item_id : "")
    sessionPanelOp = opId
    host.resourceClient.stopSession(opId, params)
  }

  function openDonePanel(item) {
    if (sessionPanelOp !== "" || !host.leaveNote()) return
    doneItem = item
    sessionPanelMode = "done"
    sessionPanelOp = ""
    sessionPanelError = ""
    host.resourceClient.loadProjects()
    host.resourceClient.loadEpics()
    host.resourceClient.loadMetrics()
    sessionEditorReset("")
  }

  function openLogPanel(presetKey) {
    if (sessionPanelOp !== "" || !host.leaveNote()) return
    doneItem = null
    sessionPanelMode = "log"
    sessionPanelOp = ""
    sessionPanelError = ""
    host.resourceClient.loadProjects()
    host.resourceClient.loadEpics()
    host.resourceClient.loadMetrics()
    sessionEditorReset(presetKey)
  }

  function closeSessionPanel() {
    sessionPanelMode = ""
    sessionPanelOp = ""
    sessionPanelError = ""
    doneItem = null
    pauseId = ""
  }

  function sessionEditorReset(presetKey) {
    var content = host.panelContent
    if (content && content.sessionEditor) content.sessionEditor.reset(presetKey)
  }

  // A duration-free log ticks the item and stops its matching timer atomically.
  function tickDone(item, values, note) {
    if (!item || sessionPanelOp !== "") return
    sessionPanelError = ""
    var id = String(item.id || "")
    sessionPanelOp = host.beginOp("tick", "item:" + id)
    host.resourceClient.logSession(sessionPanelOp, id, "", null, values, note, item.block)
  }

  function logTime(target, minutes, values, note, epicId) {
    if (!target || sessionPanelOp !== "") return
    sessionPanelError = ""
    var opId = host.beginOp("logSession", target.kind === "item" ? "item:" + String(target.id) : "")
    sessionPanelOp = opId
    if (target.kind === "item") host.resourceClient.logSession(opId, String(target.id), "", minutes, values, note, "")
    else host.resourceClient.logSession(opId, "", String(target.id), minutes, values, note, "", String(epicId || ""))
  }
}
