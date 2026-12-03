# Design rules: actions and colour

The app (`app/src/qml/`) and the widget popup (`plugin/local.salah/`) follow
these rules on every page. New UI reuses the shared controls below instead of
styling buttons per page.

## Actions

1. **One primary action per card or form.** It is filled with the accent and
   sits bottom right. On a horizon card (Horizons and Reports) it is "Review
   checkpoint", shown only while a checkpoint is due; otherwise the card has
   none. In a form it is Save.
2. **The card is the navigation.** Clicking a horizon card or its title opens
   its report. There are no Report or Block buttons; Block is a range on the
   report page. A goal row opens its history the same way; a horizon's name in
   the Today day report opens its report.
3. **Edit is small and neutral, top right** of the card or row.
4. **Rare and destructive actions live only in Edit mode**: reorder (↑ ↓), End
   / Reopen, Delete. In the form: Cancel and Save (primary) on the right;
   Delete (red text) and, after a gap, End (neutral) on the left. Each of End
   and Delete asks first (a `ConfirmDialog`, or an inline "…? / Keep" in a
   row).
5. **Colour has one meaning each.** Green, yellow, red and blue (over) are
   goal and day states only, never button colours. Red on a button means
   destructive. The accent means primary or "needs attention" (a due
   checkpoint). Everything else is neutral, including selected chips and
   segments and data with no state (hour-of-day bars, minutes per project).
6. **The same action has the same place and look on every page** (Horizons,
   goal rows, Checkpoint, Reports, Review, Today, widget popup).

## Controls (`app/src/qml/controls/`)

| Control | Use |
| --- | --- |
| `AppButton` | Every button. `role`: `"primary"` (filled accent), `"neutral"` (outline, default), `"destructive"` (red text). `primary: true` is shorthand for the primary role. `compact: true` is the small size (Edit, actions inside a card or row). |
| `Segmented` | One choice among a few: report Range and Show by. Neutral; the selected segment is raised, not accent. Segments are named `namePrefix + id` and expose `selected`. |
| `ChoiceChip` | A choice in a form (kind, Counts, decisions, focus project). Selected is the neutral raised surface, with an optional colour dot. |
| `ChartModeToggle` (`statistics/`) | Chart / Table switch; neutral, selected raised. |
| `ConfirmDialog` | Asks before End or Delete. `danger: true` gives the confirm the destructive role; otherwise it is the dialog's primary. |
| `Card` | Card surface (`panel`, `border`, `theme.radius`). A clickable card (a `Pane`) uses a `TapHandler` with `gesturePolicy: TapHandler.ReleaseWithinBounds`: buttons on top keep their own clicks, and a `MouseArea` in the background would sit under the Pane, which takes every press. |
| `FilterChip` | An active filter (accent tint: it is a live state, not a choice). |

Widget popup: the kit's `qs.Ui` `Button` for neutral actions,
`PrimaryButton.qml` for its one primary action (the due checkpoint), and
`Commons.Color.urgent` as the foreground of destructive buttons (Delete, its
Yes, remove session).

## Palette (`Main.qml`, `theme`)

| Token | Value | Meaning |
| --- | --- | --- |
| `theme.accent` / `accentColor` | Omarchy theme accent (default `#FFD60A`) | source of the accent |
| `primaryFill`, `primaryFillPressed`, `primaryText` | accent at 86 % / 66 %, dark text | primary button |
| `attentionText`, `attentionFill`, `attentionBorder` | accent tints (= `selectedText/Fill/Border`) | "needs attention" badges and banners |
| `text` | `#f1efe9` | body text |
| `muted` | `#8f8a80` | secondary text |
| `panel`, `card` | `#1b1a17`, `#201f1b` | surfaces |
| `border` | `#34312a` | outlines, neutral buttons |
| `hoverFill` | `#24221e` | neutral hover |
| `raised`, `raisedBorder` | `#2e2c26`, `#5a554a` | selected chip / segment, hovered card |
| `danger`, `dangerBorder` | `#d9786a`, `#5a2f29` | destructive button text and outline, error text |
| `neutralMark` | `#8a857a` | data bars without a state |

Goal and day states (`goals/GoalText.js` `stateTint`, `reports/ReportText.js`
`dayTint`): green `#6c9a64`, yellow `#c49a45`, red `#b5574a`, over `#6a8fb3`,
none/paused `muted`. Use them for state only: bars, dots, values.

No bright white fills; surfaces stay dark and muted. Dynamic strings use
`Text.PlainText`.
