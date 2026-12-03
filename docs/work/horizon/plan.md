# Plan: horizon

## Outcome

Salah measures **long-term goals** (50 days, 1000 days, 10 years or open-ended) from
the work the user already records. Task and session recording stays as it is; this work
adds what sits on top of it:

1. **Goals, redesigned**: every goal has a floor (bad-day promise), a standard and a
   ceiling, and each period gets a state (red / yellow / green / over).
2. **The horizon**: a shared clock (Day N, 100-day blocks); long-term goals are
   projects that join it, each with **its own length and its own checkpoints**.
3. **The link**: sessions on routines, one-time tasks or directly on a project count
   toward the horizon automatically, through the existing task → epic → project chain.
4. **Reports and status**: Day, Week, Month, 100-day Block and Horizon, plus the day
   colour and streak in the bar.

## Principles

1. **Simple.** The daily loop stays: glance at the bar, record work as today, see the
   colour. Nothing is entered twice; forms ask the fewest fields.
2. **Grow with the horizon.** Nothing appears before it is useful: Day 1 shows the
   day; the week report appears after the first week, the month after the first month,
   the block and checkpoint review when their first period ends. Empty reports are
   hidden.
3. **Freedom to change.** The goal domain has no data or clients to stay compatible
   with (the live database has no goals). Tables, protocol shapes and client code change
   together. Parts that turn out unnecessary are removed, not kept because they exist.
4. **Backend first.** Schema, domain, core, protocol and CLI are built first and are
   fully usable from the CLI; the app and widget follow on the finished contract.

## Reference configuration

The user's setup is the acceptance scenario:

| Project | In horizon as | Day floor / standard / ceiling (min) | Week standard |
|---|---|---|---|
| Quran (classical Arabic + Quran) | growth | 15 / 60 / 150 | 420 |
| Literature & manuscripts | maintenance | 10 / 30 / 60 | 210 |
| Health | maintenance | 10 / 30 / 60 | 210 |
| Career (epics = seasons; now CMU 15-445) | growth | 0 / 60 / — | 420, ceiling 900 |
| Family foundation | process | monthly goals | — |
| KillingTime | limit | at most 30, ceiling 60 | — |
| Work (the job) | not in horizon | — | — |

Example lengths: Quran 1000 days, Career season 100 days, Health open-ended, a 50-day
challenge, a 10-year direction (3650 days).

## Decisions

### The link

- **One long-term goal = one project.** A project joins the horizon with a type
  (`growth` / `maintenance` / `process` / `limit`), a joined-on day and an optional
  one-line outcome (the result at its final checkpoint). Projects that do not join (Work) are tracked
  as today and stay out of horizon reports.
- **Every session belongs to exactly one project**: through its task (routine or
  one-time) and the task's epic, or directly when logged without a task. A session
  without a project is outside the horizon.
- **History stays put.** A session keeps the project and epic it had when the work was
  done. Today an item session is read through the task's *current* project, so moving a
  task rewrites past days. From now on the project and epic are stored on every session
  when it is recorded; the migration fills them from the current assignment.
- **Goal levels** (the level of the promise):
  - project — the default (Quran day 15/60/150);
  - epic — a season-only target (Career › 15-445 week 600);
  - routine — when the routine itself is the promise (push-ups 10/30);
  - all work — global limits only;
  - one-time tasks and single sessions carry no goals; their minutes and values count
    toward their project.
- **One number per routine.** A routine with its own goal uses the goal's standard as
  its planned minutes; there is no second, separate plan number.
- **Outcome tests** are one-time tasks marked as tests (e.g. "Day 100 test: unseen passage") whose
  session records a metric value (score). No separate measurement tracker.

### Goals

- A goal: scope (project / epic / routine / all work), period (`day` / `week` /
  `month`), measure (minutes or one metric), direction, `floor` (optional), `target`
  (= standard), `ceiling` (optional).
- `at_least` (`floor ≤ target ≤ ceiling`):
  - `red` value < floor (or < target without a floor);
  - `yellow` floor ≤ value < target;
  - `green` target ≤ value ≤ ceiling (or no ceiling);
  - `over` value > ceiling — a warning, not a failure.
- `at_most` (no floor, `target ≤ ceiling`): `green` ≤ target; `yellow` ≤ ceiling;
  `red` above. Allowed on minutes.
- `none` when a metric goal has no value in the period; `paused` periods (archived
  project, excused day) are neutral.
- `state` replaces the boolean `met` everywhere.
- **One active goal per scope + period + measure.**
- Editing tiers keeps past periods scored with the tiers they had. The storage of that
  history is free to redesign (the current `replaces_id` chain stays only if simplest).
