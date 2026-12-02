.pragma library

// Text and tints shared by the horizon reports and the checkpoint review.
// Pure helpers: `win` is Main.qml (durations, dates); nothing here talks to
// the backend.

var MUTED = "#8f8a80"

// A day's or project's tint: red / yellow / green, the over tint when a green
// day went over a ceiling, and none for no colour or an excused day.
function dayTint(colour, over, fallback) {
    var muted = fallback || MUTED
    switch (String(colour || "")) {
    case "green": return over === true ? "#6a8fb3" : "#6c9a64"
    case "yellow": return "#c49a45"
    case "red": return "#b5574a"
    default: return muted
    }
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

function decisionText(decision) {
    switch (String(decision || "")) {
    case "keep": return qsTr("Keep")
    case "adjust": return qsTr("Adjust")
    case "end": return qsTr("End")
    case "replace": return qsTr("Replace")
    case "renew": return qsTr("Renew")
    default: return ""
    }
}

// "62.5%" with one decimal at most; "—" when nothing was scored.
function percent(value) {
    if (value === null || value === undefined || isNaN(Number(value)))
        return "—"
    return String(Math.round(Number(value) * 10) / 10) + "%"
}

// "+20m" / "−1h 05m" / "±0m" for a change in minutes.
function change(win, minutes) {
    var n = Math.round(Number(minutes || 0))
    if (n === 0) return "±0m"
    return (n > 0 ? "+" : "−") + win.durationText(Math.abs(n))
}

// "2 red · 1 yellow · 3 green" over a ColourCounts; zero counts are left out.
function countsText(counts) {
    var c = counts || {}
    var parts = []
    if (c.green) parts.push(qsTr("%1 green").arg(c.green))
    if (c.yellow) parts.push(qsTr("%1 yellow").arg(c.yellow))
    if (c.red) parts.push(qsTr("%1 red").arg(c.red))
    if (c.over) parts.push(qsTr("%1 over").arg(c.over))
    if (c.excused) parts.push(qsTr("%1 excused").arg(c.excused))
    if (c.none) parts.push(qsTr("%1 without goal").arg(c.none))
    return parts.length ? parts.join("  ·  ") : qsTr("No days yet")
}

// The minutes day goal a project row is measured by: the project's own
// minutes goal first, then any minutes goal of its epics or routines.
function minutesGoal(goals, projectId) {
    var list = goals || []
    var own = null, other = null
    for (var i = 0; i < list.length; i++) {
        var goal = list[i]
        if (goal.metric_id) continue
        if (String(goal.project_id || "") === String(projectId || "")) { own = goal; break }
        if (!other) other = goal
    }
    return own || other
}

// "Score 7" for an outcome test's values ("—" without any).
function testValues(win, test) {
    var values = (test && test.values) || []
    if (!values.length) return "—"
    return values.map(function(v) {
        return String(v.name || "") + " " + win.numberText(v.value) + (v.unit ? " " + v.unit : "")
    }).join("  ·  ")
}

// The latest value per metric over a list of outcome tests:
// {metric_id: {name, unit, value, day}}.
function latestValues(tests) {
    var out = {}
    var list = tests || []
    for (var i = 0; i < list.length; i++) {
        var values = list[i].values || []
        for (var j = 0; j < values.length; j++)
            out[values[j].metric_id] = { name: values[j].name, unit: values[j].unit || "",
                                         value: values[j].value, day: list[i].day }
    }
    return out
}

// Rows of "metric: now vs at the previous checkpoint" for a pending goal.
function compareTests(win, current, previous) {
    var now = latestValues(current), before = latestValues(previous)
    var rows = []
    var seen = {}
    function add(id) {
        if (seen[id]) return
        seen[id] = true
        var a = now[id], b = before[id]
        var meta = a || b
        rows.push({
            name: String(meta.name || id),
            now: a ? win.numberText(a.value) + (meta.unit ? " " + meta.unit : "") : "—",
            before: b ? win.numberText(b.value) + (meta.unit ? " " + meta.unit : "") : "—",
            delta: a && b ? Number(a.value) - Number(b.value) : null
        })
    }
    for (var id in now) add(id)
    for (var key in before) add(key)
    return rows
}
