# Fix: horizons are many, not one (user correction, 2026-12-03)

The built design is wrong. It has ONE global horizon (a shared clock with only a start
day) and puts length/checkpoints on each project membership; plan.md even lists
"several horizons" as a non-goal. That came from the planning session's mistake, not
from the user.

## What the user wants

A horizon is an object the user creates, like a project:

- name, start day, length in days (50, 100, 1000, 3650 …) or open-ended, optional
  one-line outcome;
- **several horizons active at the same time** (e.g. "Quran 1000", "Health",
  "Career season 100");
- projects are **attached to a horizon**; a project may be in more than one horizon;
- each horizon has its own Day N (from its own start), its own checkpoints, its own
  report and its own checkpoint review.

## Changes

1. **Docs first.** Rewrite `plan.md` (Outcome item 2, Decisions → Horizon, Reports
   table, Non-goals: remove "several horizons", acceptance dates) and
   `data-model.md` §2/§3/§6 for many horizons. Keep this file as the record of the
   correction, then fold it into plan.md.
2. **Schema (new migration 009; live DB is already v8 with no horizon rows):**
   - `horizons`: add `name`, `length_days` (NULL = open-ended),
     `checkpoint_every` (default 100), `outcome`, `position`; drop the
     one-active-horizon unique index. Keep `block_days` only if Block reports still
     need it.
   - `horizon_projects`: drop `length_days` / `checkpoint_every` (they move to the
     horizon); keep kind, joined_on, left_on; unique active (horizon_id, project_id).
   - checkpoints computed from the **horizon's** start and length with the same rule
     (every `checkpoint_every` days below L plus L; L ≤ interval → halfway + end;
     open-ended → every interval, no final). `renew` / `end` act on the horizon;
     keep / adjust / end / replace per attached project stay as decisions.
   - checkpoint_reviews stay per horizon (one review covers all of that horizon's
     due projects).
3. **Core / protocol / CLI:** `salah horizon add|list|edit|end`, `salah project join
   <project> --horizon <id> --type …`; `status.horizon` becomes a list (or the pinned
   one + nearest checkpoint across all). Update `docs/protocol-v1.md` and fixtures.
4. **App / widget:** Settings → Horizons becomes a list with add/edit; project editor
   picks horizon(s); Reports → Horizon and Checkpoint pages get a horizon selector;
   bar shows the nearest checkpoint (and Day N of the first/pinned horizon).
5. **Full CRUD everywhere (user, 2026-12-03): whatever the user creates, they can
   edit and delete, in the CLI and in the app.**
   - **Horizon:** create; list; view; edit every field (name, start, length or
     open-ended, checkpoint interval, outcome, position); end; **delete** (with a
     confirm dialog in the app). Delete removes the horizon, its project attachments
     and its checkpoint reviews; sessions, projects, tasks and goals are never touched.
   - **Attachment (project in a horizon):** attach; edit (type, joined-on, left-on);
     detach; delete.
   - **Checkpoint review:** edit note and decisions; delete.
   - **Goals** keep their existing edit and delete.
   - Edits are always allowed. Do not reject an edit because a checkpoint was already
     decided: past reviews stay as history and checkpoints are recomputed from the
     new values. Remove the current "length edit rejected at/below a decided
     checkpoint" rule.
   - CLI: `salah horizon add|list|show|edit|end|delete`, `salah project
     join|edit-membership|leave` (or similar names), `salah checkpoint
     edit|delete`. The app has the same actions on the Horizons list, the project
     editor and the Checkpoint page.
6. **Remove excused days completely (user, 2026-12-03: "there is no excuse").**
   Remove "Excuse today" from the widget popup and the app (Today card, calendar,
   anywhere else), the `excuse` CLI commands and RPC methods, the excused state in day
   colour and streak, the week/month target scaling by non-excused days, and the
   table (drop it in migration 009). A day with no work is simply red. Update
   plan.md (stage 1.3 / 2.3 marked removed), data-model.md, protocol-v1.md, fixtures
   and tests.
