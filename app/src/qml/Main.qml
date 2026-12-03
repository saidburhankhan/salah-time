import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Shapes
import "pages"
import "overlays"
import "controls"
import "today"
import "backlog"
import "resources"

ApplicationWindow {
    id: win
    width: 1440
    height: 900
    minimumWidth: 960
    minimumHeight: 640
    visible: true
    title: qsTr("Salah")
    color: "#11110f"
    Material.theme: Material.Dark
    Material.accent: theme.accent
    Material.roundedScale: theme.radius

    // 0 Today, 1 Routines, 2 Statistics, 3 Settings, 4 an Epic, 5 Backlog, 7 Insights, 8 Review, 9 Notes,
    // 10 Reports (horizon), 11 Checkpoint review, 12 Horizons (the home of goals; `goals` opens it too).
    property int page: 0
    readonly property var pageByName: ({today: 0, backlog: 5, routines: 1, statistics: 2, insights: 7,
                                        goals: 12, review: 8, notes: 9, settings: 3,
                                        reports: 10, checkpoint: 11, horizons: 12})
    // `salah-app --page <name>`; an unknown name leaves Today open.
    function showPage(name) {
        var index = pageByName[String(name)]
        if (index === undefined)
            return false
        page = index
        if (name === "statistics")
            loadStatistics()
        return true
    }
    // From the Horizons page: a horizon's report page (on All, its current
    // block, for "block"; else on Week) or its checkpoint review.
    function openHorizonReport(horizonId, tab) {
        pages.reportsPage.openForHorizon(String(horizonId), tab || "horizon")
        page = 10
    }
    // Goals live in their horizons: the editors' Goals sections open them.
    function openHorizons() {
        entryVisible = false
        page = 12
    }
    function openCheckpointFor(horizonId) {
        pages.checkpointPage.selectedId = String(horizonId || "")
        page = 11
    }
    property string epicId: ""
    // The task or epic whose resource drawer is open ("" for none).
    property string resourceTargetId: ""
    property int epicBackPage: 2
    property bool quickVisible: false
    property bool entryVisible: false
    property bool helpVisible: false
    property bool sessionPromptVisible: false
    property double timerNow: Date.now()
    property string quickBlock: ""
    property var editItem: ({})
    property string statsMode: "week"
    property date statsAnchor: new Date()
    property date customFrom: new Date()
    property date customTo: new Date()
    property bool customRangeVisible: false
    property bool statsTableVisible: false
    property string selectedStatsItem: ""
    property int countdown: countdownFromNext()
    property var pendingToast: null
    property var prayerIds: ["fajr", "dhuhr", "asr", "maghrib", "isha"]
    property var blockIds: ["night", "fajr", "dhuhr", "asr", "maghrib", "isha"]
    property var blockNames: [qsTr("Before Fajr"), qsTr("Fajr"), qsTr("Dhuhr"), qsTr("Asr"), qsTr("Maghrib"), qsTr("Isha")]
    readonly property color panel: "#1b1a17"
    readonly property color card: "#201f1b"
    readonly property color border: "#34312a"
    readonly property color muted: "#8f8a80"
    readonly property color text: "#f1efe9"
    readonly property string mono: "monospace"
    // Primary and selected controls: a muted tint of the theme accent on the
    // dark surface, never a light fill. The text mixes the accent into the
    // normal text colour so it stays readable whatever the accent is.
    readonly property color accentColor: theme.accent
    readonly property color selectedFill: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.16)
    readonly property color selectedFillPressed: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.28)
    readonly property color selectedBorder: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.7)
    readonly property color selectedText: Qt.tint(text, Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.55))
    // Button roles and neutral states (docs/design.md). Primary is the one
    // filled-accent action; the selected chip or segment is a neutral raised
    // surface, not the accent; red on a button is destructive only.
    readonly property color primaryFill: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.86)
    readonly property color primaryFillPressed: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.66)
    readonly property color primaryText: theme.accentForeground === "white" ? text : "#16150f"
    readonly property color hoverFill: "#24221e"
    readonly property color raised: "#2e2c26"
    readonly property color raisedBorder: "#5a554a"
    readonly property color danger: "#d9786a"
    readonly property color dangerBorder: "#5a2f29"
    // The one home of state colours: muted on the dark surface. Every state
    // tint (goal rows, days, adherence, checkpoints) comes from here.
    readonly property color stateGreen: "#6c9a64"
    readonly property color stateYellow: "#c49a45"
    readonly property color stateRed: "#b5574a"
    readonly property color stateOver: "#6a8fb3"
    // A goal or day state (red, yellow, green, over; green + over flag) as a
    // colour; anything else is `fallback`.
    function stateTint(state, fallback) {
        switch (String(state || "")) {
        case "green": return stateGreen
        case "yellow": return stateYellow
        case "red": return stateRed
        case "over": return stateOver
        default: return fallback
        }
    }
    function dayTint(colour, over, fallback) {
        return stateTint(colour === "green" && over === true ? "over" : colour, fallback)
    }
    // Data without a state (hour-of-day bars, minutes per project).
    readonly property color neutralMark: "#8a857a"
    // "Needs attention" (a due checkpoint): the accent as a tint.
    readonly property color attentionText: selectedText
    readonly property color attentionFill: selectedFill
    readonly property color attentionBorder: selectedBorder

    property alias timelineModel: pages.timelineModel
    property alias dragging: pages.dragging
    property alias dragId: pages.dragId
    property alias dragPointerY: pages.dragPointerY
    property alias dragTitle: pages.dragTitle
    property alias dragDetail: pages.dragDetail
    property alias dragDone: pages.dragDone
    property alias dragPayload: pages.dragPayload
    property alias backlogDrag: backlogDrag

    function beginDrag(rowIndex, id, globalY, title, detail, done) { pages.todayPage.beginDrag(rowIndex, id, globalY, title, detail, done) }
    function updateDrag(globalY) { pages.todayPage.updateDrag(globalY) }
    function finishDrag(cancelled) { pages.todayPage.finishDrag(cancelled) }
    function syncTimeline() { pages.todayPage.syncTimeline() }

    function openQuick(block) {
        quickBlock = block || ""
        backend.parseQuick("")
        quickVisible = true
        quickPopup.reset()
    }
    property int entryRequest: 0
    onPageChanged: ++entryRequest
    function openEntry(item) {
        ++entryRequest
        var id = typeof item === "string" ? item : (item && item.id)
        if (id && backend.loadHistoricalTaskForEdit(id, entryRequest)) return
        editItem = id ? backend.itemForId(id) : (item || ({}))
        entryVisible = true
    }
    function openEntryFromParse(title) {
        ++entryRequest
        editItem = backend.itemFromParse(title || "")
        entryVisible = true
    }
    Connections {
        target: backend
        function onHistoricalTaskForEdit(request, row) {
            if (request !== win.entryRequest || !row.id) return
            win.editItem = backend.itemFromCurrentView(row)
            win.entryVisible = true
        }
    }
    function openBacklogEntry() { openEntry({ backlog: true }) }
    function openRoutineEnd(item, stageDate) { routineEndDialog.show(item, stageDate) }
    function openSchedule(item) { scheduleDialog.show(item) }
    // kind is "item" or "epic". Opening it again for the same target closes it.
    function openResources(kind, id, title) {
        if (resourceDrawer.opened && resourceDrawer.targetId === id) { resourceDrawer.close(); return }
        resourceDrawer.show(kind, id, title)
    }
    function locationName() { return backend.config.locationName || backend.config.location || qsTr("Location") }
    function methodName() { return backend.config.methodName || backend.config.method || "—" }
    function capitalized(s) { return lookups.capitalized(s) }
    function weekdayId(d) { return lookups.weekdayId(d) }
    function shortDate(value) { return lookups.shortDate(value) }
    function dateLabel(value, today) { return lookups.dateLabel(value, today) }
    function countdownFromNext() {
        var at = Date.parse(String(backend.nowState.nextAt || ""))
        if (isNaN(at))
            at = backend.nowState.fetchedAt + Number(backend.nowState.nextRemainingSeconds || 0) * 1000
        return Math.max(0, Math.floor((at - Date.now()) / 1000))
    }
    function timerMinutes(snapshot, started, projected, running) {
        var total = Number(snapshot || 0)
        var use = projected ? backend.nowState.fetchedAt : 0
        if (!running || !started) return total
        var ms = Date.parse(String(started))
        if (isNaN(ms)) return total
        var since = projected ? use : ms
        if (since) total += Math.max(0, Math.floor((timerNow - since) / 60000))
        return total
    }
    function maybeToast(item) {
        pendingToast = item || ({})
        backend.previewItem(item || ({}))
    }
    property var activeNoteEditor: null
    property int activeNotePage: 0
    function claimNoteEditor(editor) {
        if (activeNoteEditor && activeNoteEditor !== editor) {
            if (activeNoteEditor.dirty) {
                toast.show(qsTr("Unsaved note"))
                if (!activeNoteEditor.visible && page !== activeNotePage)
                    page = activeNotePage
                activeNoteEditor.focusDraft()
                return false
            }
            activeNoteEditor.cancel()
        }
        activeNoteEditor = editor
        activeNotePage = page
        return true
    }
    function releaseNoteEditor(editor) {
        if (activeNoteEditor === editor) activeNoteEditor = null
    }
    function noteIsIn(scope) {
        for (var item = activeNoteEditor; item; item = item.parent)
            if (item === scope) return true
        return false
    }
    function formAction(name) {
        for (var item = activeFocusItem; item; item = item.parent) {
            if (item.visible && item.enabled && typeof item[name] === "function") return item
        }
        return null
    }
    function submitForm() {
        var form = formAction("submitForm")
        if (form) form.submitForm()
        else if (sessionPromptVisible) sessionPrompt.save(false)
        else if (entryVisible) entryPopup.submitPrimary()
        else if (quickVisible) quickPopup.submit()
    }
    function canSubmitForm() {
        return formAction("submitForm") !== null || sessionPromptVisible || entryVisible || quickVisible
    }
    function closeTopOverlay() {
        var form = formAction("cancelForm")
        if (form) { form.cancelForm(); return true }
        if (activeNoteEditor && !sessionPromptVisible && !entryVisible && !quickVisible && !helpVisible
                && !scheduleDialog.visible && !routineEndDialog.visible && !resourceDrawer.opened) {
            activeNoteEditor.cancel()
            return true
        }
        if (scheduleDialog.visible) { if (!scheduleDialog.waitingId) scheduleDialog.close(); return true }
        if (routineEndDialog.opened) {
            if (!routineEndDialog.waiting) routineEndDialog.close()
            return true
        }
        if (resourceDrawer.opened) { resourceDrawer.cancel(); return true }
        if (sessionPromptVisible) { sessionPrompt.cancel(); return true }
        if (entryVisible && entryPopup.saving) return true
        if (entryVisible && entryPopup.confirming) { entryPopup.confirming = false; return true }
        if (helpVisible) { helpVisible = false; return true }
        if (entryVisible) { entryVisible = false; return true }
        if (quickVisible) { quickVisible = false; return true }
        if (dragging) { finishDrag(true); return true }
        if (backlogDrag.active) { backlogDrag.finish(true); return true }
        if (pages.reportsPage.visible && pages.reportsPage.clearSelection()) return true
        if (pages.horizonsPage.visible && pages.horizonsPage.closeForm()) return true
        if (pages.statisticsPage.visible && pages.statisticsPage.tab === "charts")
            pages.statisticsPage.clearTrendHighlight()
        return false
    }
    function joinedDetail(block, schedule) { return lookups.joinedDetail(block, schedule) }
    function calendarDate(offset) { return lookups.calendarDate(offset) }
    function monthStep(day, amount) { return lookups.monthStep(day, amount) }
    function iso(d) { return lookups.iso(d) }
    function statsBounds(mode, anchor, from, to) { return lookups.statsBounds(mode, anchor, from, to) }
    function stepStats(amount) { pages.statisticsPage.filterBar.stepRange(amount) }
    // The Statistics page owns its range (7/28/90 days) and filter.
    function loadStatistics() { pages.statisticsPage.open() }
    function statsRangeLabel() {
        var b = statsBounds(statsMode, statsAnchor, customFrom, customTo), l = Qt.locale("en_US")
        if (statsMode === "month") return l.toString(b.first, "MMMM yyyy")
        if (b.first.getMonth() === b.last.getMonth()) return l.toString(b.first, "d") + "–" + l.toString(b.last, "d MMM yyyy")
        return l.toString(b.first, "d MMM") + " – " + l.toString(b.last, "d MMM yyyy")
    }
    function projectById(id) { return lookups.projectById(id) }
    function projectName(id) { return lookups.projectName(id) }
    function projectColor(id) { return lookups.projectColor(id) }
    function epicById(id) { return lookups.epicById(id) }
    function reportLabel(name, archived) { return lookups.reportLabel(name, archived) }
    function epicName(id) { return lookups.epicName(id) }
    function projectEpics(projectId, includeFinished) { return lookups.projectEpics(projectId, includeFinished) }
    function openEpic(id) {
        if (!id)
            return
        if (page !== 4)
            epicBackPage = page
        entryVisible = false
        epicId = String(id)
        page = 4
        pages.epicPage.open()
    }
    function activeProjects() { return lookups.activeProjects() }
    function tagById(id) { return lookups.tagById(id) }
    function metricById(id) { return lookups.metricById(id) }
    function metricKindText(metric) { return lookups.metricKindText(metric) }
    function projectSummary(project) { return lookups.projectSummary(project) }
    function distractionMetric() { return lookups.distractionMetric() }
    function promptMetrics(projectId, values, asked, editing) { return lookups.promptMetrics(projectId, values, asked, editing) }
    function elapsedMinutes(startedAt) {
        var ms = Date.parse(String(startedAt || ""))
        if (isNaN(ms))
            return 0
        return Math.max(0, Math.floor((timerNow - ms) / 60000))
    }
    // A running timer as minutes:seconds, never hours, matching the widget:
    // "09:05", "62:03", "100:05".
    function elapsedClock(startedAt) {
        var ms = Date.parse(String(startedAt || ""))
        var total = isNaN(ms) ? 0 : Math.max(0, Math.floor((timerNow - ms) / 1000))
        return formatElapsed(total)
    }
    function formatElapsed(total) { return lookups.formatElapsed(total) }
    function durationText(minutes) { return lookups.durationText(minutes) }
    function clockTime(iso) { return lookups.clockTime(iso) }
    function noteEntryText(entry) { return lookups.noteEntryText(entry) }
    function valuesText(values) { return lookups.valuesText(values) }
    // Muted red → amber → green for a scale value (1..max) on the dark
    // surface; transparent without a value.
    function scaleTint(value, max) {
        if (value === null || value === undefined || isNaN(Number(value)))
            return "transparent"
        var top = Math.max(2, Number(max || 5))
        var t = Math.max(0, Math.min(1, (Number(value) - 1) / (top - 1)))
        var low = t < 0.5 ? stateRed : stateYellow
        var high = t < 0.5 ? stateYellow : stateGreen
        var f = t < 0.5 ? t * 2 : (t - 0.5) * 2
        return Qt.rgba(low.r + (high.r - low.r) * f, low.g + (high.g - low.g) * f,
                       low.b + (high.b - low.b) * f, 0.26)
    }
    function numberText(value) { return lookups.numberText(value) }
    function editReportSession(session) { return sessionActions.editReportSession(session) }

    function openSessionPrompt(options) {
        sessionPrompt.show(options)
    }
    function runningClock(session) {
        if (!session) return "—"
        if (session.stale)
            return session.max_minutes > 0 ? formatElapsed(session.max_minutes * 60) : "—"
        return elapsedClock(session.started_at)
    }
    function pauseSession(expectedId) {
        if (!expectedId || backend.running.id !== expectedId) {
            backend.reload()
            return
        }
        pauseRunning()
    }
    function pauseRunning() { return sessionActions.pauseRunning() }
    function openSettings(section) {
        entryVisible = false
        page = 3
        pages.settingsPage.section = section || "general"
    }
    function formatMinutes(n) { return lookups.formatMinutes(n) }
    function isTyping() { var f = win.activeFocusItem; return f && f.inputMethodHints !== undefined }

    GlobalShortcuts {
        win: win
    }

    onActiveChanged: if (active) backend.reload()
    MainLookups { id: lookups }
    SessionActions { id: sessionActions; win: win }

    Component.onCompleted: backend.loadSettings()

    Connections {
        target: backend.preview
        function onChanged() {
            if (!win.pendingToast) return
            var draft = win.pendingToast
            win.pendingToast = null
            var next = backend.preview.nextOccurrence
            if (next && next !== backend.selectedDay)
                toast.show(String(draft.title || qsTr("Item")) + qsTr(" — next %1").arg(win.shortDate(next)))
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0
        Sidebar {
            id: sidebar
            win: win
        }
        PageStack {
            id: pages
            Layout.fillWidth: true
            Layout.fillHeight: true
            win: win
            tip: tip
            drawerWidth: resourceDrawer.visible ? resourceDrawer.width : 0
        }
    }

    DragGhost {
        win: win
    }
    BacklogDrag {
        id: backlogDrag
        win: win
        backlogPage: pages.backlogPage
        todayPage: pages.todayPage
        todayLink: sidebar.todayLink
    }
    ScheduleDialog {
        id: scheduleDialog
        win: win
    }
    ResourceDrawer {
        id: resourceDrawer
        win: win
    }

    AppTooltip {
        id: tip
        win: win
    }

    QuickAdd {
        id: quickPopup
        win: win
    }
    EntryForm {
        id: entryPopup
        win: win
        item: win.editItem
    }
    RoutineEndDialog {
        id: routineEndDialog
        win: win
    }
    SessionPrompt {
        id: sessionPrompt
        win: win
    }
    ShortcutHelp {
        win: win
    }
    Toast {
        id: toast
        win: win
    }
}
