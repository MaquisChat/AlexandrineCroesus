# 0017 — Import batches and the review queue

- **Date:** 2026-12-17
- **Stage and task:** 2.9a
- **Status:** decided

## What was decided

- **2026-12-17, task 2.9a. The stage plan's step 4 is built as written**, in
  `crates/core/src/import/batch.rs` (`import_file`, `merge_into`),
  `crates/core/src/ledger/review.rs` (`add`, `open_items`, `resolve`) and
  `crates/core/src/import/profile.rs` (`save_mapping`, `saved_mappings`).
  The vault module's one change (migration `0003`) is recorded in note 0014.
- **2026-12-17, task 2.9a. Builder choices** that the stage plan leaves open:
  - **`Merged` is refused when one batch has raw records pointing at both
    rows.** A question claims nothing (note 0016), so a later row of the same
    file can merge into the question's candidate; merging the question's row
    into it too would join two rows of one file, which design 11.1 forbids.
    The check covers any batch, not only the item's.
  - **`Merged` needs equal amounts**, except for
    `match.pending_amount_changed`, where the candidate must still be pending
    with one split. A merge otherwise keeps the candidate's amount and would
    drop the other without a trace; a candidate that became posted since the
    question was asked has had its posted version arrive already.
  - **The deleted row's change rows of other batches move to the candidate**,
    as its raw records do, before the row is deleted. Without this the
    `import_changes` cascade deletes a later batch's `matched` row for the
    row, and undoing the item's batch (2.9b) would no longer wait for that
    later batch, which still holds a raw record merged into the candidate.
    Review items that named the deleted row as their candidate are left to
    the table's `ON DELETE SET NULL`, so `Merged` is refused on them and the
    owner keeps both or dismisses (2026-12-17, review of task 2.9a: open ones
    now name the candidate instead, below). 2026-12-17, task 2.9b: only the `matched`
    and `review` change rows move; a field's change row holds the deleted
    row's own old value and goes with it (note 0018).
  - **A merge that changes no field writes only its `matched` row** and
    leaves `updated_at` as it was, so a row merged by an overlapping file
    does not count as edited since its own import (2.9b's `edited_since`).
  - **A new amount gives the candidate a new split**, with the old split's
    category and note, through `transactions::set_amount` (new ids, then the
    old ones deleted), so 2.9b can put the old split back by its id from the
    `splits` change row. A split's item is not carried; items arrive in
    stage 7, and the change row keeps the old `item_id` for undo.
  - **Every write to a transaction goes through `ledger::transactions`**,
    which stays the only writer: it gains `set_columns` (the merge's fields
    and `updated_at` in one statement, so a fingerprint and its ordinal move
    together under the unique index), `set_amount`, `delete` and
    `lowest_free_ordinal`. The stage plan's file list did not name
    `transactions.rs`; it now does.
  - A `PossibleDuplicate` item carries the new row's raw record as well as
    the row and the candidate. Open items come in id order.
  - The closing balance is stored on the batch row when it is inserted; the
    anchor's date must be strictly earlier than the file's; a sum that does
    not fit in 64 bits counts as a mismatch, not a failure.
  - A file's last four characters are compared with the account's without
    regard to ASCII letter case.
  - `save_mapping` for a heading already mapped replaces the stored text and
    keeps the first `created_at`; `saved_mappings` returns them in the order
    first saved, after the built-in profiles in `import_file`.
  - `ImportRequest` prints its byte count, never its bytes, when debugged.
  - `stored_text!` in `ledger/mod.rs` now writes `rusqlite`'s types with full
    paths, so that `review`, declared after it, uses it with no imports.
  - A parsed reading with no decision cannot happen (the decisions are made
    over the same readings in the same order); should it, the import fails
    with `database.failed code=-1` and writes nothing.
- **2026-12-17, task 2.9a. The stage plan is corrected in step 1, step 2 and
  the file list.** Step 1: `answering_merged_replaces_a_pending_hold_with_its_posted_amount`
  reads the item's id into `question` before `resolve` takes
  `s.conn_mut()`; Rust 1.97 refuses the line as written (`cannot borrow s as
  immutable because it is also borrowed as mutable`). Task 2.9b's
  `undo_is_blocked_by_a_merge_answered_into_its_row` has the same line and
  the same fix. Step 2: Rust 1.97 reports `unresolved import` for
  `import::batch`, `ledger::review` and `profile::save_mapping`, and `cannot
  find function` `fixture_accounts`, `import`, `stored` and `dump`, the
  support helpers step 4 adds. Decisions 14 and 32 gained dated lines.
- **2026-12-17, task 2.9a. Tests added beside the plan's**, in
  `crates/core/tests/batches.rs`: `Merged` refused when a row of the same
  file merged into the candidate; refused for a linked candidate, `Linked`
  refused, an answered item not found again; the change rows and old values
  of a merge into a manual row, and a fingerprint merge into a posted file
  row writing only `matched` with `updated_at` unchanged; an answered merge's
  change rows (amount and old split) under the item's batch, with a later
  file's `matched` row moved to the candidate; the log row, a QIF file that
  needs its date order, an unknown layout and an unknown account writing
  nothing, and a request's debug form; the mapping rules and a mapping
  replaced. Inline: `transactions.rs` (`columns_amounts_ordinals_and_deletion`)
  and `review.rs` (the stored texts).
- **2026-12-17, review of tasks 2.8 to 2.9b. Raw records keep what each
  row was read as** (stage plan decision 36, task 2.9a steps 3 and 4).
  Found by the review: a merge into a posted row keeps that row's fingerprint,
  and a `Merged` answer deletes the row that held the other; the row is then
  same source for the merging file's profile (decision 30), so that profile's
  next file found nothing by fingerprint, could not merge loosely, and created
  the purchase again, with no question when the row lay outside its days (a
  different-wording answer, a look-alike answer, a same-day loose merge from
  another format, all seen). Now:
  - `raw_records` gains `fingerprint` and `fingerprint_ordinal`: for a row
    that was read, its fingerprint and its ordinal among the file's rows (the
    ordinal the next file holding the row will give it); NULL for an
    unreadable row, which the table checks. Two indexes serve the lookups by
    row and by fingerprint. Migration `0003` is changed in place: it had not
    left the build machine, and no vault but a test's holds version 3. The
    vault module's code is unchanged (`db.rs` still registers the file).
  - `stored_rows` loads each row's `source_kind` (note 0016) and its aliases,
    the fingerprints and ordinals its raw records were read as other than its
    own, so the fingerprint layer finds the row by them. A `Merged` answer
    moves the deleted row's raw records with their fingerprints, and an undo
    deletes its batch's raw records, so aliases need no table or step of
    their own.
  - `transactions::lowest_free_ordinal` counts those ordinals as used, leaving
    out the raw records of the row it is asked for, so a new row never takes
    a pair a raw record already answers to.
  - 2026-12-17, re-check of tasks 2.8 to 2.9b: an undo that puts a
    fingerprint back now counts those aliases as holding the pair too, and
    waits for the later batch whose raw record holds it (note 0018); putting
    a row back beside an alias had let the next file merge one bank row into
    two transactions.
