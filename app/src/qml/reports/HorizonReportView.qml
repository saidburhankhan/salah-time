import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// One horizon's report page (report.series): a Week / Month / All switch
// (All: one block of the horizon at a time) with previous / next, then
// 1. hours per day (Week) or per week (Month, All) coloured by state with the
//    floor and standard ticks, 2. each goal's period totals against its
//    target, 3. the day-colour strip, 4. minutes by hour of day of the
//    sessions its goals count, 5. checkpoints, outcome tests and reviews.
// Every section is always there; one without data says so in one line.
ColumnLayout {
    id: view
    objectName: "horizonReportView"
    property var win
    property var tip
    property string horizonId: ""
    // The horizon as the cards list it, until the series arrives.
    property var listed: ({})
    // "week" | "month" | "all"
    property string range: "week"
    // The shown period: a Monday (week), the first of a month (month) or a
    // block number (all); "" is the current one.
    property string anchor: ""
    readonly property var series: {
        var s = backend.horizonSeries || {}
        var asked = s._request || {}
        return asked.horizon_id === horizonId && asked.from === bounds.from && asked.to === bounds.to
            && asked.interval === bounds.interval ? s : null
    }
    readonly property var horizon: series && series.horizon ? series.horizon : listed
    readonly property string today: backend.todayDay
    // The horizon's last day to look at: today, or its end.
    // The dates come from the listed horizon (the series' own copy would
    // make the range depend on its own answer).
    readonly property string lastSeen: {
        var end = String(listed.ended_on || "")
        var fixed = String(listed.ends_on || "")
        var last = today
        if (end && end < last) last = end
        if (fixed && fixed < last) last = fixed
        return last
    }
    readonly property int blockDays: Number(listed.effective_block_days || listed.block_days || 100)
    readonly property var bounds: computeBounds(range, anchor)
    readonly property var periods: series ? series.periods || [] : []
    readonly property var goals: series ? series.goals || [] : []
    readonly property var reviews: (backend.checkpointReviews || []).filter(r => String(r.horizon_id) === horizonId)
    signal back()
    spacing: 14

    function parse(iso) {
        var p = String(iso).split("-")
        return new Date(Number(p[0]), Number(p[1]) - 1, Number(p[2] || 1))
    }
    function addDays(iso, n) { var d = parse(iso); return win.iso(new Date(d.getFullYear(), d.getMonth(), d.getDate() + n)) }
    function monday(iso) { var d = parse(iso); return addDays(iso, -((d.getDay() + 6) % 7)) }
    function dayCount(a, b) { return Math.round((parse(b) - parse(a)) / 86400000) }
    // The block of `iso` (1 before Day 1).
    function blockOf(iso) {
        var start = String(listed.start_day || iso)
        return iso < start ? 1 : Math.floor(dayCount(start, iso) / blockDays) + 1
    }
    function currentAnchor(kind) {
        var at = lastSeen && listed.start_day && lastSeen < String(listed.start_day) ? String(listed.start_day) : lastSeen
        if (!at) return ""
        if (kind === "week") return monday(at)
        if (kind === "month") return at.slice(0, 7) + "-01"
        return String(blockOf(at))
    }
    function computeBounds(kind, key) {
        var k = key || currentAnchor(kind)
        if (!k) return { from: "", to: "", interval: "day" }
        if (kind === "week") return { from: k, to: addDays(k, 6), interval: "day" }
        if (kind === "month") {
            var d = parse(k)
            return { from: k, to: win.iso(new Date(d.getFullYear(), d.getMonth() + 1, 0)), interval: "week" }
        }
        var from = addDays(String(listed.start_day || today), (Number(k) - 1) * blockDays)
        var to = addDays(from, blockDays - 1)
        if (listed.ends_on && String(listed.ends_on) < to) to = String(listed.ends_on)
        return { from: from, to: to, interval: "week" }
    }
    function shownKey() { return anchor || currentAnchor(range) }
    function canStep(amount) {
        var b = bounds
        if (!b.from) return false
        if (amount < 0) return b.from > String(listed.start_day || "")
        return b.to < lastSeen
    }
    function step(amount) {
        if (!canStep(amount)) return
        var k = shownKey()
        if (range === "week") anchor = addDays(k, 7 * amount)
        else if (range === "month") { var d = parse(k); anchor = win.iso(new Date(d.getFullYear(), d.getMonth() + amount, 1)) }
        else anchor = String(Number(k) + amount)
    }
    function setRange(kind) {
        range = kind
        anchor = ""
    }
    function load() {
        var b = bounds
        if (visible && horizonId && b.from) backend.loadHorizonSeries(horizonId, b.from, b.to, b.interval)
    }
    function periodText() {
        var b = bounds
        if (!b.from) return ""
        if (range === "month") return Qt.locale("en_US").toString(parse(b.from), "MMMM yyyy")
        var text = win.dateLabel(b.from) + " – " + win.dateLabel(b.to)
        return range === "all" ? qsTr("Block %1").arg(shownKey()) + "  ·  " + text : text
    }
    function tint(colour, over) { return colour ? ReportText.dayTint(colour, over, win.muted) : "#4a4740" }
    function shortDay(iso) { return Qt.locale("en_US").toString(parse(iso), "d MMM") }

    onBoundsChanged: load()
    onHorizonIdChanged: load()
    onVisibleChanged: { load(); if (visible) backend.loadCheckpointPending() }
    Component.onCompleted: { load(); backend.loadCheckpointPending() }

    component EmptyLine: Label {
        Layout.fillWidth: true
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: view.win.muted
        font.pixelSize: 13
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
        Repeater {
            model: [{ id: "week", name: qsTr("Week") }, { id: "month", name: qsTr("Month") }, { id: "all", name: qsTr("All") }]
            ChoiceChip {
                required property var modelData
                objectName: "horizonRange_" + modelData.id
                win: view.win
                text: modelData.name
                selected: view.range === modelData.id
                onClicked: view.setRange(modelData.id)
            }
        }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        AppButton {
            objectName: "horizonReportPrev"
            win: view.win
            text: "‹"
            Accessible.name: qsTr("Previous")
            implicitWidth: 42
            enabled: view.canStep(-1)
            onClicked: view.step(-1)
        }
        Label {
            objectName: "horizonReportPeriod"
            Layout.preferredWidth: 340
            horizontalAlignment: Text.AlignHCenter
            text: view.periodText()
            textFormat: Text.PlainText
            color: view.win.text
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        AppButton {
            objectName: "horizonReportNext"
            win: view.win
            text: "›"
            Accessible.name: qsTr("Next")
            implicitWidth: 42
            enabled: view.canStep(1)
            onClicked: view.step(1)
        }
        ChoiceChip {
            objectName: "horizonReportCurrent"
            win: view.win
            text: qsTr("Current")
            selected: view.anchor === ""
            onClicked: view.anchor = ""
        }
        Item { Layout.fillWidth: true }
        Label {
            visible: !!view.series
            text: qsTr("%1 counted").arg(view.win.durationText(Number((view.series || {}).minutes || 0)))
            textFormat: Text.PlainText
            color: view.win.muted
            font.pixelSize: 13
        }
    }
    EmptyLine {
        objectName: "horizonReportLoading"
        visible: !view.series
        text: backend.offlineMode ? qsTr("Connect to the daemon to view the report.") : qsTr("Loading report…")
    }

    // 1. Hours per day or per week.
    ReportSection {
        id: hoursSection
        objectName: "horizonHoursSection"
        visible: !!view.series
        win: view.win
        title: view.bounds.interval === "day" ? qsTr("Hours per day") : qsTr("Hours per week")
        detail: qsTr("coloured by state  ·  ticks: floor and standard")
        readonly property bool empty: !view.periods.some(p => Number(p.minutes) > 0 || p.target !== null && p.target !== undefined)
        EmptyLine {
            objectName: "horizonHoursEmpty"
            visible: hoursSection.empty
            text: qsTr("No time counted toward this horizon's goals in this range.")
        }
        DayColumnChart {
            objectName: "horizonHoursChart"
            visible: !hoursSection.empty
            Layout.fillWidth: true
            Layout.preferredHeight: 250
            win: view.win
            tip: view.tip
            title: ""
            showLines: true
            border.color: "transparent"
            days: view.periods.map(p => ({ day: p.from, to: p.to, minutes: Number(p.minutes || 0), planned_minutes: 0,
                                           floor: p.floor, target: p.target, colour: p.colour, over: p.over }))
            barColour: row => view.tint(row.colour, row.over)
            legend: [{ color: view.win.text, text: qsTr("standard"), line: true }, { color: view.win.muted, text: qsTr("floor"), line: true }]
            labelOf: function(row, index) {
                if (view.bounds.interval === "day") return Qt.locale("en_US").toString(view.parse(row.day), "ddd d")
                var n = view.periods.length
                var every = n <= 6 ? 1 : n <= 12 ? 2 : 3
                return index % every === 0 ? view.shortDay(row.day) : ""
            }
            tooltipOf: function(row) {
                var when = row.day === row.to ? view.win.dateLabel(row.day) : view.win.dateLabel(row.day) + " – " + view.win.dateLabel(row.to)
                var parts = [when, view.win.durationText(row.minutes)]
                if (row.target !== null && row.target !== undefined)
                    parts.push(qsTr("standard %1").arg(view.win.durationText(Math.round(row.target))))
                if (row.floor !== null && row.floor !== undefined)
                    parts.push(qsTr("floor %1").arg(view.win.durationText(Math.round(row.floor))))
                if (row.colour) parts.push(GoalText.stateText(row.over ? "over" : row.colour))
                return parts.join("  ·  ")
            }
            tableHeads: [view.bounds.interval === "day" ? qsTr("DAY") : qsTr("WEEK OF"), qsTr("TIME"), qsTr("FLOOR"), qsTr("STANDARD")]
            tableOf: row => [view.win.dateLabel(row.day), view.win.formatMinutes(row.minutes),
                             row.floor === null || row.floor === undefined ? "—" : view.win.formatMinutes(Math.round(row.floor)),
                             row.target === null || row.target === undefined ? "—" : view.win.formatMinutes(Math.round(row.target))]
        }
    }

    // 2. Each goal's period totals against its target.
    ReportSection {
        objectName: "horizonTrendSection"
        visible: !!view.series
        win: view.win
        title: qsTr("Goals")
        detail: qsTr("each period against its standard")
        EmptyLine {
            objectName: "horizonTrendEmpty"
            visible: view.goals.length === 0
            text: qsTr("No goal of this horizon is live in this range.")
        }
        GridLayout {
            Layout.fillWidth: true
            columns: view.width > 900 ? 2 : 1
            columnSpacing: 12
            rowSpacing: 12
            Repeater {
                model: view.goals
                LineChart {
                    id: trend
                    required property var modelData
                    readonly property var rows: modelData.periods || []
                    readonly property int reached: rows.filter(p => GoalText.reached(p.state)).length
                    objectName: "horizonTrend_" + modelData.id
                    Layout.fillWidth: true
                    Layout.preferredHeight: 170
                    win: view.win
                    border.color: "transparent"
                    asLine: true
                    weekly: true
                    series: ({
                        name: GoalText.scopeText(modelData) + "  ·  " + GoalText.periodText(modelData, qsTr("day"), qsTr("week"), qsTr("month"))
                            + (modelData.kind ? "  ·  " + ReportText.kindText(modelData.kind) : ""),
                        unit: modelData.metric_id ? "" : "min",
                        rollup: "sum",
                        points: rows.map(p => ({ day: p.from, value: p.value === null || p.value === undefined ? null : Number(p.value) }))
                    })
                    targets: rows.map(p => Number(p.target))
                    pointColours: rows.map(p => GoalText.stateTint(p.state, String(view.win.muted)))
                    summaryText: rows.length ? qsTr("%1 of %2 reached").arg(reached).arg(rows.length) : qsTr("no period yet")
                    labelOf: p => view.shortDay(p.day)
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
        readonly property var marks: {
            var byDate = {}
            for (var d of (view.series || {}).days || []) byDate[d.date] = d
            var out = []
            var b = view.bounds
            if (!b.from) return out
            var last = b.to < view.lastSeen ? b.to : view.lastSeen
            for (var day = b.from; day <= last; day = view.addDays(day, 1)) out.push(byDate[day] || { date: day, colour: null, running: false })
            return out
        }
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
            readonly property int size: view.bounds.interval === "day" ? 22 : 12
            Repeater {
                model: stripSection.marks
                ColourDot {
                    required property var modelData
                    win: view.win
                    square: true
                    size: strip.size
                    colour: modelData.colour || null
                    over: !!modelData.over
                    opacity: modelData.running === false ? 0.35 : 1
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
        DayColumnChart {
            objectName: "horizonHourChart"
            visible: !hourSection.empty
            Layout.fillWidth: true
            Layout.preferredHeight: 200
            win: view.win
            tip: view.tip
            legend: []
            border.color: "transparent"
            days: hourSection.hours.map(h => ({ day: h.hour, minutes: Number(h.minutes || 0), planned_minutes: 0 }))
            barColour: row => view.win.selectedBorder
            labelOf: (row, index) => index % 3 === 0 ? String(row.day).padStart(2, "0") : ""
            tooltipOf: row => String(row.day).padStart(2, "0") + ":00  ·  " + view.win.durationText(row.minutes)
            tableHeads: [qsTr("HOUR"), qsTr("TIME")]
            tableOf: row => [String(row.day).padStart(2, "0") + ":00", view.win.formatMinutes(row.minutes)]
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
