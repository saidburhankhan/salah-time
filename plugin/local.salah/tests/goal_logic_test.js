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

const strings = { allWork: "All work", task: "Task", epic: "Epic", project: "Project",
  none: "—", sumOverflow: "Total too large", minuteUnit: "min" }
function fixture(name) {
  const dir = path.join(__dirname, "../../../crates/salah-cli/tests/fixtures/rpc")
  return JSON.parse(fs.readFileSync(path.join(dir, name + ".json"), "utf8")).result
}
const status = fixture("status_goals")
const ctx = {
  projects: [{ id: "<id:3>", name: "Study" }],
  epics: [{ id: "<id:4>", name: "Thesis" }],
  items: status.planner.items,
  metrics: [{ id: "focus", name: "Focus", unit: "" }, { id: "distractions", name: "Distractions", unit: "times" }, { id: "pages", name: "Pages", unit: "pages" }],
  strings
}

function goal(extra) {
  return Object.assign({ id: "g", period: "day", direction: "at_least", target: 60, metric_id: null,
    project_id: null, epic_id: null, item_id: null, progress: { value: 30, state: "red" } }, extra)
}

test("fixture: today's goals first, then week, at most 3 with +N", () => {
  const out = logic.goalChips(status.goals, ctx)
  assert.equal(out.chips.length, 3)
  assert.equal(out.more, 3)
  assert.equal(out.chips.map(c => c.period).join(),"day,day,day")
  assert.equal(out.chips[0].label, "All work")
  assert.equal(out.chips[0].amount, "62 / 60 min")
  assert.equal(out.chips[1].label, "Study")
  assert.equal(out.chips[2].label, "Read")
  assert.ok(out.chips.every(c => c.state === "green" && c.tint === "#6c9a64" && c.fraction === 1))
})

test("fixture: week goals, metric names, at_most unmet", () => {
  const out = logic.goalChips(status.goals, ctx, 10)
  assert.equal(out.more, 0)
  const byId = Object.fromEntries(out.chips.map(c => [c.id, c]))
  assert.equal(byId["<id:6>"].label, "Book")
  assert.equal(byId["<id:9>"].label, "All work · Focus")
  assert.equal(byId["<id:9>"].amount, "4.4 / 4")
  assert.equal(byId["<id:9>"].fraction, 1)
  const most = byId["<id:10>"]
  assert.equal(most.label, "Study · Distractions")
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
  const out = logic.goalChips([goal({ metric_id: "focus", target: 4, progress: { value: null, state: "none" } })], ctx)
  assert.equal(out.chips[0].amount, "— / 4")
  assert.equal(out.chips[0].fraction, 0)
  assert.equal(out.chips[0].state, "none")
  assert.equal(out.chips[0].tint, "")
})

test("a sum overflow gives a distinct message and keeps the target visible", () => {
  const limit = { metric_id: "distractions", direction: "at_most", target: 3 }
  const empty = { value: null, state: "none" }
  const out = logic.goalChips([
    goal({ ...limit, progress: { ...empty, error: "sum_overflow" } }),
    goal({ ...limit, progress: empty })
  ], ctx)
  assert.equal(out.chips[0].amount, "Total too large / ≤ 3 times")
  assert.equal(out.chips[0].fraction, 0)
  assert.equal(out.chips[0].state, "none")
  assert.equal(out.chips[1].amount, "— / ≤ 3 times")
})

