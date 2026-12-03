.pragma library

// The horizons in the bar and the panel, from `status.get`: Day N of the
// first running horizon, the day colour, the streak, the nearest checkpoint
// over every horizon and one line per horizon; and each planned routine's
// day goal (floor / standard and state). Pure logic: QML passes already
// translated strings and renders the result.

// Muted tints for the dark surface (GoalLogic's palette). None and paused
// stay neutral ("").
var TINTS = { red: "#b5574a", yellow: "#c49a45", green: "#6c9a64", over: "#6a8fb3" }
// The panel lists at most this many horizons, then "+n more".
var MAX_LINES = 3

function text(value) {
  return value === null || value === undefined ? "" : String(value)
}

function number(value) {
  return typeof value === "number" && isFinite(value) ? value : null
}

function list(rows) {
  if (!rows || typeof rows.length !== "number" || typeof rows === "string") return []
  return Array.prototype.slice.call(rows)
}

// A day's tint: its colour, or the over tint when a green day went over a
// ceiling (over counts as green and raises a flag).
function dayTint(colour, over) {
  var key = text(colour)
  if (key === "green" && over === true) return TINTS.over
  return TINTS.hasOwnProperty(key) ? TINTS[key] : ""
}

// The live horizons (status `horizons`, not ended), in position order.
function horizonsOf(status) {
  var rows = list(status && status.horizons).filter(function(h) { return h && typeof h === "object" })
  return rows.map(function(h, i) { return { h: h, i: i } }).sort(function(a, b) {
    var pa = number(a.h.position), pb = number(b.h.position)
    if (pa !== null && pb !== null && pa !== pb) return pa - pb
    return a.i - b.i
  }).map(function(entry) { return entry.h })
}

// The first horizon by position that runs today (has a Day N), or null.
function firstRunning(status) {
  var rows = horizonsOf(status)
  for (var i = 0; i < rows.length; i++)
    if (number(rows[i].day) !== null) return rows[i]
  return null
}

// The bar's compact mark beside the countdown: "D12" of the first running
// horizon and the day's tint. Nothing when no horizon runs today.
function barMark(status, strings) {
  var horizon = firstRunning(status)
  if (!horizon) return null
  return {
    text: text(strings && strings.dayShort ? strings.dayShort : "D%1").replace("%1", String(number(horizon.day))),
    tint: dayTint(status.day_colour, status.day_over),
    horizonId: text(horizon.id)
  }
}

function checkpointText(next, s) {
  if (!next) return ""
  var left = number(next.days_left)
  var cp = String(number(next.checkpoint) || 0)
  return left === 0 ? text(s.checkpointToday).replace("%1", cp)
    : text(s.checkpointIn).replace("%1", cp).replace("%2", String(left))
}

// One panel line for a horizon: "Quran · Day 121 / 1000 · checkpoint 200 in
// 79 d"; before its Day 1 "Career · starts in 3 d · 40 d"; ∞ when open-ended.
function horizonLine(horizon, strings) {
  var s = strings || {}
  var parts = [text(horizon.name)]
  var day = number(horizon.day)
  var length = number(horizon.length_days)
  var total = length === null ? "∞" : String(length)
  if (day !== null) {
    parts.push(text(s.dayOf).replace("%1", String(day)).replace("%2", total))
  } else {
    var startsIn = number(horizon.starts_in)
    if (startsIn !== null) parts.push(text(s.startsIn).replace("%1", String(startsIn)))
    parts.push(length === null ? "∞" : text(s.length).replace("%1", total))
  }
  var cp = checkpointText(horizon.next_checkpoint, s)
  if (cp !== "") parts.push(cp)
  return parts.join(" · ")
}

// The panel: a head line (Streak s · Horizon checkpoint in n d, the nearest
// over every horizon) and a line per horizon, at most three then "+n more".
// Null without any live horizon. `due` counts the checkpoints waiting for
// review (status `checkpoints_due`, summed over horizons). `strings`:
// {streak, nearest, nearestToday, dayOf, startsIn, length, checkpointIn,
// checkpointToday, more}.
function summary(status, strings) {
  var s = strings || {}
  var rows = horizonsOf(status)
  if (rows.length === 0) return null
  var started = firstRunning(status) !== null
  var parts = []
  if (started) parts.push(text(s.streak).replace("%1", String(number(status.streak) || 0)))
  var next = status.next_checkpoint
  if (started && next && typeof next === "object") {
    var left = number(next.days_left)
    var name = text(next.horizon_name)
    parts.push(left === 0 ? text(s.nearestToday).replace("%1", name)
      : text(s.nearest).replace("%1", name).replace("%2", String(left)))
  }
  var lines = rows.slice(0, MAX_LINES).map(function(h) {
    return { id: text(h.id), text: horizonLine(h, s), running: number(h.day) !== null }
  })
  var extra = rows.length - lines.length
  return {
    started: started,
    line: parts.join(" · "),
    lines: lines,
    more: extra > 0 ? text(s.more).replace("%1", String(extra)) : "",
    tint: started ? dayTint(status.day_colour, status.day_over) : "",
    // Checkpoints waiting for the checkpoint review (0 when none).
    due: Math.max(0, Math.floor(number(status.checkpoints_due) || 0))
  }
}

// Every line of the summary as plain text (the bar tooltip).
function summaryText(sum) {
  if (!sum) return ""
  var out = sum.line !== "" ? [sum.line] : []
  list(sum.lines).forEach(function(l) { out.push(l.text) })
  if (sum.more !== "") out.push(sum.more)
  return out.join("\n")
}

function trimmed(value) {
  return String(Math.round(value * 10) / 10)
}

// The day goal of a planned routine (`item_id` scope): minutes goals first.
// Returns {text, state, tint} or null. Its standard is already the row's
// planned minutes; the text shows floor / standard ("15 / 60"), the standard
// alone without a floor, or "≤ 30" for an at-most goal.
function routineGoal(goals, itemId, strings) {
  var key = text(itemId)
  if (key === "") return null
  var mine = list(goals).filter(function(goal) {
    return goal && text(goal.item_id) === key && goal.period === "day"
  })
  if (mine.length === 0) return null
  mine.sort(function(a, b) { return (a.metric_id ? 1 : 0) - (b.metric_id ? 1 : 0) })
  var goal = mine[0]
  var s = strings || {}
  var target = number(goal.target)
  var floor = number(goal.floor)
  if (target === null) return null
  var body
  if (goal.direction === "at_most") body = text(s.atMost || "≤ %1").replace("%1", trimmed(target))
  else if (floor !== null) body = text(s.tiers || "%1 / %2").replace("%1", trimmed(floor)).replace("%2", trimmed(target))
  else body = trimmed(target)
  var progress = goal.progress || {}
  var state = goal.paused === true ? "paused" : text(progress.state)
  if (["red", "yellow", "green", "over", "none", "paused"].indexOf(state) < 0) state = "none"
  return { text: body, state: state, tint: TINTS.hasOwnProperty(state) ? TINTS[state] : "" }
}
