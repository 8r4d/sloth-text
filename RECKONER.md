# Writer: the Reckoner

A plan for a new kind of document in Sloth Writer: a page of plain lines
that works out the sums a story depends on (dates, ages, journeys, money,
word budgets) with the answers in a margin beside them. It grew out of an
idea for a separate calculator-notepad app built on the text editor, and
was brought into Writer instead, for fiction. Sizes are as in ROADMAP.md:
**S** is an hour or two, **M** about a day, **L** several days.

Written 2026-12-01; the user chose all four areas (story time and dates,
ages, travel, money and made-up units) and asked for these notes before
anything is built.

**Phase 1 built in Writer 2.33.0 (2026-12-03)**, with all five decisions
as recommended: `Meta.reckoner`, one Day 1 per Reckoning, years alone from
18, answers in a column at the right, Gregorian only (a hover note before
1752). reckon.rs (language, pure, tested) and reckon_ui.rs (New
Reckoning, the answers' column, drawn at the editor's `anchor_tops` as
comment cards are: no core editor change was needed). Differences from
the plan:
- Simple ages (`X born = …`, `X's age at …`) came in phase 1; reading
  Born from a profile is still phase 2.
- Answers are left-aligned in their column (next to the text), and the
  column narrows with the window (at most 40% of it).
- A number before an unknown word makes a counting unit (`3 apples + 2
  apples`); on a line without `=`, an unknown word means prose.
- `1 shilling = 12 pence` after `1 crown = 12 shillings` joins the
  families.
- A date says "· N days before Day 1" only within a month of it.
- `40 km at 12 km/h` and `the trial at dusk` work now; speeds by era
  (`at walking`) are still phase 3.

## What it's for

The facts a story has to keep straight and a writer keeps on scraps of
paper: what day of the week the trial falls on, how old Mara is at it, how
long the ferry takes, how many shillings are left. Written once in a
Reckoning, they're worked out every time anything changes, so moving the
trial a week moves everything that hangs off it.

```
Day 1 = 3 March 1887                     Thu 3 Mar 1887
the trial = Day 1 + 9 days               Sat 12 Mar 1887 · Day 10
Mara born = 2 June 1871
Mara's age at the trial                  15 years 9 months
ferry = 40 km at 12 km/h                 3 h 20 min
arrive = the trial + 6 h + ferry         Sat 12 Mar, 21:20
1 crown = 12 shillings
purse = 3 crowns − 20 shillings          1 crown 16 shillings
story = 5,000 words
part 3 = story × 15%                     750 words
```

## The document

- **A kind of document, not a new file type.** Right-click in the binder →
  New Reckoning (beside New Document). It's an ordinary Markdown document
  with `Meta.reckoner: true` (or a first-line marker, see decisions), so it
  syncs, snapshots, backs up and opens anywhere as plain text.
- **The answer margin.** The editor shows each line's answer to the right,
  in the column the comment cards use (core editor: a per-line annotation,
  like `Highlights` but drawn in the margin). Weak text, right-aligned,
  selectable to copy. An error shows as a quiet amber "?" with the reason
  on hover, never a red wall.
- **Prose is allowed.** A line with nothing to work out (no `=`, no number,
  no known name) is a note and gets no answer. `#` headings group lines.
  `<!-- notes -->` are ignored.
- **Left out of compile** and word counts, as Notes are. Lives anywhere,
  most naturally in Notes or Research.

## The language

Kept small and forgiving: it should read like a writer's own notes.

- **Names.** `name = expression` defines it; later lines use it. Names can
  have spaces and apostrophes (`the trial`, `Mara's purse`); the longest
  defined name wins when matching. Redefining a name further down is
  allowed (the new value from there on), and shown with a faint mark.
- **Numbers.** `1,200`, `3.5`, `½`, `15%`. Words for small numbers
  (`three days`) are a stretch goal, not phase 1.
- **Arithmetic.** `+ − × ÷` (and `- * /`), brackets, `of` (`15% of story`).
- **Dates.** `3 March 1887`, `1887-03-03`, `March 3, 1887`. Historical years
  are fine (chrono's proleptic Gregorian; note that Britain changed
  calendars in 1752, so dates before that are a caveat, not a feature).
  Answers show the weekday: `Thu 3 Mar 1887`.
