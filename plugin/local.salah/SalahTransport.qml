import QtQuick
import Quickshell
import Quickshell.Io
import "SalahRpc.js" as SalahRpc
import "TransportLogic.js" as TransportLogic

// Transport for the widget: JSON-RPC 2.0 over the daemon's NDJSON Unix
// socket, with the `salah` CLI as a fallback when the daemon is unavailable.
//
// The socket path is the protocol-mandated `$XDG_RUNTIME_DIR/salah/salah.sock`.
// Requests are correlated by JSON-RPC id; every mutation gets a fresh op_id
// from `newOpId()` so a retry can reuse it safely. The CLI fallback keeps the
// widget usable without a running daemon and is retried on a backoff timer.
//
// The one Socket below is a direct, static child: it is never created in a
// Loader/Repeater/Component and never destroyed to reconnect. Mutating
// `connected`/`path` from inside a Socket signal handler makes Quickshell
// delete the QLocalSocket while QAbstractSocketPrivate::setErrorAndEmit() is
// still on the stack (a shell segfault). All socket reconfiguration therefore
// happens only in attemptConnect(), reached from onCompleted or reconnectTimer.
Item {
  id: client
  visible: false
  width: 0
  height: 0

  signal statusLoaded(var report)
  signal statusFailed(string message)
  signal itemParsed(string text, var draft, string error)
  signal projectsLoaded(var projects)
  signal tagsLoaded(var tags)
  signal metricsLoaded(var metrics)
  signal epicsLoaded(var epics)
  signal resourcesLoaded(string requestId, var resources, string error)
  signal reviewLoaded(int requestId, var review)
  // Entity scopes named by a `changed` notification (items, sessions,
  // projects, tags, metrics, marks), for lists the status does not carry.
  signal entitiesChanged(var scopes)
  signal mutationSucceeded(string opId, string kind, var result)
  signal mutationFailed(string opId, string kind, string message, var data)
  signal transportChanged(bool socketActive)

  readonly property string socketPath: {
    var dir = Quickshell.env("XDG_RUNTIME_DIR")
    if (dir === undefined || dir === null || String(dir) === "") return ""
    return String(dir) + "/salah/salah.sock"
  }
  property bool socketActive: false
  property string serverName: ""
  property int lastKnownRevision: 0
  property int lastStatusRevision: 0
  property int lastAppliedRevision: 0
  property int pendingStatusRevision: 0
  property bool pendingClockRefresh: false
  property bool statusInFlight: false
  property int nextRequestId: 1
  property var requests: ({})
  property var activeOps: ({})
  property bool socketConnecting: false
  property bool handshaking: false
  property bool alive: true
  property int reconnectDelayMs: 500

  function newOpId() {
    function hex(count) {
      var digits = "0123456789abcdef"
      var out = ""
      for (var i = 0; i < count; i++) out += digits.charAt(Math.floor(Math.random() * 16))
      return out
    }
    return hex(8) + "-" + hex(4) + "-4" + hex(3) + "-"
      + "89ab".charAt(Math.floor(Math.random() * 4)) + hex(3) + "-" + hex(12)
  }

  function request(method, params, meta) {
    if (!client.alive || !rpcSocket.connected) return -1
    var id = client.nextRequestId++
    var message = { "jsonrpc": "2.0", "id": id, "method": method }
    if (params !== undefined && params !== null) message.params = params
    client.requests[id] = meta
    rpcSocket.write(JSON.stringify(message) + "\n")
    rpcSocket.flush()
    return id
  }

  // Safe point for every socket mutation. Only onCompleted (after the item is
  // fully built) and reconnectTimer.onTriggered call this, never a Socket
  // signal handler, so closing a stale QLocalSocket cannot delete it while Qt
  // is still emitting from it.
  function attemptConnect() {
    if (!client.alive) return
    if (client.socketActive || client.socketConnecting) return
    if (rpcSocket.connected) rpcSocket.connected = false
    if (!client.socketPath) {
      client.scheduleReconnect()
      return
    }
    if (rpcSocket.path !== client.socketPath) rpcSocket.path = client.socketPath
    client.socketConnecting = true
    rpcSocket.connected = true
  }

  function scheduleReconnect() {
    if (!client.alive) return
    if (client.socketActive || client.socketConnecting) return
    if (reconnectTimer.running) return
    reconnectTimer.interval = client.reconnectDelayMs
    reconnectTimer.restart()
    client.reconnectDelayMs = Math.min(30000, client.reconnectDelayMs * 2)
  }

  function startHandshake() {
    if (!client.alive || !rpcSocket.connected) return
    client.requests = ({})
    client.activeOps = ({})
    client.lastKnownRevision = 0
    client.lastStatusRevision = 0
    client.lastAppliedRevision = 0
    client.pendingStatusRevision = 0
    client.pendingClockRefresh = false
    client.statusInFlight = false
    handshakeTimer.restart()
    if (client.request("hello", { "protocol": [1], "client": "salah-widget", "actor": "widget" },
      { "type": "hello" }) < 0) {
      client.markDisconnected("connection closed")
    }
  }

  // Records a broken connection. Deliberately performs no socket mutation:
  // callers include Socket.onError/onConnectionStateChanged and SplitParser
  // onRead, all of which run inside Qt's QLocalSocket emission. The reconnect
  // Timer does the actual close/reopen on a safe stack.
  function markDisconnected(reason) {
    if (!client.alive) return
    client.socketConnecting = false
    client.handshaking = false
    handshakeTimer.stop()
    var wasActive = client.socketActive
    client.socketActive = false
    client.pendingStatusRevision = 0
    client.pendingClockRefresh = false
    client.statusInFlight = false
    if (wasActive) client.transportChanged(false)
    client.failOutstanding(reason)
    client.scheduleReconnect()
  }

  function failOutstanding(reason) {
    var pending = client.requests
    client.requests = ({})
    client.activeOps = ({})
    var failures = []
    for (var key in pending) {
      var meta = pending[key]
      if (!meta) continue
      if (meta.type === "status") {
        client.statusInFlight = false
        client.lastStatusRevision = 0
        failures.push({ "type": "status", "reason": reason })
      } else if (meta.type === "mutation") {
        failures.push({ "type": "mutation", "opId": meta.opId,
          "kind": meta.kind, "reason": reason })
      } else if (meta.type === "resources") {
        failures.push({ "type": "resources", "requestId": meta.requestId, "reason": reason })
      }
    }
    if (failures.length === 0) return
    // Fail asynchronously: these handlers may call back into the widget, and
    // the disconnect/error path must unwind before anyone can destroy it.
    Qt.callLater(function() {
      if (!client.alive) return
      for (var i = 0; i < failures.length; i++) {
        var failure = failures[i]
        if (failure.type === "status") client.statusFailed(failure.reason)
        else if (failure.type === "resources") client.resourcesLoaded(failure.requestId, null, failure.reason)
        else client.mutationFailed(failure.opId, failure.kind, failure.reason, {})
      }
    })
  }

  function handleConnectionState() {
    if (!client.alive) return
    if (rpcSocket.connected) {
      if (client.socketActive || client.handshaking) return
      client.socketConnecting = false
      client.handshaking = true
      handshakeTimer.restart()
      // A write is safe here; unlike connected/path it does not recreate the
      // underlying QLocalSocket. Defer it anyway to leave the signal first.
      Qt.callLater(client.startHandshake)
      return
    }
    if (client.socketActive || client.socketConnecting || client.handshaking)
      client.markDisconnected("connection closed")
  }

  function handleSocketError(error) {
    // Only record state and arm the Timer. Quickshell's Socket::onSocketError
    // still owns the emitting QLocalSocket; setting `connected` here calls
    // disconnectFromServer() and deleteLater() from inside that emission,
    // which is the reported segfault.
    client.markDisconnected("socket error")
  }

  function handleLine(line) { SalahRpc.handleLine(client, line) }

  function errorDetail(error) { return SalahRpc.errorDetail(error) }

  function handleHello(result) {
    if (!result) {
      client.markDisconnected("invalid hello response")
      return
    }
    if (Number(result.protocol) !== 1) {
      client.markDisconnected("unsupported protocol")
      return
    }
    handshakeTimer.stop()
    client.serverName = String(result.server || "")
    client.lastKnownRevision = Number(result.revision) || 0
    client.request("subscribe", { "topics": ["changes", "clock"] },
      { "type": "subscribe" })
  }

  function handleSubscribed(result) {
    client.socketActive = true
    client.socketConnecting = false
    client.handshaking = false
    client.reconnectDelayMs = 500
    handshakeTimer.stop()
    client.lastKnownRevision = Math.max(client.lastKnownRevision,
      Number(result && result.revision) || 0)
    client.transportChanged(true)
    client.requestStatus(client.lastKnownRevision)
  }

  function requestStatus(revision) {
    if (!client.socketActive) return
    var target = Number(revision)
    if (!isFinite(target) || target < 0) target = client.lastKnownRevision
    if (client.statusInFlight) {
      client.pendingStatusRevision = Math.max(client.pendingStatusRevision, target)
      return
    }
    client.statusInFlight = true
    if (client.request("status.get", {}, { "type": "status", "revision": target }) < 0) {
      client.statusInFlight = false
      client.statusFailed("connection closed")
    }
  }

  function handleStatusResult(meta, report) {
    client.statusInFlight = false
    var metaRevision = Number(meta.revision) || 0
    client.lastStatusRevision = Math.max(client.lastStatusRevision, metaRevision)
    // A mutation response applied after this snapshot was requested is newer
    // than the snapshot; refetch instead of overwriting canonical rows.
    var next = client.takeStatusFollowUp(metaRevision)
    if (metaRevision >= client.lastAppliedRevision) client.statusLoaded(report)
    if (next !== null) client.requestStatus(next)
  }

  function handleStatusFailure(meta, message) {
    client.statusInFlight = false
    client.lastStatusRevision = 0
    var next = client.takeStatusFollowUp(Number(meta.revision) || 0)
    client.statusFailed(message)
    if (next !== null) client.requestStatus(next)
  }

  function takeStatusFollowUp(revision) {
    var next = TransportLogic.followUpStatusRevision(revision, client.lastAppliedRevision,
      client.pendingStatusRevision, client.pendingClockRefresh)
    client.pendingStatusRevision = 0
    client.pendingClockRefresh = false
    return next
  }

  function handleChanged(params) {
    var revision = Number(params.revision) || 0
    client.lastKnownRevision = Math.max(client.lastKnownRevision, revision)
    var opId = String(params.op_id || "")
    client.entitiesChanged(params.scopes instanceof Array ? params.scopes : [])
    // Our own mutation response already carries the canonical rows, and the
    // widget refetches status after every mutation it sends.
    if (opId !== "" && client.activeOps[opId]) return
    if (revision !== 0 && revision <= client.lastStatusRevision) return
    client.requestStatus(revision)
  }

  // ---- mutations -------------------------------------------------------

  function sendMutation(opId, kind, method, params) {
    params = params || {}
    params.op_id = opId
    client.activeOps[opId] = true
    if (client.request(method, params, { "type": "mutation", "opId": opId, "kind": kind }) < 0) {
      delete client.activeOps[opId]
      client.mutationFailed(opId, kind, "connection closed", {})
    }
  }

  function fallback(opId, kind, command, rpcInput, readMeta) {
    fallbackRunner.enqueue(opId, kind, command, rpcInput, readMeta)
  }

  function refreshStatus() {
    if (client.socketActive) {
      client.requestStatus(client.lastKnownRevision)
      return
    }
    fallbackRunner.refresh()
  }

  Component.onCompleted: {
    initialStatusTimer.start()
    client.attemptConnect()
  }

  Component.onDestruction: {
    // Quickshell's own examples never touch Socket.connected while tearing a
    // Socket owner down; the QLocalSocket is owned by the Socket and is
    // destroyed with it. Mutating it here would re-enter the socket signal
    // path during destruction. Stop the Timers and stop accepting callbacks.
    client.alive = false
    reconnectTimer.stop()
    handshakeTimer.stop()
    initialStatusTimer.stop()
  }

  Timer {
    id: initialStatusTimer
    interval: 500
    repeat: false
    onTriggered: if (client.alive && !client.socketActive) client.refreshStatus()
  }

  Timer {
    id: reconnectTimer
    repeat: false
    // The only recurring place that toggles Socket.connected/path. A Timer
    // callback runs outside Qt's QLocalSocket emission, so closing a stale
    // socket here is safe.
    onTriggered: client.attemptConnect()
  }

  Timer {
    id: handshakeTimer
    interval: 5000
    repeat: false
    onTriggered: {
      if (client.alive && !client.socketActive) client.markDisconnected("handshake timed out")
    }
  }

  // One long-lived Socket for the widget's whole lifetime: static, directly
  // owned, never in a Loader/Repeater/Component. Its handlers only record
  // state and arm reconnectTimer; they never call back into the Socket.
  Socket {
    id: rpcSocket
    parser: SplitParser {
      splitMarker: "\n"
      onRead: function(line) {
        if (client.alive) client.handleLine(line)
      }
    }
    onConnectionStateChanged: if (client.alive) client.handleConnectionState()
    onError: function(error) { if (client.alive) client.handleSocketError(error) }
  }

  SalahFallback {
    id: fallbackRunner
    transport: client
  }
}
