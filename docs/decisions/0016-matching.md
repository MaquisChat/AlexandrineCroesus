# 0016 — Matching: the three layers, the thresholds and the questions

- **Date:** 2026-12-17
- **Stage and task:** 2.8
- **Status:** decided

## What was decided

- **2026-12-17, task 2.8. The stage plan's decisions 12, 13, 30 and 31 are
  built as written**, in `crates/core/src/import/matcher.rs` (`decide`) and
  `crates/core/src/settings.rs` (`Settings`). The thresholds are a struct with
  defaults that the caller passes in: 7 days and 600 thousandths of shared
  words for the loose layer, 5 days for a transfer, 7 days for a rate, 3 and
  10 percent, and 0.5 to 2.0 dollars per euro (as hundred-millionths). It sits
  beside stage 1's settings functions and stores nothing until stage 3's
  settings screen. The loose layer merges only into a row that is not "same
  source"; a same-source look-alike inside the file's days, a pending row with
  another amount, and a row with too few shared words are questions, never
  merges.
- **2026-12-17, task 2.8. Builder choices** that the stage plan leaves open:
  - **Only a merge claims a stored row.** A question names its candidate and
    leaves it open to the file's later rows, so a later row can still merge
    into it, and two questions can name one row. A question that claimed its
    candidate would hide it from those rows: a pending or manual row whose
    real posted version comes later in the file than a near miss would stay
    beside it with nothing in the queue, the silent double that decision 31
    rules out. The cost: a question can name a row that another row of the
    same file merged into, where answering `Merged` would join two rows of one
    file (design 11.1 says they never merge). Task 2.9a's `resolve` is the
    place to refuse that answer, for example when the candidate already
    carries a raw record of the question's batch; its plan does not say so
    yet, and is left to that task. 2026-12-17, task 2.9a: done, for a raw
    record of any one batch pointing at both rows (note 0017).
  - "Nearest" is the fewest days between posted dates, in either direction,
    then the lowest id; "within `loose_match_days`" includes the last day (7
    days apart is in, 8 is out). Where an exact layer finds several rows, the
    lowest id wins.
  - The file's first and last days are its earliest and latest posted dates,
    whatever the order of its rows.
  - Words are the cleaned description split on spaces, empty pieces dropped,
    as a set: a word written twice counts once. Two descriptions with the same
    words always share enough, two empty ones included (0 is at least 0). The
    counts are multiplied as 64-bit whole numbers that stop at their largest
    value rather than wrap.
  - "Another amount of the same sign" means both amounts below zero or both
    above, and different. A zero amount shares a sign with no other, so it
    never raises `match.pending_amount_changed`. That question is raised only
    for a posted incoming row, as the plan says; a pending incoming row (stage
    4's connections) raises it for no row.
  - `Settings` checks no bounds yet: a share above 1,000 thousandths would let
    no two different descriptions match. Stage 3's settings screen sets the
    bounds when it stores the owner's changes.
  - `Incoming`, `Stored`, `Decision` and `Settings` derive `Debug`, `Clone`,
    `PartialEq` and `Eq`; `Layer` also `Copy`.
- **2026-12-17, task 2.8. The stage plan is corrected in step 2, step 3 and
  step 5.** Step 2's expected failure: besides `cannot find type` `Settings`,
  `Incoming`, `Stored` and `cannot find function` `decide`, Rust 1.97 reports
  `cannot find struct, variant or union type` `Incoming` and `Stored`,
  `cannot find type` `Decision`, `Layer`, `Status` and `AccountId`, `cannot
  find function, tuple struct or tuple variant` `TransactionId` and
  `AccountId`, and `cannot find function` `clean_description`, `fingerprint`
  and `ordinals`. The last three and `AccountId` come into the tests through
  the test module's own `use` lines, because `decide` does not use them.
  Step 3 gains the claiming rule above, and decision 31 a dated line saying
  so. Step 5's `git add` gains `docs/decisions`, which holds this note.
- **2026-12-17, task 2.8. Tests added beside the plan's**, inline in
  `matcher.rs`: no rows; a merge claiming its row and a question not; the
  identifier layer first, with the lowest unclaimed id; the fingerprint layer
  needing the same ordinal, with the lowest id; only open rows as candidates,
  and the nearest, lowest id named; a look-alike from the file's first day to
  its last; the three questions in the stated order; the pending question's
  sign, days, words and posted row; the thresholds taken from `Settings`,
  with 3 of 5 words exactly enough; words as sets. In `settings.rs`, the
  defaults pinned.
- **2026-12-17, review of tasks 2.8 to 2.9b. Three changes to `decide`**,
  each with a dated line in the stage plan (task 2.8's interfaces and steps 1
  and 3, decisions 13, 31 and 36, review focus 2 and 4):
  - **A row from elsewhere is merged loosely only on its own day.** When the
    one open candidate is posted, not same source and not manual (a file of
    another profile or a connection reached it) and is dated another day than
    the incoming row, the row is created with a question,
    `match.other_source_other_day`. Found by the review: last week's coffee
    read as QIF, then a CSV file holding only this week's coffee five days
    later, merged it away with no trace (created 0, merged 1), because a
    merge into a posted row keeps that row's date. A manual or pending row
    still merges on another day: it takes the incoming row's date and loses
    nothing. Beside other open rows it is still one of several.
  - **Questions spread over the candidates.** Every question of the loose
    layer names, among the rows its rule allows, the nearest one that no
    earlier question of the same file named, and the nearest of all only when
    every one was named. Found by the review: twins read as CSV and then as
    QIF in other words raised two questions naming the same CSV twin; after
    the first `Merged`, one file's raw records pointed at that twin, so task
    2.9a refused the second `Merged` and three rows stood for two purchases.
  - **The fingerprint layer reads aliases.** `Stored` gains `aliases`, the
    fingerprints and ordinals the row's raw records were read as (task 2.9a,
    note 0017), and pass 2 merges into a row whose own pair or one of whose
    aliases is the incoming row's. `Stored` also gains `source_kind`, which
    the rule above reads.
  - The plan's test helper `st` fills the two fields (a row that is not same
    source is a manual one, which keeps every expected decision), and a new
    helper `elsewhere` gives a posted row of another profile, now used by
    `same_days_in_csv_then_ofx_merge_or_ask`.
  - Tests added inline in `matcher.rs`:
    `a_posted_row_from_elsewhere_merges_only_on_its_own_day`,
    `the_fingerprint_layer_finds_a_row_by_what_its_raw_records_were_read_as`,
    `questions_of_one_file_spread_over_equally_near_candidates`; and in
    `crates/core/tests/batches.rs`,
    `weekly_purchase_after_another_formats_row_is_asked_not_merged` and
    `twins_read_in_two_formats_can_both_be_merged` (note 0017).
  - Cost: two formats of one bank that date a purchase one or two days apart
    now raise a question for each such row instead of merging it. A question
    is safe; a wrong merge lost a purchase.
