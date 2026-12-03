# Plan: horizon

## Outcome

Salah measures **long-term goals** (50 days, 1000 days, 10 years or open-ended) from
the work the user already records. Task and session recording stays as it is; this work
adds what sits on top of it:

1. **Goals, redesigned**: every goal has a floor (bad-day promise), a standard and a
   ceiling, and each period gets a state (red / yellow / green / over).
2. **Horizons**: the user creates as many as needed ("Quran 1000", "Health",
   "Career season 100"), each with a name, start day, length (50 … 3650 days) or
   open-ended, an optional outcome, **its own Day N, checkpoints, report and checkpoint
   review**. A horizon contains its goals; its projects are the ones those goals
   count (a project may be in several horizons through different goals).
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

| Project | Its goals' kind | Day floor / standard / ceiling (min) | Week standard |
|---|---|---|---|
| Quran (classical Arabic + Quran) | growth | 15 / 60 / 150 | 420 |
| Literature & manuscripts | maintenance | 10 / 30 / 60 | 210 |
| Health | maintenance | 10 / 30 / 60 | 210 |
| Career (epics = seasons; now CMU 15-445) | growth | 0 / 60 / — | 420, ceiling 900 |
| Family foundation | process | monthly goals | — |
| KillingTime | limit | at most 30, ceiling 60 | — |
| Work (the job) | no goal in a horizon | — | — |

Example lengths: Quran 1000 days, Career season 100 days, Health open-ended, a 50-day
challenge, a 10-year direction (3650 days).

## Decisions

### The link