7. **Goals choose what they count: include and exclude lists (user asked for this on
   2026-12-02; it was wrongly built as only the global `in_all_work` flag).**
   - Replace the single `project_id` / `epic_id` / `item_id` on `goals` with a scope
     list, e.g. `goal_scope (goal_id, from_day, mode IN ('include','exclude'),
     project_id | epic_id | item_id)`, exactly one target per row.
   - **Include rows** (any number of projects, epics, routines): the goal sums their
     sessions, each session counted once even if it matches two rows. Example:
     "Spiritual" = Quran + Literature, day 45 / 90 / 180.
   - **No include rows = all work.** Exclude rows remove projects/epics/routines from
     it. Example: "All work except Work and KillingTime". A new all-work goal is
     prefilled with the projects whose `in_all_work = 0`; the user edits the list per
     goal. `in_all_work` stays only for the all-work totals in Statistics/Review.
   - Exclude rows may also be used with include rows (include project Career,
     exclude epic X).
   - The list is fully editable (add, remove) at any time. Like tiers, scope changes
     apply from the current period's first day (`from_day`); past periods keep the
     scope they had.
   - Single-scope goals become a one-row include list (migration 010; 009 is
     already live).
   - "One active goal per rule" becomes: no two active goals with the same scope
     set, period and measure.
   - Routine planned minutes: keep the current rule only for a goal whose scope is
     exactly one routine.
   - Horizons: a goal appears in every horizon that has any of its included projects
     attached; an all-work goal appears in all of them. Day colour counts each goal
     once.
   - CLI: `salah goal add --include project:Quran --include project:Literature
     --exclude project:KillingTime …`, `salah goal edit … --include/--exclude/--remove`.
     App goal editor: two simple pick lists, "Counts" and "Except".
8. **Day report moves to Today; Reports page becomes a horizon list with graphs
   (user, 2026-12-03).**
   - **Today page, under the calendar:** the day report for the day picked in the
     calendar, for all running horizons. One small block per horizon (name, Day N):
     each goal's minutes against floor / standard / ceiling, with its state colour.
     A goal in two horizons shows under both. Remove the Day tab from Reports.
   - **Reports page = list of horizons.** One card per horizon: name, Day N / length
     (or ∞), this week's green/yellow/red days, streak, next checkpoint. Ended
     horizons are folded below.
   - **Opening a horizon** shows one scrolling page, with a range switch Week /
     Month / All (whole horizon, by 100-day block) and previous/next:
     1. Hours per day (or per week for Month/All) as bars coloured by state, with
        the goal's floor and standard drawn as lines.
     2. Per goal: trend of its period totals against its target (line), so "how am
        I doing" is visible at a glance.
     3. Day-colour strip (red/yellow/green/over) for the range.
     4. When in the day the work happens (hour-of-day bars), reusing the Insights
        `by_hour` data for the horizon's projects.
     5. Checkpoints timeline, outcome-test values and review history.
   - **Everything visible:** no tabs that say "available from …". A section with
     no data yet shows a one-line empty state; nothing is hidden.
   - Reuse the chart drawing already used on the Statistics page; no new chart
     library.
9. **A horizon contains its goals (user, 2026-12-03: goals and horizons felt
   disconnected; "yes"). This replaces project attachment.**
   - **Every goal belongs to exactly one horizon** (`goals.horizon_id NOT NULL`).
     Goals are created, edited and deleted inside their horizon. No goal without a
     horizon; no goal in two horizons (the user makes a second goal instead).
   - **No project attachment.** Drop `horizon_projects` and every attach / detach /
     edit-membership action (CLI, RPC, app: the Horizons card edit mode's project
     list and the project editor's Horizon section). A horizon's projects are
     derived: the projects its goals' Counts lists include (an all-work goal covers
     all projects minus its Except list). Show them read-only on the horizon.
   - `kind` (growth / maintenance / process / limit) moves from the attachment to
     the goal, optional. `outcome` stays on the horizon.
   - **Checkpoint review** decides per goal of that horizon (keep / adjust / end /
     replace); renew / end act on the horizon. "Adjust" edits the goal's tiers
     (history kept as now).
   - **Delete horizon** deletes its goals and reviews after a confirm that names
     how many goals; sessions, projects and tasks are never touched. **End
     horizon** ends its goals on the same day.
   - **Day colour / streak:** worst state over the active day goals of horizons
     running that day. A goal of an ended or not-yet-started horizon does not count.
   - **"One active goal per rule"** is per horizon (same horizon + scope set +
     period + measure).
   - **Migration 011** (live DB is v10 after 6150d90 is installed; check first):
     each existing goal gets the horizon that has its project attached (first by
     position); otherwise the first live horizon; if there is no horizon, create one
     open-ended horizon "Goals" starting on the goal's start day. Then drop
     `horizon_projects`, and move checkpoint decisions from attachment to goal.
     Backup before install.
   - **App:** the Horizons page is the home of goals: each horizon card shows Day N
     / length / block / next checkpoint and its goals (state colour, minutes vs
     floor / normal / ceiling); Edit opens the horizon form plus its goals with
     add / edit / delete, the goal form including Counts / Except. The separate
     Goals page goes away (its nav entry opens Horizons) unless a piece of it is
     still needed; the weekly Review page reads goals grouped by horizon.
   - **Reports (item 8) follows this model:** Today shows each running horizon
     with its goals; a horizon's report page charts its goals.
   - Update plan.md, data-model.md, protocol-v1.md, README, fixtures and tests.
