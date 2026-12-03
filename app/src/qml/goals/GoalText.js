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

function tint(goal, fallback) { return stateTint(state(goal), fallback) }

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

// What a goal (or a history row's `scope`) counts: the included labels
// joined with " + ", or all work, then "except …" for excluded entries
// ("Quran + Literature", "All work except Work, KillingTime"). Without a
// `scope` the server's `scope_label` wins, then `fallback` (all work).
function scopeText(goal, fallback) {
    var scope = goal ? goal.scope : null
    if (needsCounts(goal))
        return qsTr("nothing yet: choose its Counts")
    if (scope && typeof scope === "object") {
        var labels = function(key) {
            return scopeList(scope, key).map(function(entry) { return String(entry.label || "") })
                .filter(function(label) { return label !== "" })
        }
        var included = labels("include")
        var excluded = labels("exclude")
        var base = included.length ? included.join(" + ") : qsTr("All work")
        return excluded.length ? qsTr("%1 except %2").arg(base).arg(excluded.join(", ")) : base
    }
    if (goal && goal.scope_label)
        return String(goal.scope_label)
    return fallback === undefined ? qsTr("All work") : fallback
}

// What a goal counts as a row line: "Counts: Quran + Literature", or
// "All work except Work, KillingTime" (all work needs no prefix).
function countsText(goal) {
    if (needsCounts(goal))
        return qsTr("Counts: %1").arg(scopeText(goal))
    var scope = goal ? goal.scope : null
    var included = scope && typeof scope === "object" ? scopeList(scope, "include").length > 0
        : !!(goal && goal.scope_label)
    var text = scopeText(goal)
    return included ? qsTr("Counts: %1").arg(text) : text
}

// The projects some goals count through their Counts lists (a project, an
// epic's or a routine's project), once each and by name, as project scope
// entries: a new goal's Counts prefill. All-work goals add none.
// `nameOf(id)` names a live project and returns "" for a gone or archived
// one, which is left out.
function countedProjects(goals, nameOf) {
    var seen = {}
    var out = []
    Array.prototype.slice.call(goals || []).forEach(function(goal) {
        var entries = goal && goal.scope ? scopeList(goal.scope, "include")
            : goal && goal.project_id ? [{ kind: "project", id: goal.project_id, project_id: goal.project_id }] : []
        entries.forEach(function(entry) {
            var id = String((entry.kind === "project" ? entry.id : entry.project_id) || "")
            if (id === "" || seen[id])
                return
            seen[id] = true
            var name = String(nameOf(id) || "")
            if (name !== "")
                out.push({ kind: "project", id: id, label: name, project_id: id })
        })
    })
    return out.sort(function(a, b) { return a.label.localeCompare(b.label) })
}

// A goal left with empty Counts (`needs_counts`, scope `none`: its last
// project was taken off the horizon). It counts nothing, never all work.
function needsCounts(goal) {
    return !!goal && (!!goal.needs_counts || !!(goal.scope && goal.scope.none))
}

// Any of these goals counts all work (no Counts entries, not `none`).
function anyAllWork(goals) {
    return Array.prototype.slice.call(goals || []).some(function(goal) {
        return !!goal && !needsCounts(goal) && (goal.scope ? scopeList(goal.scope, "include").length === 0
            : !goal.scope_label && !goal.project_id && !goal.epic_id && !goal.item_id)
    })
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
