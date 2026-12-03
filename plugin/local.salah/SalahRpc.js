.pragma library

// Routing of one JSON-RPC line from the daemon socket to the client's signals
// and handlers. `client` is the SalahTransport that received it.

function handleLine(client, line) {
  if (!client.alive) return
  var text = String(line || "").trim()
  if (text === "") return
  var message
  try {
    message = JSON.parse(text)
  } catch (error) {
    return
  }
  if (!message || typeof message !== "object") return
  var method = String(message.method || "")
  if (method === "changed") {
    client.handleChanged(message.params || {})
    return
  }
  if (method === "clock.boundary") {
    // The core pushes the authoritative boundary; refetch its status
    // projection instead of running a local boundary timer.
    if (client.statusInFlight) client.pendingClockRefresh = true
    else client.refreshStatus()
    return
  }
  if (message.id === undefined || message.id === null) return
  var meta = client.requests[message.id]
  if (!meta) return
  delete client.requests[message.id]

  if (message.error) {
    var detail = errorDetail(message.error)
    if (meta.type === "status") client.handleStatusFailure(meta, detail)
    else if (meta.type === "parse") client.itemParsed(meta.text, null, detail)
    else if (meta.type === "resources") client.resourcesLoaded(meta.requestId, null, detail)
    else if (meta.type === "review") client.reviewLoaded(meta.requestId, null)
    else if (meta.type === "projects" || meta.type === "metrics" || meta.type === "epics" || meta.type === "tags") {
      // The planner still works without these lists; the panels say so.
    }
    else if (meta.type === "mutation") {
      delete client.activeOps[meta.opId]
      client.mutationFailed(meta.opId, meta.kind, detail, message.error.data || {})
    } else if (meta.type === "hello" || meta.type === "subscribe") {
      client.markDisconnected(detail)
    }
    return
  }

  var result = message.result
  if (meta.type === "hello") {
    client.handleHello(result)
  } else if (meta.type === "subscribe") {
    client.handleSubscribed(result)
  } else if (meta.type === "status") {
    client.handleStatusResult(meta, result)
  } else if (meta.type === "parse") {
    client.itemParsed(meta.text, result, "")
  } else if (meta.type === "projects") {
    client.projectsLoaded(result || [])
  } else if (meta.type === "tags") {
    client.tagsLoaded(result || [])
  } else if (meta.type === "epics") {
    client.epicsLoaded(result || [])
  } else if (meta.type === "metrics") {
    client.metricsLoaded(result || [])
  } else if (meta.type === "resources") {
    client.resourcesLoaded(meta.requestId, result, "")
  } else if (meta.type === "review") {
    client.reviewLoaded(meta.requestId, result)
  } else if (meta.type === "mutation") {
    delete client.activeOps[meta.opId]
    var revision = Number(result && result.revision) || 0
    client.lastKnownRevision = Math.max(client.lastKnownRevision, revision)
    // The response already carries the canonical rows for this revision.
    client.lastAppliedRevision = Math.max(client.lastAppliedRevision, revision)
    client.lastStatusRevision = Math.max(client.lastStatusRevision, revision)
    client.mutationSucceeded(meta.opId, meta.kind, result)
  }
}

function errorDetail(error) {
  if (!error) return ""
  var data = error.data || {}
  var kind = String(data.kind || "")
  var message = String(error.message || "")
  if (message !== "") return message
  return kind
}
