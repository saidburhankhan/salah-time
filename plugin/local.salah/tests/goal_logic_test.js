#!/usr/bin/env node
"use strict"

const assert = require("node:assert/strict")
const fs = require("node:fs")
const path = require("node:path")
const vm = require("node:vm")
const { test } = require("node:test")

const logic = {}
const filename = path.join(__dirname, "..", "GoalLogic.js")
vm.runInNewContext(fs.readFileSync(filename, "utf8").replace(/^\.pragma library\s*/, ""), logic, { filename })

const strings = { none: "—", sumOverflow: "Total too large", minuteUnit: "min" }
function fixture(name) {
  const dir = path.join(__dirname, "../../../crates/salah-cli/tests/fixtures/rpc")
  return JSON.parse(fs.readFileSync(path.join(dir, name + ".json"), "utf8")).result
}
const status = fixture("status_goals")
const ctx = {
  metrics: [{ id: "focus", name: "Focus", unit: "" }, { id: "distractions", name: "Distractions", unit: "times" }, { id: "pages", name: "Pages", unit: "pages" }],
  strings
}

function goal(extra) {
  return Object.assign({ id: "g", period: "day", direction: "at_least", target: 60, metric_id: null,
    counts_text: "All work", progress: { value: 30, state: "red" }, progress_fraction: 0.5 }, extra)
}

test("fixture: today's goals first, then week, at most 3 with +N", () => {
  const out = logic.goalChips(status.goals, ctx)
  assert.equal(out.chips.length, 3)
  assert.equal(out.more, 3)
  assert.equal(out.chips.map(c => c.period).join(),"day,day,day")
  assert.equal(out.chips[0].label, "All work")
  assert.equal(out.chips[0].amount, "62 / 60 min")
  assert.equal(out.chips[1].label, "Counts: Study")
  assert.equal(out.chips[2].label, "Counts: Read")
  assert.ok(out.chips.every(c => c.state === "green" && c.tint === "#6c9a64" && c.fraction === 1))
})

test("fixture: week goals, metric names, at_most unmet", () => {
  const out = logic.goalChips(status.goals, ctx, 10)
  assert.equal(out.more, 0)
  const byId = Object.fromEntries(out.chips.map(c => [c.id, c]))
  assert.equal(byId["<id:6>"].label, "Counts: Book")
  assert.equal(byId["<id:9>"].label, "All work · Focus")
  assert.equal(byId["<id:9>"].amount, "4.4 / 4")
  assert.equal(byId["<id:9>"].fraction, 1)
  const most = byId["<id:10>"]
  assert.equal(most.label, "Counts: Study · Distractions")
  assert.equal(most.amount, "4 / ≤ 3 times")
  assert.equal(most.state, "red")
  assert.equal(most.tint, "#b5574a")
  assert.equal(most.atMost, true)
  assert.equal(most.fraction, 1)
})

test("empty and missing goals give no chips", () => {
  for (const input of [[], null, undefined, "x"]) { const o = logic.goalChips(input, ctx); assert.equal(o.chips.length, 0); assert.equal(o.more, 0) }
})

test("paused project, epic and task goals consume neither chips nor overflow slots", () => {
  const catalog = fixture("goals_list_paused")
  const report = fixture("status_project_paused")
  const paused = catalog.filter(row => row.paused)
  assert.equal(paused.length, 3)
  const out = logic.goalChips(catalog, ctx)
  assert.deepEqual(Array.from(out.chips, chip => chip.id), report.goals.map(goal => goal.id))
  assert.equal(out.chips[0].label, "All work")
  assert.equal(out.more, 0)
  assert.equal(logic.goalChips(paused, ctx).chips.length, 0)
})

test("null metric value shows the placeholder and an empty bar", () => {
  const out = logic.goalChips([goal({ metric_id: "focus", target: 4, progress: { value: null, state: "none" }, progress_fraction: null })], ctx)
  assert.equal(out.chips[0].amount, "— / 4")
  assert.equal(out.chips[0].fraction, 0)
  assert.equal(out.chips[0].state, "none")
  assert.equal(out.chips[0].tint, "")
})

