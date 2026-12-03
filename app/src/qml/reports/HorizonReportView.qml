import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// One horizon's report page (report.series): a Day / Week / Month / Block /
// All / Custom range switch with previous / next (by the range's own length,
// inside the horizon) and a separate Show by switch (Hour / Day / Week /
// Month: Day range by hour; Week by day; Month by day or week; Block, All and
// Custom by day, week or month), then
// 1. hours per bucket as a line chart (statistics/LineChart: one dot per
//    bucket in its state colour, floor and standard as dashed stepped lines;
//    Day: that day's sessions instead); a clicked dot selects its bucket and its details
//    (goals against tiers, sessions of a day, hour of day) open under the
//    chart; a second click or Esc clears it, a double click on a day opens
//    that Day, 2. each goal's period totals against its target (Day: each
//    goal's meter for that day), 3. the day-colour strip, 4. minutes by hour
//    of day of the sessions its goals count, 5. checkpoints, outcome tests
//    and reviews.
// Default buckets: Week and Month by day, Block by week, All by month past a
// year; otherwise (All, Custom) by day up to 62 days, by week up to 366, else
// by month. Every section is always there; one without data says so in one
// line. The range, position and Show by are kept per horizon by the Reports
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
    // The shown period: a day (day), a Monday (week), the first of a month
    // (month) or a block number (block); "" is the current one.
    property string anchor: ""
    // Custom: the chosen days, clipped to the horizon when read.
    property string customFrom: ""
    property string customTo: ""
    // The user's Show by ("hour" | "day" | "week" | "month"); "" or one the
    // range does not allow is the range's default.
    property string groupBy: ""
    // The selected bucket {from, to, index}, or null.
    property var selected: null
    readonly property var series: {
        var s = backend.horizonSeries || {}
        var asked = s._request || {}
        return asked.horizon_id === horizonId && asked.from === bounds.from && asked.to === bounds.to
            && asked.interval === bounds.interval ? s : null
    }
    readonly property var horizon: series && series.horizon ? series.horizon : listed
    readonly property string today: backend.todayDay
    readonly property string startDay: String(listed.start_day || "")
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
    // The last day a range may reach: lastSeen, or Day 1 before the start.
    readonly property string limitDay: startDay && lastSeen < startDay ? startDay : lastSeen
    readonly property int blockDays: Number(listed.effective_block_days || listed.block_days || 100)
    readonly property var span: computeBounds(range, anchor, customFrom, customTo)
    readonly property var showByChoices: validShowBy(range)
    readonly property string showBy: showByChoices.indexOf(groupBy) >= 0 ? groupBy
        : defaultShowBy(range, span.from ? dayCount(span.from, span.to) + 1 : 0)
    readonly property var bounds: ({ from: span.from, to: span.to, interval: showBy === "hour" ? "day" : showBy })
    // The selected bucket's own read (its hours, its sessions for a day).
    readonly property var bucket: {
        var b = backend.horizonBucket || {}
        var asked = b._request || {}
        return selected && asked.horizon_id === horizonId && asked.from === selected.from && asked.to === selected.to ? b : null
    }
    readonly property bool dayView: range === "day"
    readonly property var periods: series ? series.periods || [] : []
    readonly property var goals: series ? series.goals || [] : []
    readonly property var reviews: (backend.checkpointReviews || []).filter(r => String(r.horizon_id) === horizonId)
    signal back()
    // The range and position to keep for this horizon.
    signal remember(string id, var saved)
    spacing: 14

    function parse(iso) {
        var p = String(iso).split("-")
        return new Date(Number(p[0]), Number(p[1]) - 1, Number(p[2] || 1))
    }
    function addDays(iso, n) { var d = parse(iso); return win.iso(new Date(d.getFullYear(), d.getMonth(), d.getDate() + n)) }
    function monday(iso) { var d = parse(iso); return addDays(iso, -((d.getDay() + 6) % 7)) }
    function dayCount(a, b) { return Math.round((parse(b) - parse(a)) / 86400000) }
    function minDay(a, b) { return a < b ? a : b }
    function maxDay(a, b) { return a > b ? a : b }
    // A day kept inside the horizon: its start .. limitDay.
    function clip(iso) {
        var d = String(iso)
        if (startDay && d < startDay) d = startDay
        if (limitDay && d > limitDay) d = limitDay
        return d
    }
    // Bars for a range of `days` days.
    function granularity(days) { return days <= 62 ? "day" : days <= 366 ? "week" : "month" }
    function validShowBy(kind) {
        if (kind === "day") return ["hour"]
        if (kind === "week") return ["day"]
        if (kind === "month") return ["day", "week"]
        return ["day", "week", "month"]
    }
    function defaultShowBy(kind, days) {
        if (kind === "day") return "hour"
        if (kind === "week" || kind === "month") return "day"
        if (kind === "block") return "week"
        return granularity(days)
    }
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
    // The block of `iso` (1 before Day 1).
    function blockOf(iso) {
        var start = startDay || iso
        return iso < start ? 1 : Math.floor(dayCount(start, iso) / blockDays) + 1
    }
    function currentAnchor(kind) {
        var at = limitDay
        if (!at) return ""
        if (kind === "day") return at
        if (kind === "week") return monday(at)
        if (kind === "month") return at.slice(0, 7) + "-01"
        if (kind === "block") return String(blockOf(at))
        return ""
    }
    // The default custom range: the last 30 days through limitDay.
    function defaultCustom() {
        if (!limitDay) return { from: "", to: "" }
        return { from: clip(addDays(limitDay, -29)), to: limitDay }
    }
    function computeBounds(kind, key, cFrom, cTo) {
        if (!limitDay) return { from: "", to: "", interval: "day" }
        if (kind === "all") {
            var first = startDay || limitDay
            return { from: first, to: limitDay, interval: granularity(dayCount(first, limitDay) + 1) }
        }
        if (kind === "custom") {
            var fallback = defaultCustom()
            var a = clip(cFrom || fallback.from), b = clip(cTo || fallback.to)
            if (b < a) { var t = a; a = b; b = t }
            return { from: a, to: b, interval: granularity(dayCount(a, b) + 1) }
        }
        var k = key || currentAnchor(kind)
        if (!k) return { from: "", to: "", interval: "day" }
        if (kind === "day") return { from: k, to: k, interval: "day" }
        if (kind === "week") return { from: k, to: addDays(k, 6), interval: "day" }
        if (kind === "month") {
            var d = parse(k)
            return { from: k, to: win.iso(new Date(d.getFullYear(), d.getMonth() + 1, 0)), interval: "day" }
        }
        var from = addDays(startDay || today, (Number(k) - 1) * blockDays)
        var to = addDays(from, blockDays - 1)
        if (listed.ends_on && String(listed.ends_on) < to) to = String(listed.ends_on)
        return { from: from, to: to, interval: granularity(dayCount(from, to) + 1) }
    }
    function shownKey() { return anchor || currentAnchor(range) }
    function canStep(amount) {
        var b = bounds
        if (!b.from || range === "all") return false
        if (amount < 0) return b.from > startDay
        return b.to < limitDay
    }
    function step(amount) {
        if (!canStep(amount)) return
        if (range === "custom") {
            var b = bounds
            var length = dayCount(b.from, b.to) + 1
            var from = addDays(b.from, length * amount)
            var to = addDays(b.to, length * amount)
            // Kept inside the horizon, with its length where it fits.
            if (amount > 0 && to > limitDay) { to = limitDay; from = clip(addDays(to, 1 - length)) }
            if (amount < 0 && startDay && from < startDay) { from = startDay; to = clip(addDays(from, length - 1)) }
            customFrom = from
            customTo = to
            return
        }
        var k = shownKey()
        if (range === "day") anchor = addDays(k, amount)
        else if (range === "week") anchor = addDays(k, 7 * amount)
        else if (range === "month") { var d = parse(k); anchor = win.iso(new Date(d.getFullYear(), d.getMonth() + amount, 1)) }
        else anchor = String(Number(k) + amount)
    }
    function setRange(kind) {
        if (kind === "custom" && !customFrom) {
            var c = defaultCustom()
            customFrom = c.from
            customTo = c.to
        }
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
        if (selected && selected.from === row.day && selected.to === row.to) return clearSelection()
        selected = { from: String(row.day), to: String(row.to), index: index }
        backend.loadHorizonBucket(horizonId, selected.from, selected.to)
    }
    // Esc (Main's closeTopOverlay) and the × clear it; true when one was.
    function clearSelection() {
        if (!selected) return false
        selected = null
        backend.clearHorizonBucket()
        return true
    }
    // Custom from the two date fields; false when either is not a date.
    function applyCustom(from, to) {
        var a = String(from).trim(), b = String(to).trim()
        if (!/^\d{4}-\d{2}-\d{2}$/.test(a) || !/^\d{4}-\d{2}-\d{2}$/.test(b) || isNaN(parse(a)) || isNaN(parse(b))) return false
        if (b < a) { var t = a; a = b; b = t }
        customFrom = clip(a)
        customTo = clip(b)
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
        var b = bounds
        if (visible && horizonId && b.from) backend.loadHorizonSeries(horizonId, b.from, b.to, b.interval)
    }
    function periodText() {
        var b = bounds
        if (!b.from) return ""
        if (range === "day") return win.dateLabel(b.from)
        if (range === "month") return Qt.locale("en_US").toString(parse(b.from), "MMMM yyyy")
        var text = win.dateLabel(b.from) + " – " + win.dateLabel(b.to)
        var days = qsTr("%1 days").arg(dayCount(b.from, b.to) + 1)
        if (range === "block") return qsTr("Block %1").arg(shownKey()) + "  ·  " + text
        if (range === "all" || range === "custom") return text + "  ·  " + days
        return text
    }
    function intervalName(interval) {
        return interval === "month" ? qsTr("month") : interval === "week" ? qsTr("week") : qsTr("day")
    }
    function showByName(choice) {
        return choice === "hour" ? qsTr("Hour") : choice === "day" ? qsTr("Day") : choice === "week" ? qsTr("Week") : qsTr("Month")
    }
    // A bucket cut by the range edge (a week under 7 days, a month not whole).
    function partial(row) {
        var interval = bounds.interval
        if (interval === "week") return dayCount(row.day, row.to) + 1 < 7
        if (interval === "month") {
            var d = parse(row.day)
            return Number(row.day.slice(8, 10)) !== 1
                || row.to !== win.iso(new Date(d.getFullYear(), d.getMonth() + 1, 0))
        }
        return false
    }
    // A week by its Monday-first range: "30 Nov–6 Dec" ("1–7 Dec" stays
    // "1 Dec–7" short, with more than 6 buckets).
    function weekLabel(from, to, short) {
        var en = Qt.locale("en_US")
        // Short drops the second month only when it is the same one.
        var end = short && from.slice(0, 7) === to.slice(0, 7) ? en.toString(parse(to), "d") : en.toString(parse(to), "d MMM")
        return en.toString(parse(from), "d MMM") + "–" + end
    }
    function tint(colour, over) { return colour ? ReportText.dayTint(colour, over, win.muted) : "#4a4740" }
    function shortDay(iso) { return Qt.locale("en_US").toString(parse(iso), "d MMM") }
    function barLabel(row) {
        var interval = bounds.interval
        var mark = partial(row) ? "*" : ""
        if (interval === "month") return Qt.locale("en_US").toString(parse(row.day), "MMM yy") + mark
        if (interval === "week") return weekLabel(row.day, row.to, periods.length > 6) + mark
        if (periods.length <= 10) return Qt.locale("en_US").toString(parse(row.day), "ddd d")
        return shortDay(row.day)
    }
    // The bucket's span in words, for the tooltip and the details title.
    function barText(from, to) {
        if (from === to) return win.dateLabel(from)
        var text = win.dateLabel(from) + " – " + win.dateLabel(to)
        if (bounds.interval === "week" && dayCount(from, to) + 1 < 7)
            text += "  ·  " + qsTr("partial week (%1 of 7 days)").arg(dayCount(from, to) + 1)
        return text
    }
    // A goal's trend points: its periods, or, when they are shorter than
    // the buckets (a day goal on week or month buckets), an at-least minutes
    // goal's totals per bucket against its summed standard and floor.
    function trendRows(goal) {
        var own = goal.periods || []
        var rank = { day: 1, week: 2, month: 3 }
        if (goal.metric_id || goal.direction === "at_most" || (rank[goal.period] || 0) >= (rank[bounds.interval] || 0))
            return own
        var out = []
        for (var bar of periods) {
            var inside = own.filter(p => p.from >= bar.from && p.from <= bar.to)
            if (!inside.length) continue
            var value = 0, target = 0, floor = 0
            for (var p of inside) {
                value += Number(p.value || 0)
                target += Number(p.target || 0)
                floor += Number(p.floor === null || p.floor === undefined ? p.target : p.floor)
            }
            out.push({ from: bar.from, to: bar.to, value: value, target: target, floor: floor,
                       state: value >= target ? "green" : value >= floor ? "yellow" : "red" })
        }
        return out
    }
    // A goal at one of its periods (its tiers and value then).
    function periodGoal(goal, p) {
        return Object.assign({}, goal, {
            floor: p.floor, target: p.target, ceiling: p.ceiling,
            progress: { from: p.from, to: p.to, value: p.value, state: p.state }
        })
    }
    // A goal as it stood on the shown day: its period containing that day.
    function dayGoal(goal) {
        var day = bounds.from
        var p = (goal.periods || []).find(r => r.from <= day && r.to >= day)
        if (!p) return Object.assign({}, goal, { progress: { from: day, to: day, value: 0, state: "none" } })
        return periodGoal(goal, p)
    }
    // A goal over a selected bar: its one period there, its periods inside
    // it summed (value and tiers), else the longer period around it.
    function bucketGoal(goal, from, to) {
        var own = goal.periods || []
        var inside = own.filter(p => p.from >= from && p.to <= to)
        if (inside.length === 1) return periodGoal(goal, inside[0])
        if (inside.length > 1 && !goal.metric_id) {
            var sum = { from: from, to: to, value: 0, floor: 0, target: 0, ceiling: 0 }
            var ceilings = true
            for (var p of inside) {
                sum.value += Number(p.value || 0)
                sum.target += Number(p.target || 0)
                sum.floor += Number(p.floor === null || p.floor === undefined ? p.target : p.floor)
                if (p.ceiling === null || p.ceiling === undefined) ceilings = false
                else sum.ceiling += Number(p.ceiling)
            }
            if (!ceilings) sum.ceiling = null
            var atMost = goal.direction === "at_most"
            sum.state = atMost ? (sum.value <= sum.target ? "green" : "red")
                : sum.ceiling !== null && sum.value > sum.ceiling ? "over"
                : sum.value >= sum.target ? "green" : sum.value >= sum.floor ? "yellow" : "red"
            return periodGoal(goal, sum)
        }
        var around = own.find(p => p.from <= from && p.to >= to) || own.find(p => p.from <= to && p.to >= from)
        if (around) return periodGoal(goal, around)
        return Object.assign({}, goal, { progress: { from: from, to: to, value: 0, state: "none" } })
    }

    onBoundsChanged: { clearSelection(); load() }
    onHorizonIdChanged: load()
    onRangeChanged: remember(horizonId, snapshot())
    onAnchorChanged: remember(horizonId, snapshot())
    onCustomFromChanged: remember(horizonId, snapshot())
    onCustomToChanged: remember(horizonId, snapshot())
    onGroupByChanged: remember(horizonId, snapshot())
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
            visible: view.range !== "all"
            win: view.win
            text: "›"
            Accessible.name: qsTr("Next")
            implicitWidth: 42
            enabled: view.canStep(1)
            onClicked: view.step(1)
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
        // Show by: the bar size, only the sizes this range allows.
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
            text: view.bounds.from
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
            text: view.bounds.to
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
            text: view.startDay ? qsTr("Kept within %1 – %2").arg(view.win.dateLabel(view.startDay)).arg(view.win.dateLabel(view.limitDay)) : ""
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
        title: qsTr("Hours per %1").arg(view.intervalName(view.bounds.interval))
        detail: (view.bounds.interval === "day" ? "" : qsTr("* partial  ·  "))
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
            // A bucket after today has no dot yet.
            readonly property var rows: view.periods.map(p => ({ day: p.from, to: p.to, minutes: p.from > view.today ? null : Number(p.minutes || 0),
                                          floor: p.floor, target: p.target, colour: p.colour, over: p.over }))
            series: ({ name: "", unit: "min", rollup: "sum", points: rows.map(r => ({ day: r.day, value: r.minutes })) })
            pointColours: rows.map(r => view.tint(r.colour, r.over))
            targets: rows.map(r => r.target === null || r.target === undefined ? null : Number(r.target))
            floors: rows.map(r => r.floor === null || r.floor === undefined ? null : Number(r.floor))
            showSummary: false
            axisFormat: v => view.minutesText(v)
            valueFormat: v => view.win.durationText(Math.round(v))
            selectable: true
            selectedIndex: view.selected ? view.selected.index : -1
            onPointClicked: index => view.selectBar(rows[index], index)
            onPointDoubleClicked: index => { if (rows[index].day === rows[index].to) view.openDay(rows[index].day) }
            xLabelOf: function(point, index) {
                var n = rows.length
                var every = n <= 10 ? 1 : Math.ceil(n / 10)
                return index % every === 0 ? view.barLabel(rows[index]) : ""
            }
            tooltipOf: function(index) {
                var row = rows[index]
                var parts = [view.barText(row.day, row.to), row.minutes === null ? qsTr("not yet") : view.win.durationText(row.minutes)]
                if (row.target !== null && row.target !== undefined)
                    parts.push(qsTr("standard %1").arg(view.win.durationText(Math.round(row.target))))
                if (row.floor !== null && row.floor !== undefined)
                    parts.push(qsTr("floor %1").arg(view.win.durationText(Math.round(row.floor))))
                if (row.colour) parts.push(GoalText.stateText(row.over ? "over" : row.colour))
                return parts.join("  ·  ")
            }
            tableHeads: [view.bounds.interval === "day" ? qsTr("DAY") : view.bounds.interval === "week" ? qsTr("WEEK OF") : qsTr("MONTH OF"),
                   qsTr("TIME"), qsTr("FLOOR"), qsTr("STANDARD")]
            tableOf: function(point, index) {
                var row = rows[index]
                return [view.win.dateLabel(row.day), row.minutes === null ? "—" : view.win.formatMinutes(row.minutes),
                        row.floor === null || row.floor === undefined ? "—" : view.win.formatMinutes(Math.round(row.floor)),
                        row.target === null || row.target === undefined ? "—" : view.win.formatMinutes(Math.round(row.target))]
            }
        }
        // The selected bar: its goals against their tiers, its sessions (a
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
                        text: details.sel.from ? view.barText(details.sel.from, details.sel.to) : ""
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
                        objectName: "horizonBucketGoal_" + modelData.id
                        win: view.win
                        goal: view.bucketGoal(modelData, details.sel.from, details.sel.to)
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
                    win: view.win
                    goal: view.dayGoal(modelData)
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
                    readonly property var rows: view.trendRows(modelData)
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
                        name: ReportText.scopeCountsText(modelData) + "  ·  " + GoalText.periodText(modelData, qsTr("day"), qsTr("week"), qsTr("month")),
                        unit: modelData.metric_id ? "" : "min",
                        rollup: "sum",
                        points: rows.map(p => ({ day: p.from, value: p.value === null || p.value === undefined ? null : Number(p.value) }))
                    })
                    targets: rows.map(p => p.target === null || p.target === undefined ? null : Number(p.target))
                    floors: rows.map(p => p.floor === null || p.floor === undefined ? null : Number(p.floor))
                    pointColours: rows.map(p => GoalText.stateTint(p.state, String(view.win.muted)))
                    summaryText: own.length === 0 ? qsTr("no period yet")
                        : rows.length === 1 ? qsTr("1 period so far (%1)").arg(view.barText(rows[0].from, rows[0].to))
                        : qsTr("%1 of %2 reached").arg(reached).arg(own.length)
                    labelOf: p => view.shortDay(p.day)
                    axisFormat: modelData.metric_id ? null : (v => view.minutesText(v))
                    valueFormat: v => GoalText.amount(view.win, modelData, v)
                    selectable: true
                    selectedIndex: bucketIndex
                    onPointClicked: index => {
                        var r = rows[index]
                        var at = view.periods.findIndex(p => p.from <= r.from && p.to >= r.from)
                        if (at >= 0) view.selectBar({ day: view.periods[at].from, to: view.periods[at].to }, at)
                    }
                    onPointDoubleClicked: index => { if (rows[index].from === rows[index].to) view.openDay(rows[index].from) }
                    tooltipOf: index => {
                        var r = rows[index]
                        var parts = [view.barText(r.from, r.to), GoalText.amount(view.win, modelData, r.value)]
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