- **2026-12-17, re-check of tasks 2.8 to 2.9b. Questions spread only over
  rows equally near.** A question still names a row no earlier question of
  the file named, but only among the rows the fewest days away; a farther row
  is never named while a nearer one is allowed (`nearest_unnamed`; the stage
  plan's task 2.8 step 3 item 4 and decision 31 have dated lines). Found by
  the re-check: another format held coffees of 4.50 on the 13th and the 16th,
  and a file held a 4.50 newspaper of the 13th, then the 13th's coffee in
  other words. The newspaper was asked about the 13th's coffee (too few
  shared words), so the real duplicate was asked about the 16th's coffee.
  Both answered truthfully ("kept both" twice), the 13th's coffee stayed
  counted twice and no file asked again. Twins lie on one day, so they still
  spread and can both be merged. The test
  `questions_of_one_file_spread_over_equally_near_candidates` had asked for
  the opposite, a farther row for the second question; its last case now
  expects the nearer row twice. Tests added:
  `an_earlier_question_never_sends_a_later_row_to_a_farther_candidate`
  (inline in `matcher.rs`) and
  `an_unrelated_question_never_sends_a_duplicate_to_a_farther_row` (in
  `crates/core/tests/batches.rs`). Cost: two questions of one file can still
  name one row when it is the only nearest; a second `Merged` on it is then
  refused (note 0017) and the owner keeps both or undoes the file, as before
  this note's previous change.

## Why

Design 11.1 names the three layers and says thresholds are defaults the owner
can adjust, but leaves the measure of "sharing most of their words", what a
near miss becomes and how a file's rows share the stored ones to the builder.
The stage plan settles the main points (decisions 12, 13, 30, 31) with review
focus 2 and 4 in mind; the choices above settle the rest so that no purchase
is merged away and no near miss is doubled without a question.

## What else was considered

- A question claiming its candidate: each stored row would then be named by
  at most one row of a file, but a pending or manual row could stay beside its
  posted version with nothing in the queue, as above.
- Measuring shared words over the smaller description: decision 31 keeps the
  union, and a smaller base would merge a one-word manual entry into anything
  that contains that word.

## What changes because of it

New: `crates/core/src/import/matcher.rs`. Changed: `crates/core/src/settings.rs`
(the `Settings` struct and its defaults; nothing is stored),
`crates/core/src/import/mod.rs` (declares `matcher`). No dependency changed
and the vault module is untouched. The owner sees nothing yet; task 2.9a calls
`decide` when a file is imported.

2026-12-17, review of tasks 2.8 to 2.9b: `crates/core/src/import/matcher.rs`
(`Stored`, `decide`, its tests) and the stage plan changed; no dependency
changed and the vault module is untouched.

2026-12-17, re-check of tasks 2.8 to 2.9b: `crates/core/src/import/matcher.rs`
(`nearest_unnamed`, its tests), `crates/core/tests/batches.rs` and the stage
plan changed; no dependency changed and the vault module is untouched.
