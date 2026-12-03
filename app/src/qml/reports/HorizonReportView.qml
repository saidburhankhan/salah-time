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

    component EmptyLine: Label {
        Layout.fillWidth: true
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: view.win.muted
        font.pixelSize: 13
    }

    // One row per counted session: time, task / project, minutes, note.
    component SessionList: ColumnLayout {
        id: sessionList
        property var rows: []
        Layout.fillWidth: true
        spacing: 6
        Repeater {
            model: sessionList.rows
            RowLayout {
                id: sessionRow
                required property var modelData
                objectName: "horizonSession_" + modelData.id
                Layout.fillWidth: true
                spacing: 10
                Label {
                    objectName: "horizonSessionTime"
                    Layout.preferredWidth: 52
                    text: sessionRow.modelData.start || "—"
                    textFormat: Text.PlainText
                    color: view.win.muted
                    font.pixelSize: 13
                    font.features: { "tnum": 1 }
                }
                Rectangle {
                    width: 8
                    height: 8
                    radius: 4
                    color: String(((sessionRow.modelData.project || {}).color) || view.win.muted)
                }
                Label {
                    objectName: "horizonSessionTitle"
                    Layout.preferredWidth: 300
                    text: {
                        var r = sessionRow.modelData
                        var parts = []
                        if (r.item && r.item.title) parts.push(String(r.item.title))
                        var where = [r.project ? String(r.project.name) : "", r.epic_name ? String(r.epic_name) : ""].filter(Boolean).join(" / ")
                        if (where) parts.push(where)
                        return parts.length ? parts.join("  ·  ") : qsTr("No project")
                    }
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: view.win.text
                    font.pixelSize: 13
                }
                Label {
                    objectName: "horizonSessionMinutes"
                    Layout.preferredWidth: 70
                    horizontalAlignment: Text.AlignRight
                    text: view.win.durationText(Number(sessionRow.modelData.minutes || 0))
                    textFormat: Text.PlainText
                    color: view.win.text
                    font.pixelSize: 13
                    font.features: { "tnum": 1 }
                }
                Label {
                    objectName: "horizonSessionNote"
                    Layout.fillWidth: true
                    text: String(sessionRow.modelData.note || "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: view.win.muted
                    font.pixelSize: 12
                }
            }
        }
    }

    // Header: back, name, Day N; the range switch and the period.
    RowLayout {
        Layout.fillWidth: true
        spacing: 10
        AppButton {
            objectName: "horizonReportBack"
            win: view.win
            text: "‹ " + qsTr("Reports")
            onClicked: view.back()
        }
        Label {
            objectName: "horizonReportName"
            text: String(view.horizon.name || "")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            Layout.maximumWidth: 360
            color: view.win.text
            font.pixelSize: 20
            font.weight: Font.DemiBold
        }
        Label {
            text: ReportText.horizonDayText(view.win, view.horizon)
            textFormat: Text.PlainText
            color: view.win.muted
            font.pixelSize: 14
        }
        Item { Layout.fillWidth: true }
        // Range: a neutral segmented control (docs/design.md).
        Segmented {
            objectName: "horizonRangeControl"
            win: view.win
            namePrefix: "horizonRange_"
            model: [{ id: "day", name: qsTr("Day") }, { id: "week", name: qsTr("Week") }, { id: "month", name: qsTr("Month") },
                    { id: "block", name: qsTr("Block") }, { id: "all", name: qsTr("All") }, { id: "custom", name: qsTr("Custom") }]
            current: view.range
            onPicked: id => view.setRange(id)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        AppButton {
            objectName: "horizonReportPrev"
            visible: view.range !== "all"
            win: view.win
            text: "‹"
            Accessible.name: qsTr("Previous")
            implicitWidth: 42
            enabled: !!view.series && !!view.shownRange.prev
            onClicked: view.step(view.shownRange.prev)
        }
        Label {
            objectName: "horizonReportPeriod"
            Layout.preferredWidth: 340
            horizontalAlignment: Text.AlignHCenter
            text: String(view.shownRange.label || "")
            textFormat: Text.PlainText
            color: view.win.text
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        AppButton {
            objectName: "horizonReportNext"
            visible: view.range !== "all"
            win: view.win
            text: "›"
            Accessible.name: qsTr("Next")
            implicitWidth: 42
            enabled: !!view.series && !!view.shownRange.next
            onClicked: view.step(view.shownRange.next)
        }
        AppButton {
            objectName: "horizonReportCurrent"
            visible: view.range !== "all" && view.range !== "custom"
            win: view.win
            enabled: view.anchor !== ""
            text: qsTr("Current")
            onClicked: view.anchor = ""
        }
        Item { Layout.fillWidth: true }
        // Show by: the bucket size, only the sizes this range allows.
        Label {
            text: qsTr("Show by")
            color: view.win.muted
            font.pixelSize: 13
        }
        Segmented {
            objectName: "horizonShowByControl"
            win: view.win
            namePrefix: "horizonShowBy_"
            segmentHeight: 32
            model: ["hour", "day", "week", "month"].map(by => ({ id: by, name: view.showByName(by), enabled: view.showByChoices.indexOf(by) >= 0 }))
            current: view.showBy
            onPicked: id => view.setShowBy(id)
        }
        Label {
            visible: !!view.series
            text: qsTr("%1 counted").arg(view.win.durationText(Number((view.series || {}).minutes || 0)))
            textFormat: Text.PlainText
            color: view.win.muted
            font.pixelSize: 13
        }
    }
    // Custom: from and to, clipped to the horizon's start and its last day.
    RowLayout {
        objectName: "horizonCustomRange"
        visible: view.range === "custom"
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: qsTr("From")
            color: view.win.muted
            font.pixelSize: 13
        }
        TrackingDateField {
            id: customFromField
            objectName: "horizonCustomFrom"
            Layout.preferredWidth: 130
            text: String(view.shownRange.from || "")
            Accessible.name: qsTr("Custom range first day, YYYY-MM-DD")
            onAccepted: customApply.clicked()
        }
        Label {
            text: qsTr("to")
            color: view.win.muted
            font.pixelSize: 13
        }
        TrackingDateField {
            id: customToField
            objectName: "horizonCustomTo"
            Layout.preferredWidth: 130
            text: String(view.shownRange.to || "")
            Accessible.name: qsTr("Custom range last day, YYYY-MM-DD")
            onAccepted: customApply.clicked()
        }
        AppButton {
            id: customApply
            objectName: "horizonCustomApply"
            win: view.win
            text: qsTr("Show")
            enabled: customFromField.valid && customToField.valid
            onClicked: view.applyCustom(customFromField.day, customToField.day)
        }
        Label {
            Layout.fillWidth: true
            text: qsTr("Kept within the horizon's days")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: view.win.muted
            font.pixelSize: 12
        }
    }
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
            objectName: "horizonSessionsList"
            visible: sessionsSection.rows.length > 0
            rows: sessionsSection.rows
        }
    }

    // 1. Hours per bucket (day, week or month): a line through one dot per
    // bucket, each dot in the bucket's state colour, floor and standard as
    // dashed reference lines. (Day: section 4 draws that day by hour.)
    ReportSection {
        id: hoursSection
        objectName: "horizonHoursSection"
        visible: !!view.series && !view.dayView
        win: view.win
        title: qsTr("Hours per %1").arg(view.intervalName((view.series || {}).interval))
        detail: (view.periods.some(p => p.partial) ? qsTr("* partial  ·  ") : "")
            + qsTr("dots in the state colour  ·  dashed: standard  ·  dotted: floor  ·  click a dot for details")
        readonly property bool empty: !view.periods.some(p => Number(p.minutes) > 0 || p.target !== null && p.target !== undefined)
        EmptyLine {
            objectName: "horizonHoursEmpty"
            visible: hoursSection.empty
            text: qsTr("No time counted toward this horizon's goals in this range.")
        }
        LineChart {
            id: hoursChart
            objectName: "horizonHoursChart"
            visible: !hoursSection.empty
            Layout.fillWidth: true
            Layout.preferredHeight: 250
            win: view.win
            tip: view.tip
            border.color: "transparent"
            asLine: true
            lineColour: view.win.neutralMark
            dotRadius: 4
            targetColour: "#c4c0b8"
            showToggle: true
            // A bucket after today has no minutes yet (no dot).
            readonly property var rows: view.periods.map(p => ({ from: p.from, to: p.to, label: p.label, partial: !!p.partial,
                                          minutes: p.minutes === null || p.minutes === undefined ? null : Number(p.minutes),
                                          floor: p.floor, target: p.target, colour: p.colour, over: p.over }))
            series: ({ name: "", unit: "min", rollup: "sum", points: rows.map(r => ({ day: r.from, value: r.minutes })) })
            pointColours: rows.map(r => view.tint(r.colour, r.over))
            targets: rows.map(r => r.target === null || r.target === undefined ? null : Number(r.target))
            floors: rows.map(r => r.floor === null || r.floor === undefined ? null : Number(r.floor))
            showSummary: false
            axisFormat: v => view.minutesText(v)
            valueFormat: v => view.win.durationText(Math.round(v))
            selectable: true
            selectedIndex: view.selected ? view.selected.index : -1
            onPointClicked: index => view.selectBar(rows[index], index)
            onPointDoubleClicked: index => { if (rows[index].from === rows[index].to) view.openDay(rows[index].from) }
            xLabelOf: function(point, index) {
                var n = rows.length
                var every = n <= 10 ? 1 : Math.ceil(n / 10)
                return index % every === 0 ? view.barLabel(rows[index]) : ""
            }
            tooltipOf: function(index) {
                var row = rows[index]
                var parts = [view.barText(row), row.minutes === null ? qsTr("not yet") : view.win.durationText(row.minutes)]
                if (row.target !== null && row.target !== undefined)
                    parts.push(qsTr("standard %1").arg(view.win.durationText(Math.round(row.target))))
                if (row.floor !== null && row.floor !== undefined)
                    parts.push(qsTr("floor %1").arg(view.win.durationText(Math.round(row.floor))))
                if (row.colour) parts.push(GoalText.stateText(row.over ? "over" : row.colour))
                return parts.join("  ·  ")
            }
            tableHeads: [(view.series || {}).interval === "week" ? qsTr("WEEK") : (view.series || {}).interval === "month" ? qsTr("MONTH") : qsTr("DAY"),
                   qsTr("TIME"), qsTr("FLOOR"), qsTr("STANDARD")]
            tableOf: function(point, index) {
                var row = rows[index]
                return [view.barLabel(row), row.minutes === null ? "—" : view.win.formatMinutes(row.minutes),
                        row.floor === null || row.floor === undefined ? "—" : view.win.formatMinutes(Math.round(row.floor)),
                        row.target === null || row.target === undefined ? "—" : view.win.formatMinutes(Math.round(row.target))]
            }
        }
        // The selected point: its goals against their tiers, its sessions (a
        // day) and its hour of day.
        Rectangle {
            id: details
            objectName: "horizonBucketDetails"
            visible: !!view.selected
            Layout.fillWidth: true
            implicitHeight: detailsColumn.implicitHeight + 24
            radius: 6
            color: "transparent"
            border.color: view.win.border
            readonly property var sel: view.selected || { from: "", to: "" }
            readonly property var hours: (view.bucket || {}).by_hour || []
            readonly property var sessions: (view.bucket || {}).sessions || []
            ColumnLayout {
                id: detailsColumn
                x: 12
                y: 12
                width: parent.width - 24
                spacing: 8
                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        objectName: "horizonBucketTitle"
                        Layout.fillWidth: true
                        text: details.sel.from ? view.barText(details.sel) : ""
                        textFormat: Text.PlainText
                        color: view.win.text
                        font.pixelSize: 14
                        font.weight: Font.DemiBold
                    }
                    Label {
                        text: details.sel.from === details.sel.to ? qsTr("double-click opens the day  ·  Esc clears") : qsTr("Esc clears")
                        color: view.win.muted
                        font.pixelSize: 11
                    }
                    AppButton {
                        objectName: "horizonBucketClear"
                        win: view.win
                        text: "×"
                        implicitWidth: 32
                        Accessible.name: qsTr("Clear the selected bucket")
                        onClicked: view.clearSelection()
                    }
                }
                EmptyLine {
                    visible: view.goals.length === 0
                    text: qsTr("No goal of this horizon is live then.")
                }
                Repeater {
                    model: details.sel.from ? view.goals : []
                    GoalMeter {
                        required property var modelData
                        required property int index
                        objectName: "horizonBucketGoal_" + modelData.id
                        win: view.win
                        goal: view.pointGoal(modelData, index, details.sel.from, details.sel.to)
                    }
                }
                EmptyLine {
                    objectName: "horizonBucketLoading"
                    visible: !view.bucket
                    text: qsTr("Loading…")
                }
                SessionList {
                    objectName: "horizonBucketSessions"
                    visible: !!view.bucket && details.sel.from === details.sel.to && details.sessions.length > 0
                    rows: details.sessions
                }
                EmptyLine {
                    objectName: "horizonBucketNoSessions"
                    visible: !!view.bucket && details.sel.from === details.sel.to && details.sessions.length === 0
                    text: qsTr("No session counted that day.")
                }
                EmptyLine {
                    objectName: "horizonBucketNoHours"
                    visible: !!view.bucket && !details.hours.some(h => Number(h.minutes) > 0)
                    text: qsTr("No timed session then.")
                }
                LineChart {
                    objectName: "horizonBucketHours"
                    visible: !!view.bucket && details.hours.some(h => Number(h.minutes) > 0)
                    Layout.fillWidth: true
                    Layout.preferredHeight: 170
                    win: view.win
                    tip: view.tip
                    border.color: "transparent"
                    color: "transparent"
                    asLine: true
                    lineColour: view.win.neutralMark
                    dotRadius: 3.5
                    series: ({ name: qsTr("Hour of day"), unit: "min", rollup: "sum",
                               points: details.hours.map(h => ({ day: String(h.hour), value: Number(h.minutes || 0) })) })
                    pointColours: details.hours.map(h => view.win.neutralMark)
                    showSummary: false
                    axisFormat: v => view.minutesText(v)
                    xLabelOf: (p, index) => index % 3 === 0 ? String(p.day).padStart(2, "0") : ""
                    tooltipOf: index => String(details.hours[index].hour).padStart(2, "0") + ":00  ·  " + view.win.durationText(Number(details.hours[index].minutes || 0))
                    tableHeads: [qsTr("HOUR"), qsTr("TIME")]
                    tableOf: p => [String(p.day).padStart(2, "0") + ":00", view.win.formatMinutes(p.value)]
                }
            }
        }
    }

    // 2. Each goal's period totals against its target.
    ReportSection {
        objectName: "horizonTrendSection"
        visible: !!view.series
        win: view.win
        title: qsTr("Goals")
        detail: view.dayView ? qsTr("that day against floor, standard and ceiling") : qsTr("each period against its standard")
        EmptyLine {
            objectName: "horizonTrendEmpty"
            visible: view.goals.length === 0
            text: qsTr("No goal of this horizon is live in this range.")
        }
        // Day: each goal's meter for that day (its period containing it).
        ColumnLayout {
            objectName: "horizonDayGoals"
            visible: view.dayView && view.goals.length > 0
            Layout.fillWidth: true
            spacing: 10
            Repeater {
                model: view.dayView ? view.goals : []
                GoalMeter {
                    required property var modelData
                    required property int index
                    win: view.win
                    goal: view.pointGoal(modelData, index, String(view.shownRange.from || ""), String(view.shownRange.to || ""))
                }
            }
        }
        // Every goal's periods as a line (a lone period shows its value and
        // its labelled standard); a dot selects the bucket it falls in.
        GridLayout {
            visible: !view.dayView
            Layout.fillWidth: true
            columns: view.width > 900 ? 2 : 1
            columnSpacing: 12
            rowSpacing: 12
            Repeater {
                model: view.dayView ? [] : view.goals
                LineChart {
                    id: trend
                    required property var modelData
                    required property int index
                    // The server's points (goal_buckets, in the order of goals).
                    readonly property var buckets: view.goalBuckets[index] || {}
                    readonly property var rows: buckets.points || []
                    readonly property var own: modelData.periods || []
                    readonly property int reached: own.filter(p => GoalText.reached(p.state)).length
                    readonly property int bucketIndex: view.selected && rows.length
                        ? rows.findIndex(r => r.from <= view.selected.to && r.to >= view.selected.from) : -1
                    objectName: "horizonTrend_" + modelData.id
                    Layout.fillWidth: true
                    Layout.preferredHeight: 170
                    win: view.win
                    tip: view.tip
                    border.color: "transparent"
                    asLine: true
                    weekly: true
                    lineColour: view.win.neutralMark
                    dotRadius: 3.5
                    targetColour: "#c4c0b8"
                    series: ({
                        name: String(buckets.label || modelData.counts_text || "") + "  ·  " + GoalText.periodText(modelData, qsTr("day"), qsTr("week"), qsTr("month")),
                        unit: modelData.metric_id ? "" : "min",
                        rollup: "sum",
                        points: rows.map(p => ({ day: p.from, value: p.value === null || p.value === undefined ? null : Number(p.value) }))
                    })
                    targets: rows.map(p => p.target === null || p.target === undefined ? null : Number(p.target))
                    floors: rows.map(p => p.floor === null || p.floor === undefined ? null : Number(p.floor))
                    pointColours: rows.map(p => view.win.stateTint(p.state, String(view.win.muted)))
                    summaryText: own.length === 0 ? qsTr("no period yet")
                        : rows.length === 1 ? qsTr("1 period so far (%1)").arg(view.spanText(rows[0].from, rows[0].to))
                        : qsTr("%1 of %2 reached").arg(reached).arg(own.length)
                    labelOf: p => view.shortDay(p.day)
                    axisFormat: modelData.metric_id ? null : (v => view.minutesText(v))
                    valueFormat: v => GoalText.amount(view.win, modelData, v)
                    selectable: true
                    selectedIndex: bucketIndex
                    onPointClicked: index => {
                        var r = rows[index]
                        var at = view.periods.findIndex(p => p.from <= r.from && p.to >= r.from)
                        if (at >= 0) view.selectBar(view.periods[at], at)
                    }
                    onPointDoubleClicked: index => { if (rows[index].from === rows[index].to) view.openDay(rows[index].from) }
                    tooltipOf: index => {
                        var r = rows[index]
                        var parts = [view.spanText(r.from, r.to), GoalText.amount(view.win, modelData, r.value)]
                        if (r.target !== null && r.target !== undefined) parts.push(qsTr("standard %1").arg(GoalText.amount(view.win, modelData, r.target)))
                        if (r.floor !== null && r.floor !== undefined) parts.push(qsTr("floor %1").arg(GoalText.amount(view.win, modelData, r.floor)))
                        if (r.state) parts.push(GoalText.stateText(r.state))
                        return parts.join("  ·  ")
                    }
                }
            }
        }
    }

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