test("unmet progress fraction and unknown scope", () => {
  const out = logic.goalChips([goal({ project_id: "gone" })], ctx)
  assert.equal(out.chips[0].fraction, 0.5)
  assert.equal(out.chips[0].label, "Project")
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

test("an unresolved scope falls back to a generic label", () => {
  const empty = Object.assign({}, ctx, { items: [], epics: [], projects: [] })
  const labels = logic.goalChips([goal({ item_id: "x" }), goal({ epic_id: "y" }), goal({ project_id: "z" })], empty)
    .chips.map(chip => String(chip.label))
  assert.deepEqual([...labels], ["Task", "Epic", "Project"])
})

test("fixture scope labels win over stale project, epic and task names", () => {
  const stale = {
    ...ctx,
    projects: [{ id: "<id:3>", name: "Old project" }],
    epics: [{ id: "<id:4>", name: "Old epic" }],
    items: [{ id: "<id:7>", title: "Old task" }]
  }
  const { chips } = logic.goalChips(status.goals, stale, 10)
  assert.deepEqual(Array.from(chips, chip => chip.label),
    ["All work", "Study", "Read", "Book", "All work · Focus", "Study · Distractions"])
})

test("metric goals find the catalogue row by metrics.list id (custom metric name and unit)", () => {
  const chip = logic.goalChips([goal({ metric_id: "pages", target: 20, progress: { value: 12, state: "red" } })], ctx).chips[0]
  assert.equal(chip.label, "All work · Pages")
  assert.equal(chip.amount, "12 / 20 pages")
})

test("scope lists name the chip: includes joined with +, all work with exceptions", () => {
  const entry = (kind, id, label) => ({ kind, id, label, project_id: id })
  const shared = goal({ scope_label: "Literature + Quran", scope: { all_work: false, shared: true,
    include: [entry("project", "q", "Quran"), entry("project", "l", "Literature")], exclude: [] } })
  const except = goal({ scope_label: null, scope: { all_work: true, shared: false, include: [],
    exclude: [entry("project", "w", "Work"), entry("project", "k", "KillingTime")] } })
  const mixed = goal({ scope: { all_work: false, shared: false, include: [entry("project", "c", "Career")],
    exclude: [entry("epic", "x", "Side quest")] } })
  const plain = goal({ scope: { all_work: true, shared: false, include: [], exclude: [] } })
  const labels = logic.goalChips([shared, except, mixed, plain], { ...ctx, strings: { ...strings, except: "except %1" } }, 10)
    .chips.map(chip => chip.label)
  assert.deepEqual([...labels], ["Quran + Literature", "All work except Work, KillingTime",
    "Career except Side quest", "All work"])
})

test("a scope without its except string still reads, and a missing scope falls back to scope_label", () => {
  const scoped = goal({ scope: { include: [], exclude: [{ kind: "project", id: "w", label: "Work" }] } })
  assert.equal(logic.goalChips([scoped], ctx).chips[0].label, "All work except Work")
  assert.equal(logic.goalChips([goal({ scope_label: "Quran + Literature" })], ctx).chips[0].label, "Quran + Literature")
})

test("the chip tooltip tells what each goal counts", () => {
  const entry = (kind, id, label) => ({ kind, id, label, project_id: id })
  const quran = goal({ scope: { include: [entry("project", "q", "Quran")], exclude: [] } })
  const except = goal({ scope: { include: [], exclude: [entry("project", "w", "Work"), entry("project", "k", "KillingTime")] } })
  const plain = goal({ scope: { include: [], exclude: [] } })
  const legacy = goal({ scope_label: "Quran + Literature" })
  const all = { ...ctx, strings: { ...strings, except: "except %1", counts: "Counts: %1" } }
  const counts = logic.goalChips([quran, except, plain, legacy], all, 10).chips.map(chip => chip.counts)
  assert.deepEqual([...counts], ["Counts: Quran", "All work except Work, KillingTime", "All work",
    "Counts: Quran + Literature"])
  // A metric goal's tooltip names its scope, not the metric.
  const metric = goal({ metric_id: "pages", scope: { include: [entry("project", "q", "Quran")], exclude: [] } })
  const chip = logic.goalChips([metric], all).chips[0]
  assert.equal(chip.label, "Quran · Pages")
  assert.equal(chip.counts, "Counts: Quran")
  // Without the translated string the English default still reads.
  assert.equal(logic.goalChips([quran], ctx).chips[0].counts, "Counts: Quran")
})

test("a goal with empty Counts counts nothing, never all work", () => {
  const ctx = { strings: Object.assign({ counts: "Counts: %1", noCounts: "nothing yet (choose its Counts)" }, strings) }
  const goal = { needs_counts: true, scope: { include: [], exclude: [], all_work: false, none: true, shared: false } }
  assert.equal(logic.scopeLabel(goal, ctx), "nothing yet (choose its Counts)")
  assert.equal(logic.countsText(goal, ctx), "Counts: nothing yet (choose its Counts)")
  const all = { scope: { include: [], exclude: [], all_work: true, none: false, shared: false } }
  assert.equal(logic.scopeLabel(all, ctx), "All work")
})