- **Day colour** = worst state over the day's active day-goals in horizon projects
  (`over` counts as green and raises a flag). Week and month goals colour their own
  period.
- **Streak** = consecutive closed days that are not red; today extends it once it is no
  longer red and never breaks it before the day ends. Computed on the server.
- **Excused day** (sick / travel / other): neutral for day goals and the streak; week
  and month targets scale by the share of non-excused days.

### Horizon

- **The horizon is a shared clock only**: start day (2027-01-01), Day N, and fixed
  100-day blocks for the Block report. It has no length and no checkpoints.
- **Each goal has its own length and checkpoints** (decided 2026-12-02). A joined
  project has a length in days (50, 100, 1000, 3650 …) or is open-ended, and its goal
  days count from the day it joined.
- **Reports vs checkpoints.** Daily, weekly and monthly reports are for looking: every
  goal has them, whatever its length. A checkpoint is a rare stop to test the result
  (outcome tests) and decide about the goal (keep / adjust / end / replace / renew).
- **One checkpoint rule for every length:** every 100 goal days from the goal's start
  (the interval is editable per goal) plus its final day; a goal of 100 days or less
  gets halfway and end. Examples: 40 days → 20, 40; 250 → 100, 200, 250;
  1000 → 100 … 1000; 10 years → 100 … 3600, 3650; open-ended → every 100, no final.
  No percentage checkpoints, no stored checkpoint list.
- At the final checkpoint the goal is renewed (new length, goal day 1 again), ended or
  replaced.
- **One review for everything due.** All goals' due checkpoints are reviewed together
  in one checkpoint review; there is never one review per goal.
- **Exclusion list for "All work".** Any project can be marked "not work" (e.g.
  KillingTime). Its sessions leave all-work goals and all-work totals but keep their own
  rows, filters and goals. The list is independent of horizon membership and type.

### Reports and status

| Report | Shows | Appears |
|---|---|---|
| Status (bar) | Day N, day colour, streak, the nearest goal checkpoint and days to it | from day 1 |
| Day | each horizon project: minutes vs floor / standard / ceiling, state; planned vs done of its routines and tasks | from day 1 |
| Week | per project: planned vs done, week goals, distractions/hour; feeds the weekly review | after the first week |
| Month | per project: totals, trend, month goals | after the first month |
| Block (100 days) | % green / yellow / red days per project, hours, outcome-test values | after the first block |
| Horizon | Day N; per goal: goal day n / length (or ∞), outcome, type, adherence per block, its checkpoints and test values | from day 1 (grows) |

- **Checkpoint review** when any goal's checkpoint is due: outcome-test values vs that
  goal's previous checkpoint, adherence since it, a note, a decision per due goal
  (`keep` / `adjust` / `end` / `replace`; at a final checkpoint `renew` / `end` /
  `replace`) and the focus project until the next review. Offered only when due.
- No calendar quarter; a year is only a statistics range.

### Removal review

Each backend stage checks the code it touches and removes what this model makes
unnecessary. Candidates, removed only with the user's yes:

- the built-in `quality` metric next to `focus`;
- the Statistics "Notes" tab now that the Notes page exists;
- Insights sections the reports replace (`block_matrix`, `by_hour`);
- goals on one-time tasks (replaced by project / epic / routine scopes);
- README's claim of tag-scoped goals (corrected; tag goals stay out).

## Non-goals

- Changes to task and session recording beyond storing the session's project and epic.
- New logging syntax or quick-add changes.
- A separate measurement tracker (outcome tests are task sessions with metric values).
- Money accounting; calendar quarters; goal periods longer than a month; several
  horizons; sync or new network services; prayer tracking as a goal.

## Phases

### Phase 1 — Backend: schema, domain, core, protocol, CLI

Each stage ends usable from the CLI with tests, `docs/protocol-v1.md` and RPC fixtures
updated.

- [x] **1.0 Data model.** `docs/work/horizon/data-model.md`: final tables and columns
      for goals, horizon, project membership, session assignment, excused days and
      checkpoint reviews, so later stages add no reshaping migrations. Reviewed with the
      user before code.
- [x] **1.1 Link and goals (daily).** Migration: session project/epic stored and
      backfilled; horizon; project membership; redesigned goals. Tier states,
      one-goal-per-rule, `at_most` minutes, routine planned minutes from its goal,
      day colour, streak. `status` carries `horizon {day, block, next_checkpoint
      {project, goal_day, date, days_left}}`, `day_colour`, `streak`. CLI: `salah
      horizon set --start`, `salah project join <id> --type growth [--length 1000 |
      --open] [--every 100] [--outcome]`, `salah goal add --floor --target
      --ceiling`;
      `salah day` / `status` show Day N and colours.
