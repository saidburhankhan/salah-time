import QtQuick

// The widget's clocks: the countdown tick, the status poll and the periodic
// location sync.
Item {
  required property var host
  required property var daemon

  Timer {
    interval: 1000
    running: true
    repeat: true
    onTriggered: host.countdownNowMs = Date.now()
  }

  Timer {
    // A reminder can become due without a database write or prayer boundary.
    interval: 30000
    running: true
    repeat: true
    triggeredOnStart: false
    onTriggered: {
      host.refresh()
      // Stdio has no changed push, so also check for reflection edits.
      if (!daemon.socketActive) host.refreshWeeklyReview()
    }
  }

  Timer {
    // IP-derived coordinates change rarely. Six hours limits network use
    // while still following travel during a normal day.
    interval: 6 * 60 * 60 * 1000
    running: true
    repeat: true
    triggeredOnStart: false
    onTriggered: host.syncLocation(false)
  }
}