test("a sum overflow gives a distinct message and keeps the target visible", () => {
  const limit = { metric_id: "distractions", direction: "at_most", target: 3 }
  const empty = { value: null, state: "none" }
  const out = logic.goalChips([
    goal({ ...limit, progress: { ...empty, error: "sum_overflow" }, progress_fraction: null }),
    goal({ ...limit, progress: empty, progress_fraction: null })
  ], ctx)
  assert.equal(out.chips[0].amount, "Total too large / ≤ 3 times")
  assert.equal(out.chips[0].fraction, 0)
  assert.equal(out.chips[0].state, "none")
  assert.equal(out.chips[1].amount, "— / ≤ 3 times")
})

test("the fill is the server's progress_fraction, not value over target", () => {
  const out = logic.goalChips([goal({})], ctx)
  assert.equal(out.chips[0].fraction, 0.5)
  // A value that would give 0.5 by the old maths, but the server says 0.8.
  assert.equal(logic.goalChips([goal({ progress_fraction: 0.8 })], ctx).chips[0].fraction, 0.8)
  assert.equal(logic.goalChips([goal({ progress_fraction: 2.5 })], ctx).chips[0].fraction, 1)
  assert.equal(logic.goalChips([goal({ progress_fraction: null })], ctx).chips[0].fraction, 0)
})

test("array-like input from QML is accepted", () => {
  const out = logic.goalChips({ length: 1, 0: goal({}) }, ctx)
  assert.equal(out.chips.length, 1)
})

test("month goals follow week goals; unknown periods are ignored", () => {
  const out = logic.goalChips([goal({ id: "m", period: "month" }), goal({ id: "w", period: "week" }),
    goal({ id: "d" }), goal({ id: "y", period: "year" })], ctx)
  assert.deepEqual(Array.from(out.chips, c => c.id + ":" + c.period), ["d:day", "w:week", "m:month"])
})

test("each state maps to its tint; paused, none and unknown states stay neutral", () => {
  const states = ["red", "yellow", "green", "over", "none", "paused", "bogus", undefined]
  const chips = logic.goalChips(states.map((state, i) => goal({ id: String(i), progress: { value: 30, state } })), ctx, 10).chips
  assert.deepEqual(Array.from(chips, c => c.state), ["red", "yellow", "green", "over", "none", "paused", "none", "none"])
  assert.deepEqual(Array.from(chips, c => c.tint), ["#b5574a", "#c49a45", "#6c9a64", "#6a8fb3", "", "", "", ""])
})

test("metric goals find the catalogue row by metrics.list id (custom metric name and unit)", () => {
  const chip = logic.goalChips([goal({ metric_id: "pages", target: 20, progress: { value: 12, state: "red" } })], ctx).chips[0]
  assert.equal(chip.label, "All work · Pages")
  assert.equal(chip.amount, "12 / 20 pages")
})

test("the chip and its tooltip show the server's Counts text", () => {
  const { chips } = logic.goalChips(status.goals, ctx, 10)
  assert.deepEqual(Array.from(chips, chip => chip.counts),
    ["All work", "Counts: Study", "Counts: Read", "Counts: Book", "All work", "Counts: Study"])
  const except = goal({ counts_text: "All work except Work, KillingTime" })
  assert.equal(logic.goalChips([except], ctx).chips[0].label, "All work except Work, KillingTime")
  const empty = goal({ counts_text: "Nothing yet (choose its Counts)", needs_counts: true })
  assert.equal(logic.goalChips([empty], ctx).chips[0].counts, "Nothing yet (choose its Counts)")
  // A metric goal's tooltip names what it counts, not the metric.
  const metric = logic.goalChips([goal({ metric_id: "pages", counts_text: "Counts: Quran" })], ctx).chips[0]
  assert.equal(metric.label, "Counts: Quran · Pages")
  assert.equal(metric.counts, "Counts: Quran")
  // No Counts text: a metric goal reads as its metric, a minutes goal as nothing.
  assert.equal(logic.goalChips([goal({ metric_id: "pages", counts_text: undefined })], ctx).chips[0].label, "Pages")
  assert.equal(logic.goalChips([goal({ counts_text: null })], ctx).chips[0].label, "")
})
