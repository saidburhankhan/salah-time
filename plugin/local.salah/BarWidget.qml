import QtQuick
import Quickshell
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "HorizonLogic.js" as HorizonLogic
import "ResourceLogic.js" as ResourceLogic
import "ReviewLogic.js" as ReviewLogic
import "SessionLogic.js" as SessionLogic

BarWidget {
  id: root
  moduleName: "local.salah"

  Commons.Translations {
    id: strings
    directory: Qt.resolvedUrl("i18n")
  }

  readonly property var tr: strings
  readonly property alias resourceClient: client
  property var report: null
  property double countdownAtMs: 0
  property double countdownNowMs: Date.now()
  readonly property int remainingSeconds: {
    countdownNowMs
    if (!(countdownAtMs > 0)) return 0
    return Math.max(0, Math.floor((countdownAtMs - countdownNowMs) / 1000))
  }
  property string errorMessage: ""
  property string locationWarning: ""
  property string officialWarning: ""
  property bool locationSyncPendingStatus: false
  property bool autoLocation: true
  property string lastLocationSync: ""
  property bool firstLoad: true
  property bool popoutSwitchClosing: false
  property alias actionError: actions.actionError
  property alias quickAddBlock: actions.quickAddBlock
  property alias pendingOps: actions.pendingOps
  property var dueReminders: []
  property alias pendingReminders: actions.pendingReminders
  property alias reminderError: actions.reminderError
  // Opens the app on its Review page (salah-app --page review), like the
  // bar's app launcher below.
  readonly property var weeklyReviewCommand: ["salah-app", "--page", "review"]
  property int reviewRequestId: 0
  property var weeklyReview: null
  readonly property string reviewWeek: opened && !!weeklyReviewCommand && errorMessage === ""
    ? ReviewLogic.previousWeek(report) : ""
  readonly property bool showWeeklyReview: ReviewLogic.hasNoNote(reviewWeek, weeklyReview)
  onReviewWeekChanged: {
    weeklyReview = null
    refreshWeeklyReview()
  }
  property var projects: []
  property var tags: []
  property var epics: []
  property var metricCatalogue: []
  property alias sessionPanelMode: sessions.sessionPanelMode
  property alias doneItem: sessions.doneItem
  property alias pauseId: sessions.pauseId
  property alias sessionPanelOp: sessions.sessionPanelOp
  property alias sessionPanelError: sessions.sessionPanelError
  property alias noteSource: notes.noteSource
  property alias noteTarget: notes.noteTarget
  property alias focusedNoteField: notes.focusedNoteField
  property alias noteDraft: notes.noteDraft
  property alias noteOp: notes.noteOp
  property alias noteError: notes.noteError
  property alias noteSubmission: notes.noteSubmission
  signal noteFocusRequested()
  // An error from a row's own action, shown inside that expanded row.
  property alias rowErrorKey: actions.rowErrorKey
  property alias rowErrorText: actions.rowErrorText

  readonly property string nextName: report && report.next
    ? String(report.next.name || "")
    : ""
  readonly property string localizedNextName: report && report.next
    ? prayerName(report.next.id, nextName)
    : ""
  readonly property string nextTime: report && report.next
    ? String(report.next.time || "")
    : ""
  readonly property string remainingLong: formatRemaining(remainingSeconds, false)
  readonly property string remainingShort: formatRemaining(remainingSeconds, true)
  readonly property var planner: report && report.planner ? report.planner : null
  readonly property var runningTimer: report && report.running ? report.running : null
  readonly property bool canAnnotateTimer: SessionLogic.canAnnotateRunning(runningTimer)
  readonly property int workedMinutes: runningTimer
    ? SessionLogic.workedMinutes(runningTimer.started_at, countdownNowMs, runningTimer.max_minutes) : 1
  readonly property real distractions: runningTimer && runningTimer.values
    ? Number(runningTimer.values.distractions || 0) : 0
  readonly property var runningSeconds: runningTimer
    ? SessionLogic.runningDisplaySeconds(runningTimer, countdownNowMs) : null
  readonly property string runningElapsedText: !runningTimer ? ""
    : runningSeconds === null ? strings.t("panel.noTimeSymbol") : SessionLogic.clockText(runningSeconds)

  readonly property var runningItem: runningTimer ? plannerItem(runningTimer.item_id) : null
  // Everything worked on the running task today: its finished sessions plus
  // the running one, in whole minutes (the hover tooltip shows this).
  readonly property int runningTotalMinutes: (runningItem ? Number(runningItem.actual_minutes || 0) : 0)
    + Math.floor((runningSeconds || 0) / 60)
  readonly property var runningProject: runningTimer
    ? SessionLogic.findProject(projects, runningTimer.project_id) : null
  readonly property string runningTitle: runningItem ? String(runningItem.title || "")
    : (runningProject ? String(runningProject.name || "") : strings.t("session.untitled"))
  readonly property color runningColor: {
    if (runningItem && runningItem.project && runningItem.project.color)
      return String(runningItem.project.color)
    if (runningProject && runningProject.color) return String(runningProject.color)
    return Commons.Color.accent
  }
  readonly property string reminderBadge: dueReminders.length
    ? strings.t("bar.reminderBadge").arg(Commons.I18n.formatNumber(dueReminders.length)) : ""
  readonly property string prayerStatus: localizedNextName !== ""
    ? strings.t("bar.nextStatus").arg(localizedNextName).arg(remainingShort).arg("")
    : (firstLoad ? strings.t("bar.loading") : strings.t("bar.unavailableShort"))
  readonly property string barPrefix: reminderBadge ? prayerStatus + "  " + reminderBadge : prayerStatus
  // Three en spaces hold the running session's colour dot, painted over the
  // middle one, then the elapsed time.
  readonly property string runningGap: "\u2002\u2002\u2002"
  // The horizons: "D12" of the first running horizon (by position) with the
  // day's colour dot in the gap before it; nothing when no horizon runs today.
  readonly property var horizonStrings: ({
    dayShort: strings.t("horizon.dayShort"), streak: strings.t("horizon.streak"),
    nearest: strings.t("horizon.checkpoint"), nearestToday: strings.t("horizon.checkpointToday"),
    dayOf: strings.t("horizon.dayOf"), finalReviewDue: strings.t("horizon.finalReviewDue"), startsIn: strings.t("horizon.startsIn"),
    length: strings.t("horizon.length"), checkpointIn: strings.t("horizon.lineCheckpoint"),
    checkpointToday: strings.t("horizon.lineCheckpointToday"), more: strings.t("horizon.more")
  })
  readonly property var horizonMark: HorizonLogic.barMark(report, horizonStrings)
  readonly property var horizonSummary: HorizonLogic.summary(report, horizonStrings)
  readonly property string horizonLabel: horizonMark ? runningGap + horizonMark.text : ""
  readonly property string barLead: barPrefix + horizonLabel
  readonly property string displayText: runningTimer
    ? barLead + runningGap + strings.t("bar.runningTimer").arg(runningElapsedText)
    : barLead
  readonly property color foreground: bar ? bar.foreground : Commons.Color.foreground
  readonly property color mutedForeground: Qt.rgba(foreground.r, foreground.g, foreground.b, 0.58)
  readonly property bool opened: panel.open
  readonly property var panelContent: panel.loadedContent
  readonly property real openPanelIndicatorWidth: buttons.button.labelWidth

  function formatRemaining(total, compact) {
    var seconds = Math.max(0, Math.floor(Number(total) || 0))
    var hours = Math.floor(seconds / 3600)
    var minutes = Math.floor((seconds % 3600) / 60)
    var secs = seconds % 60
    function pad(value) { return value < 10 ? "0" + value : String(value) }
    if (compact) {
      if (hours > 0) return strings.t("unit.hoursMinutesShort").arg(hours).arg(pad(minutes))
      if (minutes > 0) return strings.t("unit.minutesShort").arg(minutes)
      return strings.t("unit.secondsShort").arg(secs)
    }
    return strings.t("unit.clock").arg(pad(hours)).arg(pad(minutes)).arg(pad(secs))
  }

  function formatMinutes(value) {
    return strings.t("unit.minutesShort").arg(Math.max(0, Math.floor(Number(value) || 0)))
  }

  function formatDuration(value) {
    var total = Math.max(0, Math.floor(Number(value) || 0))
    if (total < 60) return formatMinutes(total)
    var minutes = total % 60
    return strings.t("unit.hoursMinutesShort").arg(Math.floor(total / 60))
      .arg(minutes < 10 ? "0" + minutes : String(minutes))
  }

  function resourceDateTime(value) {
    var date = new Date(value)
    if (!value || isNaN(date.getTime())) return ""
    return date.toLocaleString(Qt.locale(Commons.I18n.formatLocale), Locale.ShortFormat)
  }

  function countdownDeadline(status) {
    var next = status && status.next ? status.next : null
    if (!next) return 0
    var at = Date.parse(String(next.at || ""))
    if (!isNaN(at)) return at
    // The CLI fallback reports a snapshot rather than next.at. Converting it
    // once for the display countdown does not add any boundary rule.
    return Date.now() + Math.max(0, Number(next.remaining_seconds) || 0) * 1000
  }

  function refresh() {
    client.refreshStatus()
  }

  function refreshWeeklyReview() {
    if (reviewWeek) client.loadReview(reviewWeek, ++reviewRequestId)
  }

  function prayerName(id, fallback) {
    if (String(id || "") === "night") return strings.t("block.night")
    var key = "prayer." + String(id || "")
    var translated = strings.t(key)
    return translated === key ? String(fallback || id || "") : translated
  }

  function isPrayerMarked(id) {
    var marks = planner && planner.prayer_marks ? planner.prayer_marks : []
    return marks.indexOf(String(id || "")) >= 0
  }

  function boundary(id) {
    var rows = report ? (report.boundaries || []) : []
    for (var i = 0; i < rows.length; i++)
      if (String(rows[i].id || "") === id) return rows[i]
    return null
  }

  function plannerItem(id) {
    var key = String(id || "")
    var items = planner && planner.items ? planner.items : []
    if (key === "") return null
    for (var i = 0; i < items.length; i++)
      if (String(items[i].id || "") === key) return items[i]
    return null
  }

  // `status` is passed only so a binding re-reads after each report.
  function itemSessions(id, status) {
    var item = plannerItem(id)
    return item && item.sessions ? item.sessions : []
  }

  function openApp() {
    // A fixed argv, no shell. The app opens on its own pages.
    Quickshell.execDetached(["salah-app"])
    close()
  }

  // The checkpoint review page (salah-app --page checkpoint).
  function openCheckpointReview() {
    Quickshell.execDetached(["salah-app", "--page", "checkpoint"])
    close()
  }

  function open() {
    panel.open = true
    refresh()
  }

  function close() {
    var content = panel.loadedContent
    if (content && content.collapseExpanded) content.collapseExpanded()
    if (noteSource !== "" && noteSource !== "bar") closeNote()
    if (!sessionPanelOp) closeSessionPanel()
    panel.open = false
  }
  function toggle() { opened ? close() : open() }
  function closeForPopoutSwitch() {
    popoutSwitchClosing = true
    close()
    Qt.callLater(function() { root.popoutSwitchClosing = false })
  }

  function acceptReport(status) {
    try {
      if (!status || !status.next || !(status.prayers instanceof Array))
        throw new Error("missing next/prayers fields")
      report = status
      var reminders = ResourceLogic.orderedDueReminders(status.reminders)
      if (JSON.stringify(reminders) !== JSON.stringify(dueReminders)) dueReminders = reminders
      var runningId = status.running ? status.running.id : ""
      if (sessionPanelMode === "pause" && pauseId !== runningId) closeSessionPanel()
      if (noteSource === "bar" || noteSource.indexOf("card:") === 0) {
        var noteSessionId = noteTarget.params.session_id || noteTarget.params.id
        if (noteSessionId !== runningId && (noteSource !== "bar" || !noteSubmission)) closeNote()
      }
      // The item being ticked was removed elsewhere (the app, the CLI).
      if (sessionPanelMode === "done" && doneItem && sessionPanelOp === "") {
        var stillThere = null
        var items = status.planner && status.planner.items ? status.planner.items : []
        for (var i = 0; i < items.length; i++)
          if (String(items[i].id || "") === String(doneItem.id || "")) stillThere = items[i]
        if (stillThere) doneItem = stillThere
        else closeSessionPanel()
      }
      countdownAtMs = countdownDeadline(status)
      countdownNowMs = Date.now()
      var content = panel.loadedContent
      if (content) content.syncTimeline(status)
      errorMessage = ""
    } catch (error) {
      errorMessage = String(error)
    }
    firstLoad = false
  }

  function reportFailure(raw) {
    var detail = String(raw || "").trim().replace(/[\r\n]+/g, " ")
    errorMessage = detail === "" ? strings.t("panel.commandFailed") : detail.slice(0, 240)
    firstLoad = false
  }

  function pulseBump() { buttons.bumpPulse.restart() }
  function syncLocation(force) { locationSync.run(force) }

  // Forwarders: rows and panels call these on the widget.
  function openNote(source) { notes.openNote(source) }
  function beginNote(source, target) { notes.beginNote(source, target) }
  function leaveNote() { return notes.leaveNote() }
  function closeNote() { notes.closeNote() }
  function saveNote() { notes.saveNote() }
  function pauseRunning() { sessions.pauseRunning() }
  function savePause(params) { sessions.savePause(params) }
  function openDonePanel(item) { sessions.openDonePanel(item) }
  function openLogPanel(presetKey) { sessions.openLogPanel(presetKey) }
  function closeSessionPanel() { sessions.closeSessionPanel() }
  function tickDone(item, values, note) { sessions.tickDone(item, values, note) }
  function logTime(target, minutes, values, note, epicId) { sessions.logTime(target, minutes, values, note, epicId) }
  function beginOp(kind, rowKey, tempKey, retryId) { return actions.beginOp(kind, rowKey, tempKey, retryId) }
  function completeReminder(id, itemId, version) { actions.completeReminder(id, itemId, version) }
  function addResource(opId, params) { actions.addResource(opId, params) }
  function addItem(title) { actions.addItem(title) }
  function presetQuickAdd(block) { actions.presetQuickAdd(block) }
  function clearQuickAddPreset() { actions.clearQuickAddPreset() }
  function togglePrayer(prayer) { actions.togglePrayer(prayer) }
  function toggleItem(row) { actions.toggleItem(row) }
  function toggleTimer(row) { actions.toggleTimer(row) }
  function bump(delta, fromBar) { actions.bump(delta, fromBar) }
  function removeSession(row, sessionId) { actions.removeSession(row, sessionId) }
  function editSessionMinutes(row, sessionId, minutes) { actions.editSessionMinutes(row, sessionId, minutes) }
  function editItem(row, title) { actions.editItem(row, title) }
  function removeItem(row) { actions.removeItem(row) }
  function handleMutationSuccess(opId, kind, result) { actions.handleMutationSuccess(opId, kind, result) }
  function handleMutationFailure(opId, kind, message, data) { actions.handleMutationFailure(opId, kind, message, data) }

  NoteController {
    id: notes
    host: root
  }

  SessionPanelController {
    id: sessions
    host: root
  }

  BarActions {
    id: actions
    host: root
  }

  Component.onCompleted: syncLocation(false)

  BarTimers {
    host: root
    daemon: client
  }

  BarClient {
    id: client
    host: root
  }

  LocationSync {
    id: locationSync
    host: root
  }

  implicitWidth: buttons.implicitWidth
  implicitHeight: buttons.implicitHeight

  BarButtons {
    id: buttons
    host: root
  }

  LazyLoader {
    active: root.noteSource === "bar"
    SessionNotePopover {
      host: root
      anchorItem: buttons.bumpButton
    }
  }

  SalahKeyboardPanel {
    id: panel
    anchorItem: buttons.button
    owner: root
    bar: root.bar
    open: false
    focusTarget: loadedContent
    contentWidth: fittedContentWidth(Style.space(520))
    contentHeight: fittedContentHeight(loadedContentHeight)

    content: PanelContent {
      host: root
      shell: panel
    }
  }
}
