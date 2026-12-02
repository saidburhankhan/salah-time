.pragma library

// The horizon in the bar and the panel, from `status.get`: Day N, the day
// colour, the streak, the nearest goal checkpoint and today's excuse; and
// each planned routine's day goal (floor / standard and state). Pure logic:
// QML passes already translated strings and renders the result.

// Muted tints for the dark surface (GoalLogic's palette). None, paused and
// excused stay neutral ("").
var TINTS = { red: "#b5574a", yellow: "#c49a45", green: "#6c9a64", over: "#6a8fb3" }
var REASONS = ["sick", "travel", "other"]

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

function horizonOf(status) {
  return status && status.horizon && typeof status.horizon === "object" ? status.horizon : null
}

// The bar's compact mark beside the countdown: "D12" and the day's tint.
// Nothing without a horizon or before Day 1.
function barMark(status, strings) {
  var horizon = horizonOf(status)
  var day = horizon ? number(horizon.day) : null
  if (day === null) return null
  var excused = !!(status.excused && status.excused.day)
  return {
    text: text(strings && strings.dayShort ? strings.dayShort : "D%1").replace("%1", String(day)),
    tint: excused ? "" : dayTint(status.day_colour, status.day_over),
    excused: excused
  }
}

// The panel line: Day N · Block b · Streak s · Project checkpoint in n days.
// Before Day 1 only "starts in n days". `strings`: {day, block, streak,
// checkpoint, checkpointToday, startsIn, excused, reasons: {sick, travel, other}}.
// `due` counts the checkpoints waiting for review (status `checkpoints_due`).
function summary(status, strings) {
  var s = strings || {}
  var horizon = horizonOf(status)
  if (!horizon) return null
  var day = number(horizon.day)
  if (day === null) {
    var startsIn = number(horizon.starts_in)
    return { started: false, line: startsIn === null ? "" : text(s.startsIn).replace("%1", String(startsIn)),
      tint: "", excused: false, excuse: null, reason: "", due: 0 }
  }
  var parts = [text(s.day).replace("%1", String(day))]
  var block = number(horizon.block)
  if (block !== null) parts.push(text(s.block).replace("%1", String(block)))
  parts.push(text(s.streak).replace("%1", String(number(status.streak) || 0)))
  var next = horizon.next_checkpoint
  if (next && next.project) {
    var left = number(next.days_left)
    var name = text(next.project.name)
    parts.push(left === 0 ? text(s.checkpointToday).replace("%1", name)
      : text(s.checkpoint).replace("%1", name).replace("%2", String(left)))
  }
  var excuse = status.excused && status.excused.day ? status.excused : null
  var reason = excuse ? text(excuse.reason) : ""
  var reasons = s.reasons || {}
  return {
    started: true,
    line: parts.join(" · "),
    tint: excuse ? "" : dayTint(status.day_colour, status.day_over),
    excused: !!excuse,
    excuse: excuse,
    reason: excuse ? text(reasons[reason] || reason) : "",
    // Goal checkpoints waiting for the checkpoint review (0 when none).
    due: Math.max(0, Math.floor(number(horizon.checkpoints_due) || 0))
  }
}

function isReason(reason) {
  return REASONS.indexOf(text(reason)) >= 0
}

// `day.excuse` params for today; null for an unknown reason.
function excuseParams(reason) {
  return isReason(reason) ? { reason: text(reason) } : null
}

// `day.unexcuse` params for today's excuse, version-checked when known.
function unexcuseParams(excuse) {
  var params = {}
  var version = excuse ? number(excuse.version) : null
  if (version !== null) params.expected_version = version
  return params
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