- **2026-12-17, review of task 2.9a. A `Merged` answer hands other questions
  its candidate.** Before the row is deleted, every other open item that
  named it as its candidate names the candidate instead, unless that item is
  about the candidate itself or one batch has raw records pointing at its row
  and at the candidate (two rows of one file never merge); those keep the
  table's `ON DELETE SET NULL`, as before. Found by the review: a look-alike
  answered `Merged` left a different-wording question about the same
  purchase with no candidate, so it could never be merged. The change is not
  recorded for undo: undoing the answer's batch deletes the row those items
  named, so they could not name it again, and they keep naming the
  candidate. This replaces the earlier bullet's "left to the table's `ON
  DELETE SET NULL`" for such items.
- **2026-12-17, review of tasks 2.8 to 2.9b. Tests added** in
  `crates/core/tests/batches.rs`:
  `a_loose_merge_into_another_formats_row_is_found_by_that_formats_next_file`,
  `a_merge_answered_into_a_posted_row_is_found_by_the_next_file` (for
  `match.different_wording`, `match.other_source_other_day` with a next file
  starting after the kept row's date, and `match.same_source_lookalike`),
  `weekly_purchase_after_another_formats_row_is_asked_not_merged`,
  `twins_read_in_two_formats_can_both_be_merged`,
  `a_merged_answer_hands_other_questions_its_candidate`; inline in
  `transactions.rs`,
  `new_splits_set_updated_at_and_raw_record_fingerprints_take_ordinals`.

## Why

The stage plan's step 4 fixes the order of an import and the main rules of
an answer (decisions 14, 15, 16, 17 and 32); the choices above settle the
rest so that two rows of one file never merge, no amount is dropped by an
answer, and every change a batch or an answer makes is held by a change row
that 2.9b's undo can walk back.

## What else was considered

- Letting a question claim its candidate in the matcher, instead of refusing
  the answer: rejected in note 0016.
- Leaving the deleted row's change rows to the cascade: simpler, but undo
  could then restore a candidate under a later batch that merged into it.
- Updating the split's amount in place: keeps its id, but 2.9b restores the
  old split by inserting it with its id, which would collide.

## What changes because of it

New: `crates/core/migrations/0003_import.sql`,
`crates/core/src/import/batch.rs`, `crates/core/src/ledger/review.rs`,
`crates/core/tests/batches.rs`. Changed: `crates/core/src/vault/db.rs`
(migration 3, note 0014), `crates/core/src/ledger/transactions.rs`,
`crates/core/src/ledger/mod.rs`, `crates/core/src/import/profile.rs`,
`crates/core/src/import/mod.rs`, `crates/core/src/error.rs` (three
variants, 54 codes), `crates/core/src/log.rs` (`import.committed`),
`crates/core/tests/support/mod.rs`, `crates/core/tests/vault_versions.rs`
(database version 3). No dependency changed. The owner sees nothing yet;
the command-line tool imports files from task 2.15.

2026-12-17, review of tasks 2.8 to 2.9b: `crates/core/migrations/0003_import.sql`
(two columns and two indexes on `raw_records`), `crates/core/src/import/batch.rs`,
`crates/core/src/ledger/review.rs`, `crates/core/src/ledger/transactions.rs`,
`crates/core/tests/batches.rs` and the stage plan changed. No dependency
changed; the vault and network modules' code is untouched.
