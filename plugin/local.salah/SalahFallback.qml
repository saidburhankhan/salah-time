import QtQuick
import Quickshell.Io

// The CLI fallback behind SalahClient: a queue of `salah` commands run one at
// a time, and the plain `salah status --json` poll used while the daemon
// socket is down. Results come back through the client's own signals.
Item {
  id: runner

  required property var transport
  property var queue: []
  property var active: null
  property bool statusAfter: false
  property bool statusPending: false
  readonly property bool busy: actionProcess.running || queue.length > 0

  // Status over the CLI. The caller has already ruled out the socket.
  function refresh() {
    if (busy) {
      statusAfter = true
      return
    }
    if (statusProcess.running) {
      statusPending = true
      return
    }
    statusProcess.running = true
  }

  function enqueue(opId, kind, command, rpcInput, readMeta) {
    if (readMeta) {
      // Only the latest draft or catalogue needs a turn in the CLI queue.
      queue = queue.filter(function(entry) {
        return !entry.readMeta || entry.readMeta.type !== readMeta.type
      })
    }
    queue = queue.concat([{
      "opId": opId, "kind": kind, "command": command, "rpcInput": rpcInput || "", "readMeta": readMeta
    }])
    runNext()
  }

  function runNext() {
    if (actionProcess.running || queue.length === 0) return
    active = queue[0]
    queue = queue.slice(1)
    actionProcess.command = active.command
    actionProcess.stdinEnabled = active.rpcInput !== ""
    actionProcess.running = true
  }

  Process {
    id: statusProcess
    command: ["salah", "status", "--json"]
    stdout: StdioCollector { id: statusStdout; waitForEnd: true }
    stderr: StdioCollector { id: statusStderr; waitForEnd: true }
    onExited: function(exitCode) {
      if (!transport.alive) return
      // A socket snapshot supersedes one that was already in flight when the
      // connection came up.
      if (!transport.socketActive) {
        if (exitCode === 0) {
          try {
            transport.statusLoaded(JSON.parse(String(statusStdout.text || "").trim()))
          } catch (error) {
            transport.statusFailed(String(error))
          }
        } else {
          transport.statusFailed(String(statusStderr.text || ""))
        }
      }
      if (runner.statusPending) {
        runner.statusPending = false
        transport.refreshStatus()
      }
    }
  }

  Process {
    id: actionProcess
    onStarted: {
      if (runner.active && runner.active.rpcInput) {
        write(runner.active.rpcInput)
        stdinEnabled = false
      }
    }
    stdout: StdioCollector { id: actionStdout; waitForEnd: true }
    stderr: StdioCollector { id: actionStderr; waitForEnd: true }
    onExited: function(exitCode) {
      if (!transport.alive) return
      var finished = runner.active
      runner.active = null
      if (finished) {
        var failure = String(actionStderr.text || "").trim().replace(/[\r\n]+/g, " ")
        var failureData = {}
        var result = null
        if (exitCode === 0 && finished.rpcInput) {
          try {
            var lines = String(actionStdout.text || "").trim().split("\n")
            var reply = JSON.parse(lines[lines.length - 1])
            result = reply.result
            if (reply.id !== 2 || !result) {
              exitCode = 1
              failure = transport.errorDetail(reply.error)
              if (reply.id === 2 && reply.error) failureData = reply.error.data || {}
            }
          } catch (error) {
            exitCode = 1
            failure = String(error)
          }
        }
        if (finished.readMeta) {
          var meta = finished.readMeta
          if (meta.type === "parse")
            transport.itemParsed(meta.text, exitCode === 0 ? result : null, exitCode === 0 ? "" : failure)
          else if (meta.type === "projects" && exitCode === 0 && !transport.socketActive)
            transport.projectsLoaded(result)
          else if (meta.type === "tags" && exitCode === 0 && !transport.socketActive)
            transport.tagsLoaded(result)
          else if (meta.type === "epics" && exitCode === 0 && !transport.socketActive)
            transport.epicsLoaded(result)
          else if (meta.type === "resources")
            transport.resourcesLoaded(meta.requestId, exitCode === 0 ? result : null, exitCode === 0 ? "" : failure)
          else if (meta.type === "review")
            transport.reviewLoaded(meta.requestId, exitCode === 0 ? result : null)
        } else if (exitCode === 0 && finished.rpcInput) {
          transport.mutationSucceeded(finished.opId, finished.kind, result)
        } else if (exitCode === 0) {
          transport.mutationSucceeded(finished.opId, finished.kind, {
            "fallback": true, "raw": String(actionStdout.text || "")
          })
        } else {
          transport.mutationFailed(finished.opId, finished.kind, failure, failureData)
        }
        if (!finished.readMeta) runner.statusAfter = true
      }
      runner.runNext()
      if (!actionProcess.running && runner.queue.length === 0
          && runner.statusAfter) {
        runner.statusAfter = false
        transport.refreshStatus()
      }
    }
  }
}