10. **More report ranges (user, 2026-12-03).** The per-horizon report page range
   switch becomes: **Day · Week · Month · Block (100 days) · All (whole horizon,
   e.g. 1000 days) · Custom**.
   - Day: that day's goals, hours by hour of day, sessions list.
   - Custom: pick from-date and to-date (inside or outside the horizon's span,
     clipped to its start and today); every section works on that range, with
     bars per day up to ~60 days, per week up to ~1 year, else per month.
   - Previous / next steps by the range's own length (Custom moves by its length).
   - The chosen range is remembered per horizon while the app runs.
   - Same five sections for every range; empty ones show one line.
11. **Choosing projects must be obvious (user, 2026-12-03: "there is no place to
   attach a project … it's just recording all").** The user's first live goal was
   saved as all work because Counts was a collapsed "All work · Choose" line.
   - In the goal form, **Counts is open by default**: the project list (and epics /
     routines under each) is visible as toggle chips without pressing "Choose".
   - **No silent all work.** A new goal needs either at least one Counts entry or
     an explicit "All work" chip/toggle; "Add goal" stays disabled until one is
     chosen, with a one-line hint.
   - **A horizon remembers its projects:** a new goal in a horizon starts with
     Counts = the projects the horizon's other active goals count (editable); the
     first goal starts empty.
   - **Every goal row shows what it counts**: "Counts: Quran" / "All work except
     Work" on the horizon card, report pages and widget chip tooltip.
   - **The horizon card shows its projects** as chips under the title ("Quran,
     Literature" or "All work"), derived from its goals.
12. **Charts first, and one set of button rules (user, 2026-12-03: hours per day
   must be a graph, not a table; the horizon card's Edit / End / Delete / Report /
   Block in one row with one colour is "horrible").**
   - **Charts:** every report range (Day, Week, Month, Block, All, Custom) and the
     Today day report show **hours per day as a bar chart** by default (Day:
     hours by hour of day). Table is a small secondary toggle, never the default,
     never the only view. Verify on a copy of the LIVE database, not only seeded
     data, that the chart renders (the user saw a table only).
   - **Design rules** — write them in `docs/design.md` and apply them to every page
     (Horizons, goal rows, Checkpoint, Reports, Review, widget popup):
     1. **One primary action per card**, filled accent colour, bottom-right: "Review
        checkpoint" when one is due, otherwise none. Accent (yellow) is used only
        for the primary action and "needs attention".
     2. **Navigation is the card itself**: click the horizon title/card → its report.
        Remove the separate "Report" and "Block" buttons (Block is a range on the
        report page).
     3. **Edit** is a small neutral icon/text button top-right of the card.
     4. **Rare and destructive actions live in Edit mode**, not on the card: reorder
        (↑↓ or drag), End, Delete. Inside the form: Save (primary) and Cancel on the
        right; End (neutral outline) and Delete (red text, separated on the left)
        at the bottom, each with a confirm.
     5. **Colour has one meaning each**: green / yellow / red / blue are goal and
        day states only, never button colours; red on a button means destructive
        only; everything else is neutral.
     6. **Same action, same place, same look** on every page: goal rows get the
        same pattern (row click = history/report, edit icon top-right, End/Delete
        inside the goal's edit form).
   - Before/after screenshots of Horizons, goal row, Checkpoint and Reports in the
     report to the user.
13. **Range and grouping are separate controls; bars are clickable (user,
   2026-12-03, screenshots of the live Week and Month pages).**
   - **Bugs seen live (Month → "Hours per week"):**
     - Week bars are labelled "1 Dec, 7 Dec, 14 Dec …": mixed start days. A week
       bar is labelled by its range, "30 Nov – 6 Dec" (short form "30 Nov–6"),
       Monday-first like the rest of the app; a week cut by the range edge is
       marked partial.
     - The floor/standard ticks on a week bar show the DAILY values (45m / 1h). A
       bucket's ticks are the sum for that bucket: daily goals × the bucket's days
       (inside the horizon) plus week/month goals pro-rated, the same rule as the
       accepted line rule.
     - Y axis: one time format everywhere ("0", "45m", "1h 30m", "2h 15m"), scaled
       to the bucket totals.
     - Goal trend with one point shows a lone dot and one label: show the point
       with its value and the target line labelled, or "1 period so far".
   - **Two separate controls on the report page:**
     - **Range** (what period): Day · Week · Month · Block · All · Custom, with
       prev/next.
     - **Show by** (bar size): Hour · Day · Week · Month. Only sensible options
       are enabled (Day range → Hour; Week → Day; Month → Day or Week; Block/All/
       Custom → Day, Week or Month). Default: Day for Week/Month, Week for Block,
       Month for All longer than a year.
   - **Selected bar:** click a bar to select that day/week/month; a details panel
     under the chart shows that bucket's goals (minutes vs floor/standard/ceiling,
     state), its sessions (for a day) and its hour-of-day bars. Click again or Esc
     clears it. Double-click a day bar opens the Day range on that day.
14. **Line charts, projects back on the horizon, a real horizon layout (user,
   2026-12-03: "show them not in bars, dots connected with lines like the
   Statistics Trends page"; "the horizon UI is still trash and no project edit or
   attachment"). Supersedes the bar wording in items 8, 12A and 13 and the
   "no attachment" part of item 9.**
   - **Charts = the Statistics Trends line chart** (`statistics/LineChart.qml`,
     as in ChartsView): dots joined by lines, one point per bucket (hour / day /
     week / month per "Show by"). Dot colour = that bucket's state. Floor and
     standard are reference lines (dashed; stepped where the per-bucket value
     changes). Applies to hours, goal trends, hour of day, the Today day chart and
     the selected-bucket panel. No bar charts anywhere in Reports or Today. Click a
     dot = select the bucket (item 13 behaviour).
   - **Projects belong to the horizon again, editable:**
     - Bring back a simple `horizon_projects (horizon_id, project_id, position,
       added_on)` in migration 012, back-filled from each horizon's goals' Counts.
     - In the horizon's Edit: a **Projects** section with the horizon's projects as
       chips (× to remove) and **+ Add project** (picker of all projects). Removing a
       project that a goal counts asks to confirm and removes it from those goals'
       Counts; a goal left with nothing is flagged, not silently made all-work.
     - Goals inside the horizon pick their Counts **from the horizon's projects**
       (default: all of them; can narrow to some projects, epics or routines).
       Picking a project outside the horizon in a goal adds it to the horizon.
     - CLI: `salah horizon project add|remove <horizon> <project>`.
   - **Horizons page layout (master / detail, follow docs/design.md):**
     - Left column: list of horizons — name, Day N / length (or ∞), today's colour
       dot; ended ones folded at the bottom; "+ New horizon" at the top.
     - Right: the selected horizon —
       1. Header: name, outcome line, a thin progress bar of Day N / length, next
          checkpoint; **Edit** top-right (neutral); **Review checkpoint** filled
          accent only when due.
       2. **Projects**: chips (colour dot + name).
       3. **Goals**: one row each — "Counts: …", period, minutes vs floor /
          standard / ceiling meter, state colour; row click = its trend.
       4. A small line chart of the last 14 days (hours, with floor/standard lines);
          "Open report →" link to the Reports page for this horizon.
     - Edit mode replaces the right side with one form: name, start, length or
       open-ended, checkpoint interval, outcome; Projects editor; Goals list with add /
       edit; at the bottom Save (primary) and Cancel on the right, End (neutral) and
       Delete (red text) on the left, each with a confirm.
   - Before/after screenshots of Horizons (view and edit), a goal form, and the
     Reports Week and Month pages on a copy of the live DB.
15. **Unchanged:** tiered goals, day colour rules, streak, session→project link,
   settle days, outcome-test flag, goal Counts / Except lists.

## Done when

`./scripts/test`, `app/bin/test`, clippy and `git diff --check` pass; two horizons
with different starts/lengths show separate Day N, checkpoints and reviews; installed
with a backup of the live DB first; `state.md` and START.md updated. Still not merged
to `main` until the user checks it.
