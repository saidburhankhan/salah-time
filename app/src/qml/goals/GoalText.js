.pragma library

// Text and tints for a GoalView row. `win` is Main.qml (metric lookup,
// duration and number formatting); nothing here talks to the backend.

function metric(win, goal) {
    return goal.metric_id ? win.metricById(goal.metric_id) : null
}

function metricName(win, goal) {
    if (!goal.metric_id)
        return qsTr("Minutes")
    var m = metric(win, goal)
    return m ? String(m.name || goal.metric_id) : String(goal.metric_id)
}

// A value or target in the goal's own unit: time for minutes goals, the
// metric's number and unit otherwise. No value is "—", never zero.
function amount(win, goal, value) {
    if (value === null || value === undefined || isNaN(Number(value)))
        return "—"
    if (!goal.metric_id)
        return win.durationText(value)
    var m = metric(win, goal)
    var unit = m && m.unit ? " " + String(m.unit) : ""
    return win.numberText(value) + unit
}

function progressAmount(win, goal, progress) {
    if (progress.error === "sum_overflow")
        return qsTr("Sum too large")
    return amount(win, goal, progress.value)
}

function periodText(goal, day, week, month) {
    return goal.period === "week" ? week : goal.period === "month" ? month : day
}

function directionText(goal, atLeast, atMost) { return goal.direction === "at_most" ? atMost : atLeast }

// The server's state for a goal's current period (or a history row): red,
// yellow, green, over, none or paused. A paused goal reads as paused whatever
// its progress says; anything unknown is none.
function state(goal, row) {
    if (goal && goal.paused)
        return "paused"
    var s = String((row || (goal && goal.progress) || {}).state || "")
    return ["red", "yellow", "green", "over", "none", "paused"].indexOf(s) >= 0 ? s : "none"
}

// A period that reached its target: green, or over the ceiling.
function reached(s) { return s === "green" || s === "over" }

// 0..1 fill of the progress bar; an at-most goal fills towards its ceiling
// (or its target without one), an at-least goal towards its target.
function ratio(goal) {
    var progress = goal.progress || {}
    var value = Number(progress.value)
    var limit = Number(goal.direction === "at_most" && goal.ceiling > 0 ? goal.ceiling : goal.target)
    if (progress.value === null || progress.value === undefined || isNaN(value) || !(limit > 0))
        return 0
    return Math.max(0, Math.min(1, value / limit))
}

// Muted tints for the dark surface, one per state; none and paused are
// neutral (`fallback`, the caller's muted colour).
function stateTint(s, fallback) {
    switch (s) {
    case "green": return "#6c9a64"
    case "yellow": return "#c49a45"
    case "red": return "#b5574a"
    case "over": return "#6a8fb3"
    default: return fallback
    }
}

function stateText(s) {
    switch (s) {
    case "green": return qsTr("On target")
    case "yellow": return qsTr("Close")
    case "red": return qsTr("Short")
    case "over": return qsTr("Over")
    case "paused": return qsTr("Paused")
    default: return "—"
    }
}

// "floor 20 · target 55 · ceiling 90" in the goal's unit; absent bounds are left out.
function tierText(win, goal, tier) {
    var t = tier || goal
    var parts = []
    if (goal.direction !== "at_most" && t.floor !== null && t.floor !== undefined)
        parts.push(qsTr("floor %1").arg(amount(win, goal, t.floor)))
    parts.push(directionText(goal, qsTr("at least"), qsTr("at most")) + " " + amount(win, goal, t.target))
    if (t.ceiling !== null && t.ceiling !== undefined)
        parts.push(qsTr("ceiling %1").arg(amount(win, goal, t.ceiling)))
    return parts.join("  ·  ")
}

// A GoalScope list ("include" or "exclude") as a plain array; none without scope.
function scopeList(scope, key) {
    var list = scope ? scope[key] : null
    return list && typeof list.length === "number" ? Array.prototype.slice.call(list) : []
}

// A goal left with empty Counts (`needs_counts`, scope `none`: its last
// project was taken off the horizon). It counts nothing, never all work.
function needsCounts(goal) {
    return !!goal && (!!goal.needs_counts || !!(goal.scope && goal.scope.none))
}

// Include entries in more than one project: reports list the goal under each.
function shared(goal) { return !!(goal && goal.scope && goal.scope.shared) }

function entryKey(entry) { return String(entry.kind) + ":" + String(entry.id) }

// Two scope lists name the same targets, in any order.
function sameEntries(a, b) {
    var left = Array.prototype.slice.call(a || []).map(entryKey).sort()
    var right = Array.prototype.slice.call(b || []).map(entryKey).sort()
    return left.join("|") === right.join("|")
}

// The optional goal kinds, "" first (none).
function kinds() {
    return [{ id: "", name: qsTr("None") }, { id: "growth", name: qsTr("Growth") },
            { id: "maintenance", name: qsTr("Maintenance") }, { id: "process", name: qsTr("Process") },
            { id: "limit", name: qsTr("Limit") }]
}

function kindText(kind) {
    switch (String(kind || "")) {
    case "growth": return qsTr("Growth")
    case "maintenance": return qsTr("Maintenance")
    case "process": return qsTr("Process")
    case "limit": return qsTr("Limit")
    default: return ""
    }
}

// The goal's period has ended before `today` (an ISO day): no more edits.
function ended(goal, today) {
    return !!(goal && goal.ends_on) && String(goal.ends_on) < String(today || "")
}

// A horizon's stored projects (HorizonView.projects) as project scope
// entries: a new goal's Counts prefill. `isLive(id)` leaves out archived
// projects when given.
function horizonProjectEntries(horizon, isLive) {
    var list = horizon && horizon.projects ? Array.prototype.slice.call(horizon.projects) : []
    return list.filter(function(p) { return !isLive || isLive(String(p.id)) }).map(function(p) {
        return { kind: "project", id: String(p.id), label: String(p.name || ""), project_id: String(p.id) }
    })
}
