.pragma library

// Panel header goal chips from `status.get.goals`. Pure logic: QML passes the
// lookup lists and already translated strings, and renders the result.

var MAX_CHIPS = 3

function list(rows) {
  // QML-converted arrays fail Array.isArray, so accept any array-like.
  if (!rows || typeof rows.length !== "number" || typeof rows === "string") return []
  return Array.prototype.slice.call(rows)
}

function text(value) {
  return value === null || value === undefined ? "" : String(value)
}

function findBy(rows, field, id) {
  var key = text(id)
  if (key === "") return null
  var all = list(rows)
  for (var i = 0; i < all.length; i++)
    if (all[i] && text(all[i][field]) === key) return all[i]
  return null
}

function number(value) {
  return typeof value === "number" && isFinite(value) ? value : null
}

function trimmed(value, digits) {
  var scale = Math.pow(10, digits)
  return String(Math.round(value * scale) / scale)
}

function metricInfo(goal, ctx) {
  var id = text(goal.metric_id)
  if (id === "") return null
  // metrics.list rows carry `id`; project asks carry `metric_id`.
  var hit = findBy(ctx.metrics, "id", id) || findBy(ctx.metrics, "metric_id", id)
  return { name: hit && hit.name ? text(hit.name) : id, unit: hit ? text(hit.unit) : "" }
}

// Goal states from the server. red/yellow/green/over carry a muted tint for
// the dark surface; none and paused stay neutral ("").
var STATES = ["red", "yellow", "green", "over", "none", "paused"]
var TINTS = { red: "#b5574a", yellow: "#c49a45", green: "#6c9a64", over: "#6a8fb3" }

function stateOf(goal, progress) {
  if (goal && goal.paused === true) return "paused"
  var state = progress ? text(progress.state) : ""
  return STATES.indexOf(state) >= 0 ? state : "none"
}

function stateTint(state) {
  return TINTS.hasOwnProperty(state) ? TINTS[state] : ""
}

function chipFor(goal, ctx) {
  var strings = ctx.strings || {}
  var progress = goal.progress || {}
  var metric = metricInfo(goal, ctx)
  var target = number(goal.target)
  var value = number(progress.value)
  var atMost = goal.direction === "at_most"
  // Fill: value over the ceiling for an at-most goal that has one, else over the target
  // (the same rule as the app's goal row; the server sends no fraction).
  var ceiling = number(goal.ceiling)
  var limit = atMost && ceiling !== null && ceiling > 0 ? ceiling : target
  var fraction = 0
  if (value !== null && limit !== null && limit > 0) fraction = Math.min(1, Math.max(0, value / limit))

  // What the goal counts is the server's Counts text ("Counts: Quran").
  var counts = text(goal.counts_text)
  var label = metric ? (counts === "" ? metric.name : counts + " · " + metric.name) : counts
  var targetText = target === null ? "" : (metric ? trimmed(target, 1) : String(Math.round(target)))
  var valueText = progress.error === "sum_overflow" ? text(strings.sumOverflow)
    : value === null ? text(strings.none)
    : (metric ? trimmed(value, 1) : String(Math.round(value)))
  var unit = metric ? metric.unit : text(strings.minuteUnit)
  var amount = valueText + " / " + (atMost ? "≤ " : "") + targetText + (unit === "" ? "" : " " + unit)
  return {
    id: text(goal.id),
    period: goal.period === "week" || goal.period === "month" ? goal.period : "day",
    label: label,
    counts: counts,
    amount: amount,
    fraction: fraction,
    state: stateOf(goal, progress),
    tint: stateTint(stateOf(goal, progress)),
    atMost: atMost
  }
}

// Today's goals first, then this week's, then this month's, keeping the server position order
// within each group. `ctx`: {metrics, strings:{none, sumOverflow, minuteUnit}}.
// Returns {chips: first MAX_CHIPS, more: count hidden}.
function goalChips(goals, ctx, max) {
  var limit = max === undefined ? MAX_CHIPS : max
  var rows = list(goals).filter(function(goal) {
    return goal && goal.paused !== true && (goal.period === "day" || goal.period === "week" || goal.period === "month")
  })
  var ordered = ["day", "week", "month"].reduce(function(all, period) {
    return all.concat(rows.filter(function(goal) { return goal.period === period }))
  }, [])
  var chips = ordered.slice(0, limit).map(function(goal) { return chipFor(goal, ctx || {}) })
  return { chips: chips, more: Math.max(0, ordered.length - chips.length) }
}
