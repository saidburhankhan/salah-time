#!/usr/bin/env node
"use strict"

const assert = require("node:assert/strict")
const fs = require("node:fs")
const path = require("node:path")
const vm = require("node:vm")
const { test } = require("node:test")

const logic = {}
const filename = path.join(__dirname, "..", "HorizonLogic.js")
vm.runInNewContext(fs.readFileSync(filename, "utf8").replace(/^\.pragma library\s*/, ""), logic, { filename })

function fixture(name) {
  const dir = path.join(__dirname, "../../../crates/salah-cli/tests/fixtures/rpc")
  return JSON.parse(fs.readFileSync(path.join(dir, name + ".json"), "utf8")).result
}

const plain = (value) => JSON.parse(JSON.stringify(value))

const strings = {
  dayShort: "D%1", streak: "Streak %1",
  nearest: "%1 checkpoint in %2 d", nearestToday: "%1 checkpoint today",
  dayOf: "Day %1 / %2", finalReviewDue: "final review due", startsIn: "starts in %1 d", length: "%1 d",
  checkpointIn: "checkpoint %1 in %2 d", checkpointToday: "checkpoint %1 today", more: "+%1 more"
}
const status = fixture("status_horizon")
const quran = status.horizons[0]

// A second horizon after the fixture's, by position.
function career(extra) {
  return Object.assign({}, quran, {
    id: "career", name: "Career season", position: 1, start_day: "2031-04-14", length_days: 40,
    day: 31, block: 1, ends_on: "2031-05-23", checkpoints_due: 1,
    next_checkpoint: { checkpoint: 40, date: "2031-05-23", days_left: 9, final: true }
  }, extra || {})
}

test("fixture: bar mark and panel lines from status.get", () => {
  const mark = logic.barMark(status, strings)
  assert.equal(mark.text, "D14")
  assert.equal(mark.state, "yellow")
  assert.equal(mark.excused, undefined)
  const sum = logic.summary(status, strings)
  assert.equal(sum.started, true)
  assert.equal(sum.line, "Streak 14 · Quran checkpoint in 86 d")
  assert.deepEqual(plain(sum.lines), [
    { id: quran.id, text: "Quran · Day 14 / 250 · checkpoint 100 in 86 d", running: true },
    { id: status.horizons[1].id, text: "Later · starts in 48 d · ∞ · checkpoint 100 in 147 d", running: false }
  ])
  assert.equal(sum.more, "")
  assert.equal(sum.state, "yellow")
  assert.equal(logic.summaryText(sum), "Streak 14 · Quran checkpoint in 86 d\nQuran · Day 14 / 250 · checkpoint 100 in 86 d"
    + "\nLater · starts in 48 d · ∞ · checkpoint 100 in 147 d")
})

test("a horizon with final_review_due shows the hint next to Day N", () => {
  const due = plain(status)
  due.horizons[0] = Object.assign({}, quran, { day: 250, length_days: 250, final_review_due: true })
  assert.match(logic.summary(due, strings).lines[0].text, /^Quran · Day 250 \/ 250 · final review due · /)
  assert.ok(!logic.summary(status, strings).lines[0].text.includes("final review due"))
})

test("two horizons: the bar shows the first by position; each has its own line", () => {
  const two = plain(status)
  // Listed out of order: position decides.
  two.horizons = [career(), Object.assign({}, quran, { day: 121, length_days: 1000 })]
  two.next_checkpoint = { horizon_id: "career", horizon_name: "Career season", checkpoint: 40,
    date: "2031-05-23", days_left: 9, final: true }
  two.checkpoints_due = 1
  assert.equal(logic.barMark(two, strings).text, "D121")
  const sum = logic.summary(two, strings)
  assert.deepEqual(plain(sum.lines.map((l) => l.text)), [
    "Quran · Day 121 / 1000 · checkpoint 100 in 86 d",
    "Career season · Day 31 / 40 · checkpoint 40 in 9 d"
  ])
  assert.equal(sum.line, "Streak 14 · Career season checkpoint in 9 d", "the nearest over every horizon")
  assert.equal(sum.due, 1)
})

test("a first horizon not begun leaves the bar to the next running one", () => {
  const two = plain(status)
  two.horizons = [Object.assign({}, quran, { day: null, block: null, starts_in: 3, next_checkpoint: null }), career()]
  assert.equal(logic.barMark(two, strings).text, "D31")
  assert.equal(logic.summary(two, strings).lines[0].text, "Quran · starts in 3 d · 250 d")
  assert.equal(logic.summary(two, strings).lines[0].running, false)
  const open = plain(status)
  open.horizons = [Object.assign({}, quran, { day: null, starts_in: 5, length_days: null, next_checkpoint: null })]
  assert.equal(logic.summary(open, strings).lines[0].text, "Quran · starts in 5 d · ∞")
  const running = plain(status)
  running.horizons = [Object.assign({}, quran, { length_days: null })]
  assert.equal(logic.summary(running, strings).lines[0].text, "Quran · Day 14 / ∞ · checkpoint 100 in 86 d")
})