- [x] **1.2 Day and week reports; month period.** Day and Week report reads; week and
      month goal periods; `Interval::Month` in statistics; weekly review uses states.
- [x] **1.3 Excused days.**
- [x] **1.4 Month, Block and Horizon reports; checkpoint review.**
- [x] **1.5 Removals** agreed in the removal review.

Acceptance:

- [ ] A session on the routine "Quran after Fajr", one on a one-time Quran task and one
      logged directly on Quran all count toward the Quran goals once each.
- [ ] Moving a task re-assigns its sessions from the last `settle_days` (default 7)
      only; older days keep their project, epic and colour.
- [ ] Quran day goal 15/60/150: red at 10 min, yellow at 30, green at 60, over at 160;
      a red day breaks the streak, a yellow day does not.
- [ ] KillingTime `at_most` 30/60: green at 20, yellow at 45, red at 70.
- [ ] Editing tiers keeps past periods scored with their old tiers.
- [ ] A second active goal on the same scope + period + measure is rejected.
- [ ] Work (not in horizon) never affects the day colour or horizon reports.
- [ ] Goals joined 2027-01-01, default interval 100:
      - 40 days: 2027-01-20, 2027-02-09;
      - 250 days: 2027-04-10, 2027-07-19, 2027-09-07;
      - 1000 days: 2027-04-10, 2027-07-19, … every 100 days … 2029-09-26;
      - 3650 days: every 100 days … 2036-11-08 (day 3600), then 2036-12-28 (day 3650);
      - open-ended: 2027-04-10, 2027-07-19, … with no final checkpoint.
- [ ] Two goals due on the same day appear in one checkpoint review; `renew` at a final
      checkpoint starts the goal again at goal day 1 with the new length.
- [ ] An excused day turns red into neutral and keeps the streak.
- [ ] Every report figure equals the same figure from Statistics for the same range.
- [ ] The whole reference configuration can be set up and read through the CLI alone.

### Phase 2 — App and widget

Same order as Phase 1, following "grow with the horizon".

- [x] **2.1 Daily.** Bar: Day N and day colour beside the countdown; goal chips
      by state. Widget timeline: each planned routine shows its floor / standard and
      state. App: project join (type, outcome); goal form with floor / target /
      ceiling in one row (floor hidden for `at_most`); Today shows day colour and
      streak; the month calendar marks each day's colour.
- [x] **2.2 Day and Week reports**; weekly review with states.
- [x] **2.3 Excused days**: one action on a day in Today or the calendar.
- [x] **2.4 Month, Block and Horizon reports; checkpoint review page.**
- [x] **2.5 Removals** of agreed UI parts.

Acceptance:

- [ ] Daily use (glance, record, see colour) needs no page beyond the widget.
- [ ] On a fresh horizon only the daily parts are visible; later reports appear when
      their first period ends.

## Decisions (2026-12-02, data-model review)

- Horizon starts 2027-01-01.
- The horizon is a shared clock only; each goal has its own length (50 days … 10 years,
  or open-ended) and its own checkpoints; due checkpoints are reviewed together.
- Checkpoints: every 100 goal days (editable) plus the final day; 100 days or less →
  halfway + end. Percentage checkpoints dropped.
- All-work totals and goals use a per-project exclusion list (`in_all_work`), not `kind`.
- Settle buffer `settle_days` (default 7, in Settings): task moves re-assign only
  sessions inside the buffer; settled sessions stay editable except for assignment.
- Outcome tests: a flag on one-time tasks.
- Floor optional on `at_least` goals (assumed; not contradicted).
- Removal review (2026-12-02, user: "try not to remove as much as you can from the
  existing app and widget"; lead decision): keep Quality, the Statistics Notes tab and
  Insights (incl. `block_matrix`, `by_hour`). Stage 1.5 only corrects README's
  tag-scoped-goal claim. Goals UI may change freely per this plan.

## Acceptance checks (every stage)

- [ ] Focused tests pass; `./scripts/test` and `app/bin/test` pass.
- [ ] `cargo clippy --offline --all-targets -- -D warnings` passes; `git diff --check` is clean.
- [ ] `docs/protocol-v1.md` and the RPC fixtures match every protocol change.
- [ ] Migrations keep a backup; existing sessions, projects and statistics read the same.
- [ ] `./scripts/install`; the widget validates; the live shell journal has no new Salah warnings.
