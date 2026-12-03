# Architecture and layering

Each rule has one home. A rule implemented in two layers will drift, as the horizon branch
showed (see `docs/work/horizon/review.md`). Code review rejects a change that breaks these rules.

## Layers

| Layer | Owns | Must not |
|---|---|---|
| `crates/salah-domain` | Pure logic with no IO: goal scoring and states (red/yellow/green/over/none/paused, at_most bands, paused periods), tiers, period/bucket/range maths (Monday-first weeks, calendar months, horizon blocks, partial buckets, clipping), Day N and checkpoints, session→goal matching (Counts/Except/all work), validation rules | read the clock, touch SQLite. It may build canonical labels the server sends (range and bucket labels, the Counts text): their one home |
| `crates/salah-store` | Persistence: SQLite, migrations, constraints, row ↔ type mapping, backups | score, bucket or decide states |
| `crates/salah-core` | Use cases combining store and domain: one function per read or write the outside world needs | duplicate a domain rule |
| `crates/salah-protocol`, `crates/salah-cli` | Thin adapters: parse, call core, serialise or render | contain business rules; the CLI calls core (or RPC), never store |
| `app/` (C++ and QML) | Display and input: render what the server returns, including per-bucket state, labels, ranges and the Counts text | compute states, tiers, buckets, ranges, Day N or scope text |
| `plugin/local.salah` | Display of `status.get` and actions | same as the app |

## Rules

1. **One implementation per rule.** Scoring, bucketing, range stepping and session matching live
   once, in `salah-domain`. SQL may pre-filter rows for speed, but the final decision is the
   domain function's. A test pins the SQL and domain results together.
2. **The server sends what the screen shows.** If the UI needs a label ("30 Nov–6 Dec",
   "Counts: Quran", "partial"), a state or a range bound (prev/next, block start), the read returns
   it. QML may format numbers and dates, but must not decide them.
3. **The protocol doc is the contract.** `docs/protocol-v1.md` matches the code exactly. Every
   method has a fixture, and a test fails when a fixture's fields are not in the doc.
4. **Migrations are forward-only and step-local.** Each step runs in one transaction and checks only
   what it changed. The pre-upgrade snapshot is never pruned by the same upgrade run.
5. **Tests live with the rule.** Domain rules get unit tests in `salah-domain`. Core use cases get
   RPC/fixture tests. The app tests check rendering of server data, not arithmetic.
6. **No dead model code.** When a model is replaced, its code, strings, docs and fixtures go in the
   same change.
7. **QML files stay small.** Over ~400 lines, split into components with one job each.
