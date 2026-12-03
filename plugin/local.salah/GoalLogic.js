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

function labels(entries) {
  return list(entries).map(function(entry) { return text(entry && entry.label) })
    .filter(function(label) { return label !== "" })
}

// The goal's `scope` names it: the included labels joined with " + ", or
// all work, then "except …" for excluded entries. Without `scope` the
// server's `scope_label` wins; otherwise the loaded lists name the single
// scope id, and an unresolved one (e.g. a task not on today's plan) falls
// back to a generic "Task"/"Epic"/"Project" label so no chip is blank.
function scopeLabel(goal, ctx) {
  var strings = ctx.strings || {}
  var hit = null
  var scope = goal.scope
  // Empty Counts (`needs_counts`, scope `none`): counts nothing, never all work.
  if (goal.needs_counts || (scope && scope.none)) return text(strings.noCounts) || "nothing yet"
  if (scope && typeof scope === "object") {
    var included = labels(scope.include)
    var excluded = labels(scope.exclude)
    var base = included.length ? included.join(" + ") : text(strings.allWork)
    if (!excluded.length) return base
    var except = text(strings.except) || "except %1"
    return base + " " + except.replace("%1", excluded.join(", "))
  }
  if (goal.scope_label) return text(goal.scope_label)
  if (goal.item_id) {
    hit = findBy(ctx.items, "id", goal.item_id)
    return hit ? text(hit.title) : text(strings.task)
  }
  if (goal.epic_id) {
    hit = findBy(ctx.epics, "id", goal.epic_id)
    return hit ? text(hit.name) : text(strings.epic)
  }
  if (goal.project_id) {
    hit = findBy(ctx.projects, "id", goal.project_id)
    return hit ? text(hit.name) : text(strings.project)
  }
  return text(strings.allWork)
}

// The chip's tooltip: what the goal counts, "Counts: Quran + Literature"
// or "All work except Work, KillingTime" (all work needs no prefix).
function countsText(goal, ctx) {
  var strings = ctx.strings || {}
  var label = scopeLabel(goal, ctx)
  var scope = goal.scope
  var included = goal.needs_counts || (scope && scope.none) ? true
    : scope && typeof scope === "object" ? labels(scope.include).length > 0
    : !!(goal.scope_label || goal.item_id || goal.epic_id || goal.project_id)
  if (!included) return label
  var counts = text(strings.counts) || "Counts: %1"
  return counts.replace("%1", label)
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
  var fraction = 0
  if (value !== null && target !== null && target > 0) fraction = Math.min(1, Math.max(0, value / target))

  var label = scopeLabel(goal, ctx)
  if (metric) label = label === "" ? metric.name : label + " · " + metric.name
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
    counts: countsText(goal, ctx),
    amount: amount,
    fraction: fraction,
    state: stateOf(goal, progress),
    tint: stateTint(stateOf(goal, progress)),
    atMost: atMost
  }
}

// Today's goals first, then this week's, then this month's, keeping the server position order
// within each group. `ctx`: {projects, epics, items, metrics, strings:{allWork,
// except, counts, task, epic, project, none, sumOverflow, minuteUnit}}.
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
