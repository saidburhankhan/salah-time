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
  dayShort: "D%1", day: "Day %1", block: "Block %1", streak: "Streak %1",
  checkpoint: "%1 checkpoint in %2 d", checkpointToday: "%1 checkpoint today",
  startsIn: "Horizon starts in %1 d",
  reasons: { sick: "Sick", travel: "Travel", other: "Other" }
}
const horizon = fixture("status_horizon")

test("fixture: bar mark and panel line from status.get", () => {
  const mark = logic.barMark(horizon, strings)
  assert.equal(mark.text, "D14")
  assert.equal(mark.tint, "#c49a45")
  assert.equal(mark.excused, false)
  const line = logic.summary(horizon, strings)
  assert.equal(line.started, true)
  assert.equal(line.line, "Day 14 · Block 1 · Streak 14 · Quran checkpoint in 86 d")
  assert.equal(line.tint, "#c49a45")
  assert.equal(line.excused, false)
})

test("no horizon shows nothing; before Day 1 only the countdown", () => {
  const none = fixture("status_goals")
  assert.equal(logic.barMark(none, strings), null)
  assert.equal(logic.summary(none, strings), null)
  const early = Object.assign({}, horizon, {
    horizon: Object.assign({}, horizon.horizon, { day: null, block: null, starts_in: 3, next_checkpoint: null }),
    day_colour: null
  })
  assert.equal(logic.barMark(early, strings), null)
  const line = logic.summary(early, strings)
  assert.equal(line.started, false)
  assert.equal(line.line, "Horizon starts in 3 d")
})

test("over is green with the over tint; null colour and excused are neutral", () => {
  assert.equal(logic.dayTint("green", true), "#6a8fb3")
  assert.equal(logic.dayTint("green", false), "#6c9a64")
  assert.equal(logic.dayTint("red", false), "#b5574a")
  assert.equal(logic.dayTint(null, false), "")
  const excused = Object.assign({}, horizon, {
    day_colour: null,
    excused: { id: "x", day: "2031-05-14", reason: "travel", note: null, version: 2 }
  })
  const mark = logic.barMark(excused, strings)
  assert.equal(mark.tint, "")
  assert.equal(mark.excused, true)
  const line = logic.summary(excused, strings)
  assert.equal(line.excused, true)
  assert.equal(line.reason, "Travel")
  assert.deepEqual(plain(logic.unexcuseParams(line.excuse)), { expected_version: 2 })
  assert.deepEqual(plain(logic.unexcuseParams(null)), {})
})

test("checkpoint due today", () => {
  const today = JSON.parse(JSON.stringify(horizon))
  today.horizon.next_checkpoint.days_left = 0
  assert.match(logic.summary(today, strings).line, /Quran checkpoint today$/)
})

test("checkpoints due for review come from status checkpoints_due", () => {
  assert.equal(logic.summary(horizon, strings).due, 0)
  const due = plain(horizon)
  due.horizon.checkpoints_due = 2
  assert.equal(logic.summary(due, strings).due, 2)
  delete due.horizon.checkpoints_due
  assert.equal(logic.summary(due, strings).due, 0, "an older daemon without the field")
  const early = plain(horizon)
  early.horizon.day = null
  early.horizon.starts_in = 3
  assert.equal(logic.summary(early, strings).due, 0)
})

test("excuse reasons are the protocol's three", () => {
  assert.deepEqual(plain(logic.excuseParams("sick")), { reason: "sick" })
  assert.deepEqual(plain(logic.excuseParams("travel")), { reason: "travel" })
  assert.deepEqual(plain(logic.excuseParams("other")), { reason: "other" })
  assert.equal(logic.excuseParams("lazy"), null)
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
  assert.deepEqual(plain(logic.routineGoal(goals, "r1", strings)), { text: "15 / 60", state: "yellow", tint: "#c49a45" })
  assert.deepEqual(plain(logic.routineGoal(goals, "r2", strings)), { text: "≤ 30", state: "green", tint: "#6c9a64" })
  assert.deepEqual(plain(logic.routineGoal(goals, "r3", strings)), { text: "20", state: "paused", tint: "" })
  assert.equal(logic.routineGoal(goals, "none", strings), null)
  assert.equal(logic.routineGoal(goals, "", strings), null)
  assert.equal(logic.routineGoal(null, "r1", strings), null)
})