- **A horizon contains its goals** (`multi-horizon-fix.md` item 9, schema v11). Every
  goal belongs to exactly one horizon and may carry a kind (`growth` / `maintenance`
  / `process` / `limit`). **Projects belong to the horizon again** (item 14.2, schema
  v12): each horizon keeps an editable project list (add; remove with a confirm that
  takes the project out of its goals' Counts). Goals pick their Counts from it. Projects
  on no horizon (Work) are tracked as today and stay out of horizon reports.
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

- A goal: scope, period (`day` / `week` / `month`), measure (minutes or one metric),
  direction, `floor` (optional), `target` (= standard), `ceiling` (optional).
- **Scope = include and exclude lists** (user, 2026-12-02; built 2026-12-03 as schema
  v10, `multi-horizon-fix.md` item 7). Include rows name any number of projects, epics
  and routines; the goal sums their sessions, each session once even when it matches
  two rows ("Spiritual" = Quran + Literature). No include rows = all work. Exclude
  rows remove projects/epics/routines, from all work ("all work except Work and
  KillingTime") or alongside includes (Career except epic X). Metric goals read the
  same session set. A new all-work goal is prefilled with the projects whose
  `in_all_work = 0` (an explicit empty exclude list is truly all work); afterwards the
  list is the goal's own and `in_all_work` only drives the all-work totals of
  Statistics/Review/Insights. The lists are editable at any time; like tiers, an edit
  applies from the current period's first day and past periods keep their scope.
- **Counts come from the horizon** (item 14.2): a new goal without Counts counts all
  of its horizon's projects (it may narrow to some projects, epics or routines); all
  work must be chosen explicitly (`all_work`). Picking a project outside the horizon
  adds it to the horizon. Removing a project from the horizon removes it from its
  goals' Counts; a goal left empty is flagged, not made all work.
- A goal is paused only when **every** included project is paused (all-work goals never
  pause). Only a goal counting exactly one routine drives that routine's planned
  minutes and is scored only on its scheduled days.
- `at_least` (`floor ≤ target ≤ ceiling`):
  - `red` value < floor (or < target without a floor);
  - `yellow` floor ≤ value < target;
  - `green` target ≤ value ≤ ceiling (or no ceiling);
  - `over` value > ceiling — a warning, not a failure.
- `at_most` (no floor, `target ≤ ceiling`): `green` ≤ target; `yellow` ≤ ceiling;
  `red` above. Allowed on minutes.
- `none` when a metric goal has no value in the period; `paused` periods (archived
  project) are neutral.
- `state` replaces the boolean `met` everywhere.
- **One active goal per horizon + scope set + period + measure** (the set is compared
  without order; core enforces it, there is no unique index since v10). The same rule
  may live in two horizons as two goals.
- A goal is added into a horizon (`horizon_id` required) and stays there: moving it
  to another horizon is not offered. Ending the horizon ends its goals on that day;
  reopening the horizon does not resurrect them. Deleting the horizon deletes its
  goals and reviews, never sessions, projects or tasks.
- Editing tiers keeps past periods scored with the tiers they had. The storage of that
  history is free to redesign (the current `replaces_id` chain stays only if simplest).
- **Day colour** = worst state over the day's active day-goals whose horizon runs that
  day (`over` counts as green and raises a flag). Each goal counts once, however many
  projects it includes; goals of ended or not-yet-started horizons do not count.
  Reports and Checkpoint list goals (with kind) grouped by horizon. Week and month
  goals colour their own period.
- **Streak** = consecutive closed days that are not red; today extends it once it is no
  longer red and never breaks it before the day ends. Computed on the server.
- ~~**Excused day**~~ Removed 2026-12-03 (user: "there is no excuse"): a day with no
  work is simply red; week and month targets are never scaled.

### Horizon

(Corrected 2026-12-03, see "Correction 2026-12-03" below.)

- **Many horizons.** A horizon is an object the user creates: name, start day, length
  in days (50, 100, 1000, 3650 …) or open-ended, checkpoint interval (default 100),
  block length (default 100) and an optional one-line outcome. Several run at the same
  time; each has its own Day N (`d − start_day + 1`), checkpoints, Block/Horizon
  report and checkpoint review. A horizon may start in the future ("starts in N
  days"); its start day stays editable (Day N then counts from the new start).
- **A horizon contains its goals** (schema v11, replacing attachments). A goal's kind
  (`growth` / `maintenance` / `process` / `limit`) is optional and lives on the goal.
- **A horizon has its projects** (schema v12, item 14.2, superseding v11's derived
  read-only list): `horizon_projects (horizon_id, project_id, position, added_on)`,
  back-filled from the goals' Counts. `horizon.project_add`; `horizon.project_remove`
  (with a preview) removes the project from its goals' Counts from the current period
  on, and a goal left with nothing is flagged `needs_counts` (counts nothing) — never
  silently made all work, never deleted. Renew copies the list. CLI `salah horizon
  project add|remove H P [--yes]`.
- **Reports vs checkpoints.** Daily, weekly and monthly reports are for looking: every
  horizon's goals have them. A checkpoint is a rare stop to test the result (outcome
  tests) and decide about the horizon and its goals.
- **One checkpoint rule for every length**, from the horizon's start: every 100 horizon
  days (the interval is editable per horizon) plus its final day; a horizon of 100 days
  or less gets halfway and end. Examples: 40 days → 20, 40; 250 → 100, 200, 250;
  1000 → 100 … 1000; 10 years → 100 … 3600, 3650; open-ended → every 100, no final.
  No percentage checkpoints, no stored checkpoint list.
- **One review per horizon checkpoint** covers all that horizon's goals: `keep` /
  `adjust` / `end` / `replace` per goal. `keep` is recorded only; `adjust` may carry
  new tiers, applied like `goal.edit`; `end` and `replace` end the goal (the new goal
  of a replace is added separately). At the final checkpoint the horizon is renewed (a
  successor horizon with the same name and outcome starts the day after, with a new
  length, and receives a copy of each goal still active) or ended (its goals end).
- **Day colour and streak** stay global: they read the day goals of every horizon
  running that day (each goal once, only on days its own horizon runs).
- **Full CRUD (user, 2026-12-03).** Whatever the user creates they can edit and delete,
  in the CLI and the app: horizons (every field; end ends its goals; delete removes the
  horizon, its goals and its checkpoint reviews, never sessions, projects or tasks),
  goals (with kind) and checkpoint reviews (edit note, focus, decisions, horizon
  decision; delete). **Edits
  are always allowed**: no edit is rejected because a checkpoint was reviewed; past
  reviews stay as history and checkpoints are recomputed from the new values. Editing
  or deleting a review changes only its record: goals it ended or adjusted, the
  horizon it ended and a successor its `renew` created stay (each is edited on its
  own).
- **Exclusion list for "All work".** Any project can be marked "not work" (e.g.
  KillingTime). Its sessions leave all-work goals and all-work totals but keep their own
  rows, filters and goals. The list is independent of horizons and goal kinds.

### Reports and status

| Report | Shows | Appears |
|---|---|---|
| Status (bar) | each horizon's Day N, day colour, streak, the nearest checkpoint over all horizons and days to it | from day 1 |
| Day | per horizon: its day goals (with kind), value vs floor / standard / ceiling, state, the horizon's colour; all-work minutes | from day 1 |
| Week | per horizon: its week goals, colour counts of its days; all-work minutes; feeds the weekly review | after the first week |
| Month | per horizon: its month goals, colour counts; all-work minutes, trend | after the first month |
| Block (one horizon, 100 days) | that horizon's goals: green / yellow / red counts per goal, the horizon's day adherence, hours, outcome-test values | after the horizon's first block |
| Horizon (one horizon) | Day N / length (or ∞), outcome, checkpoints; per goal: kind, states per block; test values | from the horizon's day 1 (grows) |

Day, Week and Month are global and group goals by horizon; Block and Horizon take a
horizon and cover its goals. When a horizon is shorter than its block size, its Block report covers its whole length.

In the app (item 8, then item 10 of `multi-horizon-fix.md`), Today shows the day
report for the calendar's day, and the Reports page lists the horizons; one
horizon's report page has the range switch **Day · Week · Month · Block · All ·
Custom**:

- **Day**: that day's goals (meters with state), hours by hour of day and that day's
  counted sessions (time, task / project, minutes, note).
- **Week** and **Month**: one point per day on the line charts. **Block**: the horizon's block (its effective
  block size). **All**: Day 1 through today, or its end once ended. **Custom**: a
  from / to picked by the user, clipped to the horizon's start and today (or its end).
- **Show by** (item 13) is a separate switch for the bucket size: Day range → Hour; Week
  → Day; Month → Day or Week; Block / All / Custom → Day, Week or Month. Defaults:
  Day for Week and Month, Week for Block; All and Custom by day up to ~60 days, by
  week up to ~1 year, else by calendar month. Week buckets are labelled by their
  Monday-first range ("30 Nov–6 Dec"), a bucket cut by the range edge marked `*`.
- Clicking a point selects its bucket: its goals against their tiers, its sessions (a day) and
  its hour of day open under the chart; a second click or Esc clears it; a double
  click on a day point opens that Day. Axes read "0", "45m", "1h 30m".
- Previous / next step by the range's own length (Custom by its own length) and stay
  inside the horizon. The chosen range and position are remembered per horizon while
  the app runs (in memory).
- The same five sections for every range (hours, goal trends, day strip, hour of
  day, checkpoints / tests / reviews); an empty one shows one line. Every goal row
  says what it counts ("Counts: Quran", "All work except Work").

Two rules for the buckets (accepted by the user):

- **A week's colour** is the worst state of the horizon's week goals in it; without a
  week goal, the most common colour of its days (a tie takes the worse). A month bucket
  uses its month goals the same way.
- **The floor and standard lines** are the sums of the horizon's `at_least` minutes
  goals' floors (the target without a floor) and targets, each goal period prorated
  by the days it shares with the bucket; periods after today use the goal's current
  tiers over its live days inside the horizon (so a week bucket of a day goal is its
  daily standard × the bucket's days).

- **Checkpoint review** per horizon when one of its checkpoints is due: outcome-test
  values vs the previous checkpoint, adherence since it, a note, a decision per goal
  (`keep` / `adjust` with optional new tiers / `end` / `replace`), at the final
  checkpoint the horizon
  decision (`renew` / `end`), and the focus project until the next review. Offered only
  when due.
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
- Money accounting; calendar quarters; goal periods longer than a month; sync or new
  network services; prayer tracking as a goal.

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
      day colour, streak. `status` carries `horizons [...]`, `next_checkpoint`,
      `day_colour`, `streak` (since the 2026-12-03 correction). CLI: `salah horizon
      add --name --start [--length 1000 | --open] [--every 100] [--outcome]`, `salah
      goal add --horizon <id|name> [--kind growth] --floor --target --ceiling` (since
      v11; project attachment was removed, and in v12 each horizon got its own
      editable project list: `salah horizon project add|remove`);
      `salah day` / `status` show Day N and colours.
- [x] **1.2 Day and week reports; month period.** Day and Week report reads; week and
      month goal periods; `Interval::Month` in statistics; weekly review uses states.
- [x] ~~**1.3 Excused days.**~~ Removed 2026-12-03 (user: "there is no excuse");
      migration 009 drops `excused_days`.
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
- [ ] A second active goal on the same scope + period + measure in the same horizon is
      rejected; the same rule in another horizon is allowed.
- [ ] Work (no goal in a running horizon) never affects the day colour or horizon
      reports; goals of ended or not-yet-started horizons do not colour a day.
- [ ] Horizons starting 2027-01-01, default interval 100:
      - 40 days: 2027-01-20, 2027-02-09;
      - 250 days: 2027-04-10, 2027-07-19, 2027-09-07;
      - 1000 days: 2027-04-10, 2027-07-19, … every 100 days … 2029-09-26;
      - 3650 days: every 100 days … 2036-11-08 (day 3600), then 2036-12-28 (day 3650);
      - open-ended: 2027-04-10, 2027-07-19, … with no final checkpoint.
- [ ] Two horizons, "Quran 1000" (from 2027-01-01, 1000 days) and "Career season"
      (from 2027-01-15, 40 days: day 20 = 2027-02-03, day 40 = 2027-02-23), show
      separate Day N, checkpoint dates, due lists and reviews, each with its own goals.
- [ ] One review per horizon checkpoint decides per goal (adjust may set new tiers);
      `renew` at the final checkpoint starts a successor horizon (Day 1 the next day,
      new length) with a copy of each active goal; `end` closes the horizon and its
      goals.
- [ ] Deleting a horizon deletes its goals and reviews and keeps every session.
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
- [x] ~~**2.3 Excused days**~~ Removed 2026-12-03 (user: "there is no excuse").
- [x] **2.4 Month, Block and Horizon reports; checkpoint review page.**
- [x] **2.5 Removals** of agreed UI parts.

Acceptance:

- [ ] Daily use (glance, record, see colour) needs no page beyond the widget.
- [ ] On a fresh horizon only the daily parts are visible; later reports appear when
      their first period ends.

## Correction 2026-12-03

The first build had ONE global horizon (a shared clock) with length and checkpoints on
each project membership, and listed "several horizons" as a non-goal. That was a
planning mistake, corrected by the user (`multi-horizon-fix.md`): horizons are many,
each with its own name, start, length, interval, outcome, Day N, checkpoints, reports
and review; projects were attached to horizons (replaced in v11: a horizon contains
its goals, `multi-horizon-fix.md` item 9). Schema
v9 (`009_many_horizons.sql`) moves length, interval and outcome to the horizon and the
checkpoint number to the review. Day colour, streak, tiered goals, `in_all_work`,
settle days and outcome tests are unchanged. The same day the user removed excused
days ("there is no excuse") and asked for full CRUD on horizons, goals and checkpoint
reviews (`multi-horizon-fix.md` items 5 and 6).

## Decisions (2026-12-02, data-model review)

- Horizon starts 2027-01-01.
- ~~The horizon is a shared clock only; each goal has its own length and checkpoints~~
  Superseded 2026-12-03: each horizon has its own length and checkpoints.
- Checkpoints: every 100 goal days (editable) plus the final day; 100 days or less →
  halfway + end. Percentage checkpoints dropped.
- All-work totals use a per-project exclusion list (`in_all_work`), not `kind`; since v10
  goals keep their own include/exclude lists (the flag prefills a new all-work goal).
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