- **Times of day.** `21:20`, `9pm`, `dawn` / `noon` / `dusk` as fixed
  defaults the writer can redefine (`dawn = 6:10`).
- **Durations.** `9 days`, `3 weeks`, `6 h`, `2 years 3 months`. Date − date
  gives a duration (`the trial − Day 1` → `9 days`); date + duration a date.
- **Story days.** `Day 1 = …` makes `Day N` mean that date + N − 1, and any
  date answer also says which story day it is (`· Day 10`). Several
  timelines can each have their own Day 1 (`Book 2 Day 1 = …`)? See
  decisions.
- **Ages.** `X born = date` then `X's age at <date>` (or `age of X at …`) →
  `15 years 9 months` (`15` once over 18? see decisions). Phase 2 reads
  `born` from a character profile's **Born** section: `[[Mara]]'s age at
  the trial`.
- **Units.** Built in: lengths (m, km, mi, league, yard, foot, pace), time,
  speed (km/h, mph, knots), weight (kg, lb, stone), money left to the
  writer. Made-up units: `1 crown = 12 shillings`, `1 league = 3 mi`;
  answers in the largest whole units (`1 crown 16 shillings`), and
  `in shillings` to convert.
- **Travel.** `40 km at 12 km/h` → a duration. Built-in speeds (phase 3):
  `walking` (5 km/h), `horse` (walk 6, trot 13, a day's ride 50 km),
  `coach`, `sailing`, `train (1880s)`, `car`, each redefinable.
- **Word budgets.** `story = 5,000 words`, `part 3 = story × 15%` → `750
  words`. Phase 2 could read a document's target and words:
  `[[The Crossing]] words` → its count now.

## Views

- **Timeline** (phase 2): every line whose answer is a date or time, in
  order, on a strip like the Story Map's ruler, with the gaps between them
  ("4 days later"). Click a point to go to its line.
- **Story days in the inspector** (later): a scene's synopsis or a
  `<!-- day: the trial -->` note could show the date it falls on, from the
  project's Reckoning. Ties in with the Tracker's planned "story-day
  numbers" row (ROADMAP / writer-later).

## Phases

1. **Phase 1, the Reckoning (L).** The document kind and New Reckoning; the
   parser and evaluator (reckon.rs, pure, heavily unit-tested: one test per
   line form above); the answer margin in the core editor; names,
   arithmetic, percentages, dates, weekdays, durations, story days, units
   and made-up units, word budgets. Errors as amber "?" with a reason.
2. **Phase 2, ages and the timeline (M).** Ages from a profile's Born
   section via `[[Name]]`; `[[Document]] words`; the Timeline view.
3. **Phase 3, travel (M).** Speeds by era, `at walking`, departures and
   arrivals with times of day, overnight stops (`+ 1 night`).

## How it would be built

- `writer/src/reckon.rs`: tokenizer → expressions → values (`Number`,
  `Quantity { amount, unit }`, `Date`, `DateTime`, `Duration`, `Text`),
  evaluated top to bottom with an environment of names. Pure functions,
  one result per line: `Vec<Option<Result<Value, String>>>`.
- `writer/src/reckon_ui.rs`: New Reckoning, recompute on edit (cheap: a
  page of lines), hand the answers to the editor's margin, the Timeline.
- `core/src/editor.rs`: a `margin: &[(line, String, tone)]` in
  `Highlights` (or alongside it) drawn right-aligned beyond the text
  width, reusing the comment cards' column maths.
- No new dependencies: chrono is already there.
- The web helper shows a Reckoning as plain text (answers aren't worked
  out on the web) unless it's later ported to JS.

## Decisions to make before building

1. **How a document is marked as a Reckoning.** Recommendation:
   `Meta.reckoner: true` (set by New Reckoning, toggled in the inspector),
   so the text stays clean. Alternative: a first line `<!-- reckoning -->`,
   which survives copying the file anywhere.
2. **One timeline or many.** Recommendation: one `Day 1` per Reckoning
   (several Reckonings for several timelines), simpler to read.
3. **Ages for adults.** Recommendation: years and months under 18, years
   alone from 18.
4. **Where the answers go.** Recommendation: the right margin. Alternative:
   inline after ` → ` in faint text (works in narrow windows, but sits in
   the text column).
5. **Calendars.** Recommendation: Gregorian only, with a note for dates
   before 1752; invented calendars (a 13-month year) only as a later idea.
