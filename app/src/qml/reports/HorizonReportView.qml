import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// One horizon's report page (report.series): a Day / Week / Month / Block /
// All / Custom range switch with previous / next and a separate Show by
// switch, then
// 1. hours per bucket as a line chart (statistics/LineChart: one dot per
//    bucket in its state colour, floor and standard as dashed stepped lines;
//    Day: that day's sessions instead); a clicked dot selects its bucket and its details
//    (goals against tiers, sessions of a day, hour of day) open under the
//    chart; a second click or Esc clears it, a double click on a day opens
//    that Day, 2. each goal's points against its target (Day: each
//    goal's meter for that day), 3. the day-colour strip, 4. minutes by hour
//    of day of the sessions its goals count, 5. checkpoints, outcome tests
//    and reviews.
// The server resolves the range: its days, label, previous / next, the Show
// by choices and default, the bucket labels and partial marks, and each
// goal's points with their states. This page only sends the range kind, an
// anchor (or a custom from / to) and the chosen Show by, and draws the
// answer. Every section is always there; one without data says so in one
// line. The range, anchor and Show by are kept per horizon by the Reports
// page (`remember`), while the app runs.
ColumnLayout {
    id: view
    objectName: "horizonReportView"
    property var win
    property var tip
    property string horizonId: ""
    // The horizon as the cards list it, until the series arrives.
    property var listed: ({})
    // "day" | "week" | "month" | "block" | "all" | "custom"
    property string range: "week"
    // Any day of the shown range (the server's prev / next `from`); "" is
    // the server's default (the horizon's last day to look at).
    property string anchor: ""
    // Custom: the chosen days ("" is the server's default).
    property string customFrom: ""
    property string customTo: ""
    // The user's Show by ("hour" | "day" | "week" | "month"); "" is the
    // range's default.
    property string groupBy: ""
    // The selected bucket {from, to, index, label, partial}, or null.
    property var selected: null
    // What this page asks report.series for.
    readonly property var request: ({
        horizon_id: horizonId, range: range,
        anchor: range === "all" || range === "custom" ? "" : anchor,
        from: range === "custom" ? customFrom : "", to: range === "custom" ? customTo : "",
        show_by: groupBy
    })
    readonly property var series: {
        var s = backend.horizonSeries || {}
        var asked = s._request || {}
        for (var key in request) if (String(asked[key] || "") !== String(request[key] || "")) return null
        return s
    }
    // The resolved range: this request's, else (while it loads) the last one
    // read for this horizon.
    readonly property var shownRange: {
        if (series) return series.range || {}
        var s = backend.horizonSeries || {}
        return (s._request || {}).horizon_id === horizonId ? s.range || {} : {}
    }
    readonly property var showByChoices: shownRange.allowed_show_by || []
    readonly property string showBy: String(shownRange.show_by || "")
    readonly property var horizon: series && series.horizon ? series.horizon : listed
    // The selected bucket's own read (its hours, its sessions for a day).
    readonly property var bucket: {
        var b = backend.horizonBucket || {}
        var asked = b._request || {}
        return selected && asked.horizon_id === horizonId && asked.from === selected.from && asked.to === selected.to ? b : null
    }
    readonly property bool dayView: range === "day"
    readonly property var periods: series ? series.periods || [] : []
    readonly property var goals: series ? series.goals || [] : []
    readonly property var goalBuckets: series ? series.goal_buckets || [] : []
    readonly property var reviews: (backend.checkpointReviews || []).filter(r => String(r.horizon_id) === horizonId)
    signal back()
    // The range and position to keep for this horizon.
    signal remember(string id, var saved)
    spacing: 14

    function setShowBy(choice) {
        if (showByChoices.indexOf(choice) < 0) return
        groupBy = choice
    }
    // "0", "45m", "1h", "1h 30m" (the charts' axis format).
    function minutesText(value) {
        var m = Math.round(Number(value || 0))
        if (m <= 0) return "0"
        if (m < 60) return m + "m"
        return Math.floor(m / 60) + "h" + (m % 60 ? " " + (m % 60) + "m" : "")
    }
    // The server's previous / next range (null: none), as params to send back.
    function step(target) {
        if (!target || !series) return
        if (range === "custom") {
            customFrom = String(target.from)
            customTo = String(target.to)
        } else {
            anchor = String(target.from)
        }
    }
    function setRange(kind) {
        groupBy = ""
        range = kind
        anchor = ""
    }
    // Opens the Day range on `day`.
    function openDay(day) {
        groupBy = ""
        range = "day"
        anchor = String(day)
    }
    // A click on a dot: select it (and read its details), or clear it.
    function selectBar(row, index) {
        if (selected && selected.from === row.from && selected.to === row.to) return clearSelection()
        selected = { from: String(row.from), to: String(row.to), index: index,
                     label: String(row.label || ""), partial: !!row.partial }
        backend.loadHorizonBucket(horizonId, selected.from, selected.to)
    }
    // Esc (Main's closeTopOverlay) and the × clear it; true when one was.
    function clearSelection() {
        if (!selected) return false
        selected = null
        backend.clearHorizonBucket()
        return true
    }
    // Custom from the two date fields (the server clips them to the horizon).
    function applyCustom(from, to) {
        var a = String(from).trim(), b = String(to).trim()
        if (!/^\d{4}-\d{2}-\d{2}$/.test(a) || !/^\d{4}-\d{2}-\d{2}$/.test(b)) return false
        customFrom = b < a ? b : a
        customTo = b < a ? a : b
        range = "custom"
        anchor = ""
        return true
    }
    function snapshot() { return { range: range, anchor: anchor, customFrom: customFrom, customTo: customTo, groupBy: groupBy } }
    function restore(saved) {
        if (!saved) return
        customFrom = String(saved.customFrom || "")
        customTo = String(saved.customTo || "")
        anchor = String(saved.anchor || "")
        groupBy = String(saved.groupBy || "")
        range = String(saved.range || "week")
    }
    function load() {
        var r = request
        if (visible && horizonId) backend.loadHorizonSeries(r.horizon_id, r.range, r.anchor, r.from, r.to, r.show_by)
    }
    function intervalName(interval) {
        return interval === "month" ? qsTr("month") : interval === "week" ? qsTr("week") : qsTr("day")
    }
    function showByName(choice) {
        return choice === "hour" ? qsTr("Hour") : choice === "day" ? qsTr("Day") : choice === "week" ? qsTr("Week") : qsTr("Month")
    }
    function tint(colour, over) { return colour ? win.dayTint(colour, over, win.muted) : "#4a4740" }
    function shortDay(iso) { return Qt.locale("en_US").toString(new Date(String(iso) + "T00:00:00"), "d MMM") }
    // A bucket's server label, "*" when the range cuts it.
    function barLabel(row) { return String(row.label || "") + (row.partial ? "*" : "") }
    // A bucket in words, for the tooltip and the details title.
    function barText(row) { return String(row.label || "") + (row.partial ? "  ·  " + qsTr("partial") : "") }
    // A span of days in words (a goal point).
    function spanText(from, to) { return from === to ? win.dateLabel(from) : win.dateLabel(from) + " – " + win.dateLabel(to) }
    // A goal at one of its server points (its tiers, value and state there);
    // none without a point over from..to.
    function pointGoal(goal, index, from, to) {
        var points = (goalBuckets[index] || {}).points || []
        var p = points.find(r => r.from <= to && r.to >= from)
        if (!p) return Object.assign({}, goal, { progress: { from: from, to: to, value: 0, state: "none" } })
        return Object.assign({}, goal, {
            floor: p.floor, target: p.target, ceiling: p.ceiling,
            progress: { from: p.from, to: p.to, value: p.value, state: p.state }
        })
    }

    onRequestChanged: { clearSelection(); load(); remember(horizonId, snapshot()) }
    Component.onDestruction: backend.clearHorizonBucket()

    onVisibleChanged: { load(); if (visible) backend.loadCheckpointPending(); else clearSelection() }
    Component.onCompleted: { load(); backend.loadCheckpointPending() }

    component EmptyLine: ReportEmptyLine { win: view.win }

    // Header: back, name, Day N; the range switch and the period.
    RangeBar { view: view }
    EmptyLine {
        objectName: "horizonReportLoading"
        visible: !view.series
        text: backend.offlineMode ? qsTr("Connect to the daemon to view the report.") : qsTr("Loading report…")
    }

    // 1 (Day). That day's counted sessions.
    ReportSection {
        id: sessionsSection
        objectName: "horizonSessionsSection"
        visible: !!view.series && view.dayView
        win: view.win
        title: qsTr("Sessions")
        detail: qsTr("that day's work its goals count")
        readonly property var rows: (view.series || {}).sessions || []
        EmptyLine {
            objectName: "horizonSessionsEmpty"
            visible: sessionsSection.rows.length === 0
            text: qsTr("No session counted toward this horizon on this day.")
        }
        SessionList {
            win: view.win
            objectName: "horizonSessionsList"
            visible: sessionsSection.rows.length > 0
            rows: sessionsSection.rows
        }
    }

    // 1. Hours per bucket (day, week or month): a line through one dot per
    // bucket, each dot in the bucket's state colour, floor and standard as
    // dashed reference lines, and the selected bucket's details under it.
    // (Day: section 4 draws that day by hour.)
    HoursSection { view: view }

    // 2. Each goal's period totals against its target.
    TrendSection { view: view }

    // 3. The day-colour strip.
    ReportSection {
        id: stripSection
        objectName: "horizonStripSection"
        visible: !!view.series
        win: view.win
        title: qsTr("Days")
        detail: {
            var c = { red: 0, yellow: 0, green: 0 }
            for (var d of (view.series || {}).days || []) if (d.colour) c[d.colour]++
            return qsTr("%1 green  ·  %2 yellow  ·  %3 red").arg(c.green).arg(c.yellow).arg(c.red)
        }
        // The server's running days of the range through today.
        readonly property var marks: (view.series || {}).days || []
        EmptyLine {
            objectName: "horizonStripEmpty"
            visible: ((view.series || {}).days || []).length === 0
            text: qsTr("No running day in this range yet.")
        }
        Flow {
            id: strip
            objectName: "horizonStrip"
            visible: ((view.series || {}).days || []).length > 0
            Layout.fillWidth: true
            spacing: 3
            readonly property int size: stripSection.marks.length <= 31 ? 22 : stripSection.marks.length <= 120 ? 12 : 7
            Repeater {
                model: stripSection.marks
                ColourDot {
                    required property var modelData
                    win: view.win
                    square: true
                    size: strip.size
                    colour: modelData.colour || null
                    over: !!modelData.over
                    opacity: modelData.running === false ? 0.3 : 1
                    ToolTip.visible: dotHover.hovered
                    ToolTip.text: view.win.dateLabel(modelData.date) + (modelData.colour ? "  ·  " + GoalText.stateText(modelData.over ? "over" : modelData.colour) : "")
                    HoverHandler { id: dotHover }
                }
            }
        }
    }

    // 4. When in the day the counted work happens.
    ReportSection {
        id: hourSection
        objectName: "horizonHourSection"
        visible: !!view.series
        win: view.win
        title: qsTr("Hour of day")
        detail: qsTr("timed sessions its goals count, by start hour")
        readonly property var hours: (view.series || {}).by_hour || []
        readonly property bool empty: !hours.some(h => Number(h.minutes) > 0)
        EmptyLine {
            objectName: "horizonHourEmpty"
            visible: hourSection.empty
            text: qsTr("No timed session counts toward this horizon in this range.")
        }
        LineChart {
            objectName: "horizonHourChart"
            visible: !hourSection.empty
            Layout.fillWidth: true
            Layout.preferredHeight: 200
            win: view.win
            tip: view.tip
            border.color: "transparent"
            asLine: true
            lineColour: view.win.neutralMark
            dotRadius: 3.5
            series: ({ name: "", unit: "min", rollup: "sum",
                       points: hourSection.hours.map(h => ({ day: String(h.hour), value: Number(h.minutes || 0) })) })
            // Day: each hour in that day's state colour; longer ranges have
            // no state per hour (neutral).
            pointColours: hourSection.hours.map(h => view.dayView && view.periods.length && Number(h.minutes) > 0
                ? view.tint(view.periods[0].colour, view.periods[0].over) : view.win.neutralMark)
            showSummary: false
            axisFormat: v => view.minutesText(v)
            xLabelOf: (p, index) => index % 3 === 0 ? String(p.day).padStart(2, "0") : ""
            tooltipOf: index => String(hourSection.hours[index].hour).padStart(2, "0") + ":00  ·  " + view.win.durationText(Number(hourSection.hours[index].minutes || 0))
            tableHeads: [qsTr("HOUR"), qsTr("TIME")]
            tableOf: p => [String(p.day).padStart(2, "0") + ":00", view.win.formatMinutes(p.value)]
        }
    }

    // 5. Checkpoints, outcome tests and reviews.
    ReportSection {
        objectName: "horizonCheckpointSection"
        visible: !!view.series
        win: view.win
        title: qsTr("Checkpoints")
        detail: ReportText.checkpointText(view.horizon.next_checkpoint)
        EmptyLine {
            objectName: "horizonCheckpointEmpty"
            visible: ((view.series || {}).checkpoints || []).length === 0
            text: qsTr("No checkpoint yet.")
        }
        CheckpointTrack {
            visible: ((view.series || {}).checkpoints || []).length > 0
            Layout.fillWidth: true
            win: view.win
            horizon: view.horizon
            checkpoints: (view.series || {}).checkpoints || []
        }
    }
    ReportSection {
        objectName: "horizonTestsSection"
        visible: !!view.series
        win: view.win
        TestList {
            Layout.fillWidth: true
            win: view.win
            tests: (view.series || {}).tests || []
            emptyText: qsTr("Outcome tests: none in this range.")
        }
    }
    ReportSection {
        objectName: "horizonReviewsSection"
        visible: !!view.series
        win: view.win
        title: qsTr("Checkpoint reviews")
        detail: view.reviews.length ? String(view.reviews.length) : ""
        EmptyLine {
            objectName: "horizonReviewsEmpty"
            visible: view.reviews.length === 0
            text: qsTr("No checkpoint review yet.")
        }
        ReviewHistory {
            visible: view.reviews.length > 0
            Layout.fillWidth: true
            win: view.win
            reviews: view.reviews
            showHorizon: false
        }
    }
    Item { Layout.preferredHeight: 12 }
}
