import QtQuick
import "SessionLogic.js" as SessionLogic

// The widget's daemon client: the transport plus one method per request the
// widget makes. Every mutation takes a caller-made op id (see newOpId()).
SalahTransport {
  id: client

  function addItem(opId, title, block) {
    if (client.socketActive) {
      var params = { "quick_text": String(title || "") }
      if (String(block || "") !== "") params.block = String(block)
      client.sendMutation(opId, "add", "item.add", params)
      return
    }
    var command = ["salah", "item", "add", "--json", "--quick"]
    if (String(block || "") !== "") command = command.concat(["--block", String(block)])
    command.push("--")
    command.push(String(title || ""))
    client.fallback(opId, "add", command)
  }

  function valueArgs(values) {
    var args = []
    for (var key in values || {})
      args = args.concat(["--value", String(key) + "=" + String(Number(values[key]))])
    return args
  }

  function logSession(opId, itemId, projectId, minutes, values, note, block, epicId) {
    var params = SessionLogic.logParams(itemId, projectId, minutes, values, note, block, epicId)
    client.rpcMutation(opId, "session.log", params, "logSession")
  }

  function startSession(opId, itemId, projectId) {
    if (client.socketActive) {
      var params = {}
      if (String(itemId || "") !== "") params.item_id = String(itemId)
      if (String(projectId || "") !== "") params.project_id = String(projectId)
      client.sendMutation(opId, "startSession", "session.start", params)
      return
    }
    var command = ["salah", "session", "start", "--json"]
    if (String(itemId || "") !== "") command = command.concat(["--item", String(itemId)])
    else if (String(projectId || "") !== "") command = command.concat(["--project", String(projectId)])
    client.fallback(opId, "startSession", command)
  }

  function stopSession(opId, params) {
    if (client.socketActive) {
      client.sendMutation(opId, "stopSession", "session.stop", params)
      return
    }
    var command = ["salah", "session", "stop", "--json"]
    if (params.id) command.push("--id", params.id)
    if (params.done) command.push("--done")
    if (params.minutes !== undefined) command.push("--minutes", String(params.minutes))
    command = command.concat(client.valueArgs(params.values))
    if (params.note) command.push("--note=" + params.note)
    client.fallback(opId, "stopSession", command)
  }

  function rpcInput(method, params) {
    var hello = { "jsonrpc": "2.0", "id": 1, "method": "hello",
      "params": { "protocol": [1], "client": "salah-widget", "actor": "widget" } }
    var request = { "jsonrpc": "2.0", "id": 2, "method": method, "params": params }
    return JSON.stringify(hello) + "\n" + JSON.stringify(request) + "\n"
  }

  function rpcMutation(opId, method, params, kind) {
    if (client.socketActive) {
      client.sendMutation(opId, kind || method, method, params)
      return
    }
    params.op_id = opId
    client.fallback(opId, kind || method, ["salah", "rpc"], client.rpcInput(method, params))
  }

  function removeSession(opId, kind, sessionId) {
    if (client.socketActive) {
      client.sendMutation(opId, kind, "session.remove", { "id": String(sessionId) })
      return
    }
    client.fallback(opId, kind, ["salah", "session", "remove", "--json", String(sessionId)])
  }

  function editSessionMinutes(opId, sessionId, minutes) {
    if (client.socketActive) {
      client.sendMutation(opId, "editSession", "session.edit",
        { "id": String(sessionId), "minutes": Number(minutes) })
      return
    }
    client.fallback(opId, "editSession", ["salah", "session", "edit", "--json",
      "--minutes", String(Number(minutes)), String(sessionId)])
  }

  function moveItem(opId, itemId, block, index, afterId, beforeId) {
    if (client.socketActive) {
      var params = { "id": String(itemId), "block": String(block) }
      // A row already exposes its neighbours, so RPC sends a stable anchor
      // rather than a numeric index that may have gone stale.
      if (String(afterId || "") !== "") params.after_id = String(afterId)
      else if (String(beforeId || "") !== "") params.before_id = String(beforeId)
      else params.index = Number(index) || 0
      client.sendMutation(opId, "move", "item.move", params)
      return
    }
    client.fallback(opId, "move", ["salah", "item", "move", "--json", String(itemId),
      "--block", String(block), "--index", String(Number(index) || 0)])
  }

  function editItem(opId, itemId, title) {
    if (client.socketActive) {
      client.sendMutation(opId, "edit", "item.edit",
        { "id": String(itemId), "title": String(title) })
      return
    }
    client.fallback(opId, "edit",
      ["salah", "item", "edit", "--json", String(itemId), "--title=" + String(title)])
  }

  function removeItem(opId, itemId) {
    if (client.socketActive) {
      client.sendMutation(opId, "remove", "item.remove", { "id": String(itemId) })
      return
    }
    client.fallback(opId, "remove", ["salah", "item", "remove", "--json", String(itemId)])
  }

  function markPrayer(opId, prayer, marked) {
    if (client.socketActive) {
      client.sendMutation(opId, "prayer", marked ? "prayer.mark" : "prayer.unmark",
        { "prayer": String(prayer) })
      return
    }
    client.fallback(opId, "prayer", ["salah", "prayer", marked ? "mark" : "unmark",
      "--json", String(prayer)])
  }

  function read(method, params, meta) {
    if (client.socketActive && client.request(method, params, meta) >= 0) return
    client.fallback("", "", ["salah", "rpc"], client.rpcInput(method, params), meta)
  }

  function parseItem(text) {
    client.read("item.parse", { "text": text }, { "type": "parse", "text": text })
  }

  function loadProjects() {
    client.read("projects.list", { "archived": false }, { "type": "projects" })
  }

  function loadTags() {
    client.read("tags.list", {}, { "type": "tags" })
  }

  function loadEpics() {
    client.read("epics.list", {}, { "type": "epics" })
  }

  function loadMetrics() {
    if (client.socketActive)
      client.request("metrics.list", { "archived": false }, { "type": "metrics" })
  }

  function loadItemResources(itemId, requestId) {
    client.read("resources.list", { "item_id": itemId }, { "type": "resources", "requestId": requestId })
  }

  function loadReview(week, requestId) {
    client.read("review.get", { "week": week }, { "type": "review", "requestId": requestId })
  }
}
