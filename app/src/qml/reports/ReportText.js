.pragma library

// Text and tints shared by the horizon reports and the checkpoint review.
// Pure helpers: `win` is Main.qml (durations, dates); nothing here talks to
// the backend.

var MUTED = "#8f8a80"

// A day's or project's tint: red / yellow / green, the over tint when a green
// day went over a ceiling, and none for no colour.
function dayTint(colour, over, fallback) {
    var muted = fallback || MUTED
    switch (String(colour || "")) {
    case "green": return over === true ? "#6a8fb3" : "#6c9a64"
    case "yellow": return "#c49a45"
    case "red": return "#b5574a"
    default: return muted
    }
}

// What a goal counts, for every goal row in the reports: "Counts: Quran +
// Literature", "Counts: Career except Epic X", "All work except Work,
// KillingTime", "All work". Falls back to `scope_label`.
function scopeCountsText(goal) {
    var scope = goal ? goal.scope : null
    if (goal && (goal.needs_counts || (scope && scope.none)))
        return qsTr("Counts: nothing yet: choose its Counts")
    if (scope && typeof scope === "object") {
        var labels = function(key) {
            // A list from C++ is array-like, not always an Array.
            var list = scope[key] || [], out = []
            for (var i = 0; i < Number(list.length || 0); i++) {
                var label = String((list[i] || {}).label || "")
                if (label !== "") out.push(label)
            }
            return out
        }
        var included = labels("include")
        var excluded = labels("exclude")
        var base = included.length ? qsTr("Counts: %1").arg(included.join(" + ")) : qsTr("All work")
        return excluded.length ? qsTr("%1 except %2").arg(base).arg(excluded.join(", ")) : base
    }
    if (goal && goal.scope_label) {
        var label = String(goal.scope_label)
        return label.indexOf(qsTr("All work")) === 0 ? label : qsTr("Counts: %1").arg(label)
    }
    return qsTr("All work")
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

// A horizon's place in time: "Day 121 / 1000", "Day 31 / ∞", "Starts in
// 5 d · 40 d", "Ended Wed 2 Dec".
function horizonDayText(win, h) {
    if (!h) return ""
    var length = h.length_days === null || h.length_days === undefined ? "∞" : String(h.length_days)
    if (h.ended_on) return qsTr("Ended %1").arg(win.dateLabel(h.ended_on))
    if (h.starts_in !== null && h.starts_in !== undefined && Number(h.starts_in) > 0)
        return qsTr("Starts in %1 d").arg(h.starts_in) + "  ·  " + (length === "∞" ? qsTr("open-ended") : qsTr("%1 days").arg(length))
    if (h.day !== null && h.day !== undefined) return qsTr("Day %1 / %2").arg(h.day).arg(length)
    return length === "∞" ? qsTr("open-ended") : qsTr("%1 days").arg(length)
}

// "Checkpoint 200 in 79 d" / "Checkpoint 40 today (final)"; "" without one.
function checkpointText(nc) {
    if (!nc) return ""
    var text = Number(nc.days_left) === 0 ? qsTr("Checkpoint %1 today").arg(nc.checkpoint)
        : qsTr("Checkpoint %1 in %2 d").arg(nc.checkpoint).arg(nc.days_left)
    return text + (nc.final ? " " + qsTr("(final)") : "")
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
    if (c.none) parts.push(qsTr("%1 without goal").arg(c.none))
    return parts.length ? parts.join("  ·  ") : qsTr("No days yet")
}

// "3 green · 1 yellow · 2 red" over a goal's StateCounts (its scored
// periods); zero counts are left out.
function stateCountsText(counts) {
    var c = counts || {}
    var parts = []
    if (c.green) parts.push(qsTr("%1 green").arg(c.green))
    if (c.over) parts.push(qsTr("%1 over").arg(c.over))
    if (c.yellow) parts.push(qsTr("%1 yellow").arg(c.yellow))
    if (c.red) parts.push(qsTr("%1 red").arg(c.red))
    if (c.none) parts.push(qsTr("%1 without value").arg(c.none))
    if (c.paused) parts.push(qsTr("%1 paused").arg(c.paused))
    return parts.length ? parts.join("  ·  ") : qsTr("No period yet")
}

// A StateCounts as an Adherence-like share for AdherenceBar: over counts as
// green; none and paused are left out.
function stateShares(counts) {
    var c = counts || {}
    var green = Number(c.green || 0) + Number(c.over || 0), yellow = Number(c.yellow || 0), red = Number(c.red || 0)
    var scored = green + yellow + red
    var pct = function(n) { return scored ? Math.round(n * 1000 / scored) / 10 : null }
    return { green: green, yellow: yellow, red: red, over: Number(c.over || 0), none: Number(c.none || 0),
             scored: scored, green_percent: pct(green), yellow_percent: pct(yellow), red_percent: pct(red) }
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