test("no horizon shows nothing; before every Day 1 only the countdown lines", () => {
  // Every goal has a horizon now, so the goal fixtures carry one: drop it.
  const none = Object.assign(plain(fixture("status_goals")), { horizons: [], next_checkpoint: null, day_colour: null })
  assert.equal(logic.barMark(none, strings), null)
  assert.equal(logic.summary(none, strings), null)
  assert.equal(logic.summaryText(null), "")
  const early = plain(status)
  early.horizons = [Object.assign({}, quran, { day: null, block: null, starts_in: 3, next_checkpoint: null })]
  early.next_checkpoint = null
  early.day_colour = null
  assert.equal(logic.barMark(early, strings), null)
  const sum = logic.summary(early, strings)
  assert.equal(sum.started, false)
  assert.equal(sum.line, "")
  assert.equal(sum.state, "")
  assert.equal(logic.summaryText(sum), "Quran · starts in 3 d · 250 d")
})

test("at most three horizon lines, then +n more", () => {
  const many = plain(status)
  many.horizons = [0, 1, 2, 3, 4].map((i) => Object.assign({}, quran, { id: "h" + i, name: "H" + i, position: i }))
  const sum = logic.summary(many, strings)
  assert.deepEqual(plain(sum.lines.map((l) => l.id)), ["h0", "h1", "h2"])
  assert.equal(sum.more, "+2 more")
  assert.match(logic.summaryText(sum), /\n\+2 more$/)
})

test("over is green with the over tint; a null colour is neutral", () => {
  assert.equal(logic.dayState("green", true), "over")
  assert.equal(logic.dayState("green", false), "green")
  assert.equal(logic.dayState("red", false), "red")
  assert.equal(logic.dayState(null, false), "")
  const plainDay = Object.assign({}, status, { day_colour: null })
  assert.equal(logic.barMark(plainDay, strings).state, "")
})

test("checkpoint today", () => {
  const today = plain(status)
  today.horizons[0].next_checkpoint.days_left = 0
  today.next_checkpoint.days_left = 0
  const sum = logic.summary(today, strings)
  assert.match(sum.line, /Quran checkpoint today$/)
  assert.match(sum.lines[0].text, /checkpoint 100 today$/)
})

test("checkpoints due for review come from status checkpoints_due", () => {
  assert.equal(logic.summary(status, strings).due, 0)
  const due = plain(status)
  due.checkpoints_due = 2
  assert.equal(logic.summary(due, strings).due, 2)
  delete due.checkpoints_due
  assert.equal(logic.summary(due, strings).due, 0)
})

test("excused days are gone", () => {
  for (const name of ["excuseParams", "unexcuseParams", "isReason", "horizonOf"])
    assert.equal(typeof logic[name], "undefined", name)
  assert.equal(logic.REASONS, undefined)
})

test("routine goal: floor / standard and state, minutes goal first", () => {
  const goals = [
    { id: "m", item_id: "r1", period: "day", metric_id: "pages", target: 5, floor: null,
      direction: "at_least", progress: { state: "none" } },
    { id: "g", item_id: "r1", period: "day", metric_id: null, target: 60, floor: 15,
      direction: "at_least", progress: { value: 30, state: "yellow" } },
    { id: "w", item_id: "r1", period: "week", metric_id: null, target: 420, floor: null,
      direction: "at_least", progress: { state: "red" } },
    { id: "k", item_id: "r2", period: "day", metric_id: null, target: 30, floor: null, ceiling: 60,
      direction: "at_most", progress: { value: 20, state: "green" } },
    { id: "p", item_id: "r3", period: "day", metric_id: null, target: 20, floor: null,
      direction: "at_least", paused: true, progress: { state: "red" } }
  ]
  assert.deepEqual(plain(logic.routineGoal(goals, "r1", strings)), { text: "15 / 60", state: "yellow" })
  assert.deepEqual(plain(logic.routineGoal(goals, "r2", strings)), { text: "≤ 30", state: "green" })
  assert.deepEqual(plain(logic.routineGoal(goals, "r3", strings)), { text: "20", state: "paused" })
  assert.equal(logic.routineGoal(goals, "none", strings), null)
  assert.equal(logic.routineGoal(goals, "", strings), null)
  assert.equal(logic.routineGoal(null, "r1", strings), null)
})
