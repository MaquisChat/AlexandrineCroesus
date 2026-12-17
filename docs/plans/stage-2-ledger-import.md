# Stage 2 — Ledger and file import: implementation plan

> **For whoever builds this, human or AI, in any tool.** Work through the tasks in order, one at a time. Steps use checkbox (`- [ ]`) syntax; tick each as you finish it, and tick the matching box in `docs/plan.md` when a task is done. Read `AGENTS.md` first.

**Goal:** Invented bank files in CSV, OFX, QFX and QIF import into the encrypted vault once and only once, in two currencies, with transfers linked, every import undoable, an open-format export, and a layout-sample tool that never copies a value.
**Architecture:** Everything lives in `croesus-core`. Readers turn bytes into raw records and parsed rows without touching the database; pure functions normalise and match them; `import::batch` writes one batch in one database transaction through the `ledger` interface, the only code that writes ledger rows. The command-line tool is a thin layer over these functions, and nothing in this stage opens a network connection.
**Tech Stack:** Rust 1.97.0. Already in `croesus-core` from stage 1, at the versions in `Cargo.lock`: `rusqlite` =0.43.0 (`bundled-sqlcipher`, `backup`), `sha2` =0.11.1, `age` =0.13.0, `rand` =0.10.4 (only through stage 1's `random_array`, below), `time` =0.3.55 (`formatting`, `parsing`), `serde` =1.0.228, `serde_json` =1.0.157, `thiserror` =2.0.21; `clap` =4.6.10 in the CLI; `tempfile` =3.27.0 (tests). New in this stage, and nowhere else: `csv` =1.4.0, `encoding_rs` =0.8.44, `toml` =1.2.3 (already in `Cargo.lock` through `tauri`'s build tools), `tar` =0.4.46. `quick-xml` is not used in this stage: the OFX reader is in-house.
**Spec:** `docs/design.md` sections 9.6 (export), 9.7, 9.9 (layout sample, safe diagnostic), 11.1, 11.2, 11.5 (the two-currency rules), 12, 14; `docs/plan.md` section 7, stage 2.

## Global Constraints

- Never put real financial data, real exports, real reports or real keys into the repository, a cloud session, a test file, a prompt or a log (design 9.9). The repository is **public**.
- Build and test only against invented data and the services' test modes.
- Development and debug builds, the test server and every automated test open only vaults marked as invented.
- The app writes no sensitive data to disk unencrypted. The only exception is an export the owner explicitly asks for in plain form.
- The app opens no network connection until the owner switches on a feature that needs one. Allowed hosts, compiled in: `beta-bridge.simplefin.org`, `api.enablebanking.com`, `www.ecb.europa.eu`. The list is empty until stage 4.
- Only `core::net` may open a connection.
- Error messages and logs carry codes, field names and internal row numbers. They never carry amounts, descriptions, merchants, account numbers or secrets.
- Amounts are whole numbers of the smallest currency unit with a currency code. No floating-point money anywhere.
- One currency per account. Stored amounts are never converted.
- Every transaction has at least one split. Original descriptions never change.
- Every import is a batch that can be undone.
- Never guess an exchange rate: no rate within 7 days means show both currencies.
- Exact versions are committed. Installs refuse to change them. Package install scripts are off. Build steps are pinned to exact revisions.
- A new version is adopted only after it has been public for 14 days, except a security fix, which is adopted at once with a note.
- Any change to locked versions, the host list, interface permissions, the vault or network modules, or the build workflows needs a dated note in `docs/decisions/`. The automated checks fail without one.
- `just` targets are the only way anything is run.
- Never ask the owner to paste real data into a session. Use the layout-sample tool and the safe diagnostic (design 9.9).
- Do not create a pull request unless the owner asks for one.

Everything else in docs/plan.md section 1 also applies.

## Review Focus

1. **A bank file that is not what its profile expects** (`docs/plan.md` section 6 item 1): another encoding, a byte-order mark, extra lines above or below, columns in a new order, dates in the other order. The owner expects a mapping proposal or a failure with a safe diagnostic, and nothing imported. Task 2.4: `utf8_file_for_a_1252_profile_gets_a_mapping_proposal`, `byte_order_mark_is_skipped`, `extra_preamble_lines_still_find_the_heading`, `extra_footer_line_fails_the_whole_file`, `reordered_columns_get_a_mapping_proposal_with_roles`, `day_first_dates_under_a_month_first_profile_fail_the_whole_file`; 2026-12-17, note 0015: a missing or shorter footer, `missing_footer_line_fails_the_whole_file`, and UTF-8 text under a Windows-1252 profile whose heading is plain ASCII, `utf8_text_never_reads_under_a_windows_1252_profile` (inline in `import/csv.rs`).
2. **Overlap** (section 6 item 2): the same file twice, two files sharing ten days, two identical purchases on one day. The owner expects no duplicate, both twins, and an undo that puts everything back. Task 2.8: `overlap_creates_nothing_new`, `twins_survive_overlap`, `rows_from_one_file_never_merge`, `same_days_in_csv_then_ofx_merge_or_ask`. Task 2.9a: `same_file_again_creates_nothing_and_says_so`, `overlapping_file_adds_only_the_new_rows`, `same_file_into_another_account_is_refused`. Task 2.9b: `import_then_undo_restores_every_table`. 2026-12-17 (review of tasks 2.8 to 2.9b, notes 0016 and 0017): a row that another format reached, merged on the same day or by an answer, is found by that format's next file, and twins read in two formats can both be merged: `a_loose_merge_into_another_formats_row_is_found_by_that_formats_next_file`, `a_merge_answered_into_a_posted_row_is_found_by_the_next_file`, `twins_read_in_two_formats_can_both_be_merged`, `a_merged_answer_hands_other_questions_its_candidate` (task 2.9a); `the_fingerprint_layer_finds_a_row_by_what_its_raw_records_were_read_as`, `questions_of_one_file_spread_over_equally_near_candidates` (inline in `import/matcher.rs`). 2026-12-17 (re-check, notes 0016 and 0018): an earlier question never sends a duplicate to a farther row, and an undo never puts a pair back beside a later file's hold on it, nor hides the owner's edit from the next undo: `an_earlier_question_never_sends_a_later_row_to_a_farther_candidate` (inline in `import/matcher.rs`); `an_unrelated_question_never_sends_a_duplicate_to_a_farther_row`, `undo_waits_for_a_later_file_that_took_the_old_fingerprint`, `undo_waits_for_a_later_raw_record_read_as_the_old_fingerprint`, `undoing_a_later_file_keeps_an_owners_edit_visible`, `an_answer_recorded_after_an_owners_edit_keeps_it_visible_through_both_undos` (task 2.9b).
3. **Ambiguous numbers and dates** (section 6 item 5): `03/04/2026`, `1.234,56`, `1 234,56` with a no-break space, `(12.34)`, a trailing minus, debit and credit columns, another currency's mark. The owner expects the profile's reading or a review item, never a guess. Task 2.1: `same_text_reads_by_the_stated_order`, `french_grouping_and_decimal_comma`, `us_parentheses_and_trailing_minus`, `what_the_profile_does_not_state_goes_to_review`, `currency_mark_must_be_the_accounts`, `debit_and_credit_columns`. Task 2.6: `ambiguous_dates_import_nothing_until_the_order_is_given`.
4. **The same purchase every week.** A coffee of the same price at the same shop a few days after the last one, arriving in an overlapping file. The owner expects two transactions; a careless loose match would fold the new one into last week's and lose it without a trace. Task 2.8: `weekly_identical_purchase_is_not_merged`. Task 2.9a, when last week's row was once a manual entry or came from another format: `once_manual_row_is_protected_like_a_file_row`, `row_merged_from_another_profile_is_protected_for_both`; 2026-12-17 (note 0016), when last week's row came from another format that the new file never reached: `a_posted_row_from_elsewhere_merges_only_on_its_own_day` (inline in `import/matcher.rs`), `weekly_purchase_after_another_formats_row_is_asked_not_merged` (task 2.9a).
5. **A layout sample or diagnostic that still carries a value.** The owner sends these to the builder, so one surviving name or account number is a leak into a public repository. Task 2.14: `no_run_of_four_from_any_input_value_survives`, `other_scripts_digits_and_ofx_identifiers_never_survive`, `text_outside_cells_is_regenerated`, `real_size_file_is_sampled_in_part`, `markers_never_reach_an_error_or_a_diagnostic`. Task 2.15: `layout_sample_shows_the_preview_then_asks_before_saving` (no original value on the screen unless asked).
6. **A real vault reached by a stage 2 command.** Every new command refuses a real vault before any secret is read, and changes nothing. Task 2.15: `stage_2_commands_refuse_a_real_vault_and_change_nothing`.

## File Structure

| File | Responsibility |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `crates/core/Cargo.toml`, `crates/cli/Cargo.toml` | modify: this stage's libraries at exact versions |
| `crates/core/src/lib.rs` | modify: declare `money`, `time`, `ledger`, `import`, `fx`, `export` (stage 1 already declares `error`, `log`, `settings`, `vault`) |
| `crates/core/src/error.rs`, `crates/core/src/log.rs` | modify: this stage's error variants and log codes, each also added to stage 1's tests there (`every_variant`, the count in `codes_are_unique`, `codes_are_stable_text`) |
| `crates/core/src/money.rs` | `Currency`, `Money`, overflow-checked arithmetic, decimal text |
| `crates/core/src/time.rs` | date and instant text forms, the closed list of date formats |
| `crates/core/src/settings.rs` | modify: stage 1's settings table module gains the stage's thresholds struct and its defaults |
| `crates/core/migrations/0002_ledger.sql`, `0003_import.sql`, `0004_fx.sql` | ledger tables and triggers; import tables; exchange rates |
| `crates/core/src/vault/db.rs`, `crates/core/src/vault/mod.rs` | modify: register the three migrations in `MIGRATIONS`; re-export stage 1's `random_array` to the crate (task 2.14) |
| `crates/core/tests/vault_versions.rs`, `crates/core/tests/vault_fixture.rs` | modify: the pinned `PRAGMA user_version`; `fixtures/vault-v1` upgraded to the ledger tables |
| `crates/core/src/ledger/mod.rs` | row-id types and shared enums; re-exports |
| `crates/core/src/ledger/accounts.rs` | institutions and accounts |
| `crates/core/src/ledger/transactions.rs` | the only writer of transactions and splits |
| `crates/core/src/ledger/invariants.rs` | `check_invariants`; `ledger::verify`, stage 1's checks then the ledger rules |
| `crates/core/src/ledger/review.rs` | the review queue |
| `crates/core/src/ledger/transfer.rs` | transfer detection, linking, deferred-debit settlements |
| `crates/core/src/ledger/manual.rs` | manual add and edit through the pipeline |
| `crates/core/src/fx.rs` | rate table, lookup, display conversion, central-bank file reader |
| `crates/core/src/import/mod.rs` | types shared by the readers: raw record, parsed row, failure |
| `crates/core/src/import/numbers.rs` | profile-driven amount reading |
| `crates/core/src/import/shape.rs` | a value's shape and kind, with no value in it |
| `crates/core/src/import/headings.rs` | built-in column-heading words and the role of each |
| `crates/core/src/import/profile.rs` | profile type, TOML form, built-in and saved profiles |
| `crates/core/src/import/detect.rs` | file kind, encoding, separator |
| `crates/core/src/import/csv.rs` | CSV reader and mapping proposal |
| `crates/core/src/import/ofx.rs` | OFX and QFX tokenizer and reader |
| `crates/core/src/import/qif.rs` | QIF reader |
| `crates/core/src/import/normalise.rs` | cleaned description, fingerprint, ordinal |
| `crates/core/src/import/matcher.rs` | the three matching layers as one pure function |
| `crates/core/src/import/batch.rs` | import as one database transaction; undo |
| `crates/core/src/import/layout_sample.rs` | same layout, every value regenerated |
| `crates/core/src/import/diagnostic.rs` | the safe diagnostic text |
| `crates/core/src/export/mod.rs` | the two export entry points and the file name |
| `crates/core/src/export/csv.rs` | one CSV per kind of record |
| `crates/core/src/export/beancount.rs` | the Beancount journal |
| `crates/core/src/export/bundle.rs` | deterministic tar, age passphrase encryption, README |
| `crates/core/tests/support/mod.rs` | shared test helpers (invented vault, fixtures, dumps) |
| `crates/core/tests/ledger.rs`, `readers.rs`, `batches.rs`, `transfers.rs`, `rates.rs`, `export.rs`, `samples.rs` | integration tests, one file per area |
| `data/import-profiles/inv-us-checking.toml`, `inv-us-card.toml`, `inv-fr-checking.toml`, `inv-fr-savings.toml` | profiles for the four invented CSV layouts |
| `crates/fixturegen/src/bank/mod.rs` | the scenario, the file list, `expected.json` |
| `crates/fixturegen/src/bank/csv.rs`, `ofx.rs`, `qif.rs`, `broken.rs` | writers for each format and for the broken set |
| `crates/fixturegen/src/rates.rs` | the invented central-bank rate file |
| `crates/fixturegen/src/main.rs`, `tree.rs`, `manifest.rs` | modify: declare `bank` and `rates`; `GeneratedFile::path` becomes a `String`; `generate()` adds the new files |
| `fixtures/bank/**`, `fixtures/rates/ecb-history-invented.csv`, `fixtures/manifest.json` | generated; never edited by hand |
| `crates/cli/src/main.rs`, `crates/cli/src/vault_cmd.rs` | modify: new commands and exit code 3; `Action::InventedOnly` in stage 1's rules for a real vault; `vault verify` prints the ledger rules |
| `crates/cli/src/ledger_cmd.rs`, `crates/cli/src/sample_cmd.rs` | `account add`, `import`, `import undo`, `review`, `rates`, `export`; `layout-sample` |
| `crates/cli/tests/stage2_cli.rs`, `crates/cli/tests/closing.rs` | command-line tests; the closing test |
| `crates/cli/tests/common/mod.rs`, `crates/cli/tests/vault_cli.rs`, `crates/cli/Cargo.toml` | modify: shared helpers move into `common`; `vault verify`'s exact output gains its last line; `serde_json` for the tests |
| `justfile` | modify: `bean-check` target |
| `docs/plan.md`, `docs/progress.md`, `docs/decisions/` | ticks, section 5 additions, the owner's report, decision notes |

---

**Before task 2.1.** Ask the owner check 1 once (`docs/owner-answers.md` questions 1 to 3); do not wait for the answer, the fallback is the mapping route built in task 2.4. Conventions for every task below:

- Tests that need a database are integration tests in `crates/core/tests/` and begin `mod support; use support::*;` (`support/mod.rs` starts with `#![allow(dead_code)]`, as stage 1's `crates/cli/tests/common/mod.rs` does). Pure functions are tested inline with `#[cfg(test)]`. Test blocks omit `use` lines. A helper used in a test and not defined in this plan is two or three lines the builder writes beside the test.
- A task whose inline tests live in a new module declares that module in its test step (the `mod` line and a file holding only the tests), so the failing run reports `cannot find function` or `cannot find type`, not a missing file.
- Every public type derives `Debug` and `Clone`; types the tests compare also derive `PartialEq` and `Eq`; ids and field-less enums are also `Copy`. The exceptions are named in task 2.14.
- Run `just fmt`, `just lint` and `just test` before every commit step. Tick the roadmap box in `docs/plan.md` in the commit that finishes a task (for a task split into a and b, in b's commit).
- A new `Error` variant is listed as `Variant` (`code`). Its `Display` prints the code and field names only, in stage 1's form (`#[error("code field={field}")]`). No variant may hold text taken from a file or from the owner. Each new variant goes into `every_variant()` in `error.rs`'s tests and raises the count in `codes_are_unique` (34 when stage 1 closed); each new `LogCode` goes into `codes_are_stable_text` in `log.rs`.
- Every `rusqlite` error in this stage's code is mapped by `ledger::transactions::from_sqlite` (task 2.2), which falls through to stage 1's `crate::vault::db::map_sqlite` (`database.failed code=<n>`).
- Randomness comes only from the operating system, through stage 1's `random_array` (task 2.14); `grep -rnE 'thread_rng|rand::rng\(|StdRng|SmallRng|ThreadRng' crates/core/src crates/cli/src` prints nothing (stage 1 security review, item 1).
- No code this stage adds writes a file into the vault folder (`docs/plan.md` 5.4, the vault-folder rule): an export goes only where the caller points `out`.
- A decision note is `docs/decisions/<next free number>-<name>.md` in the format of `docs/decisions/README.md`.
- OFX, QFX, QIF, Beancount and the central bank's rate file are described here from general knowledge of those formats, not from a source read for this project. The tasks say where the builder must mark that and how to confirm it.

### Task 2.1: Money, dates and number reading
**Files:**
- Create: `crates/core/src/money.rs`, `crates/core/src/time.rs`, `crates/core/src/import/mod.rs`, `crates/core/src/import/numbers.rs`, `docs/decisions/<next free number>-stage-2-libraries.md`
- Modify: `Cargo.toml`, `Cargo.lock`, `crates/core/Cargo.toml`, `crates/core/src/lib.rs`, `crates/core/src/error.rs`, `docs/plan.md` (section 4's row for these libraries: `toml` 1.2.3, not 0.9.8; `quick-xml` still looked up only)
- Test: inline in `money.rs`, `time.rs`, `import/numbers.rs`

**Interfaces:**
- Consumes: `Error`, `Result<T>`, `Error::code()` (`docs/plan.md` 5.3).
- Produces:
```rust
// money.rs
pub enum Currency { Usd, Eur }                                  // also derives Hash
impl Currency { pub fn code(self) -> &'static str; pub fn from_code(code: &str) -> Result<Currency>; }
pub struct Money { pub minor: i64, pub currency: Currency }
impl Money { pub fn checked_add(self, other: Money) -> Result<Money>; pub fn checked_neg(self) -> Result<Money>; }
pub fn checked_sum(amounts: impl IntoIterator<Item = i64>) -> Result<i64>;
pub fn decimal_text(minor: i64) -> String;                     // -1234 -> "-12.34", 5 -> "0.05"; never panics, i64::MIN included
// time.rs
pub fn ymd(year: i32, month: u8, day: u8) -> Result<time::Date>;
pub fn date_to_text(date: time::Date) -> String;               // "2026-04-03"
pub fn date_from_text(text: &str) -> Result<time::Date>;       // exactly YYYY-MM-DD
pub fn days_between(from: time::Date, to: time::Date) -> i64;  // to minus from
pub fn now_utc_text() -> String;                               // "2026-12-11T09:30:00.123456Z", always six fraction digits
pub fn today_utc() -> time::Date;
pub enum DateFormat { DmySlash, MdySlash, DmyDot, DmyDash, YmdDash, YmdSlash, YmdCompact, DmySlash2, MdySlash2 }
impl DateFormat { pub fn from_name(name: &str) -> Option<DateFormat>; pub fn name(self) -> &'static str; }
pub fn parse_date(text: &str, format: DateFormat) -> Option<time::Date>;
// import/mod.rs
pub type ReasonCode = &'static str;
// import/numbers.rs
pub enum DecimalMark { Dot, Comma }
pub enum GroupMark { Space, NoBreakSpace, NarrowNoBreakSpace, Apostrophe, Dot, Comma }
pub enum NegativeStyle { LeadingMinus, UnicodeMinus, TrailingMinus, Parentheses }
pub struct NumberFormat { pub decimal: DecimalMark, pub grouping: Vec<GroupMark>, pub negative: Vec<NegativeStyle> }
pub enum AmountCells<'a> { Signed(&'a str), Inverted(&'a str), DebitCredit { debit: &'a str, credit: &'a str } }
pub enum AmountReading { Minor(i64), NeedsReview(ReasonCode) }
pub fn parse_amount(text: &str, format: &NumberFormat, currency: Currency) -> AmountReading;
pub fn read_amount(cells: AmountCells<'_>, format: &NumberFormat, currency: Currency) -> AmountReading;
```
`DateFormat` names, in variant order: `DD/MM/YYYY`, `MM/DD/YYYY`, `DD.MM.YYYY`, `DD-MM-YYYY`, `YYYY-MM-DD`, `YYYY/MM/DD`, `YYYYMMDD`, `DD/MM/YY`, `MM/DD/YY`. Errors: `AmountOverflow` (`money.overflow`), `CurrencyMismatch` (`money.currency_mismatch`), `UnknownCurrency` (`money.unknown_currency`), `InvalidDate` (`time.invalid_date`).

- [x] **Step 1: Add the stage's libraries (a check, not a test).** Before: `cargo tree --locked -p croesus-core --depth 1` lists `time`, `serde` and `serde_json` (stage 1) and none of `csv`, `encoding_rs`, `toml`, `tar`. Add these four to the root `Cargo.toml`'s `[workspace.dependencies]`, as stage 1 does, and `<name> = { workspace = true }` to `crates/core/Cargo.toml`; then run `cargo fetch` once without `--locked` and check that `git diff Cargo.lock` only adds packages (a scratch copy on 2026-12-17 added exactly nine: `core_detect`, `csv`, `csv-core`, `encoding_rs`, `filetime`, `multiversion_no_op`, `ryu`, `simdutf8`, `tar`; `cargo deny` found no advisory and no licence outside the list):
```toml
csv = "=1.4.0"
encoding_rs = "=0.8.44"
toml = { version = "=1.2.3", default-features = false, features = ["parse", "serde"] }
tar = { version = "=0.4.46", default-features = false }
```
Read on crates.io on 2026-12-17: `csv` 1.4.0 published 2025-10-17, `encoding_rs` 0.8.44 2026-10-30, `toml` 1.2.3+spec-1.1.0 2026-11-25 (the version `Cargo.lock` already holds), `tar` 0.4.46 2026-05-18 (0.4.47, of 2026-12-14, is too young before 2026-12-28; the RustSec advisories on `tar` are fixed from 0.4.45). Design 10.3 marks `csv` and `encoding_rs` "not verified": for each of the four, read its page on crates.io and its repository on github.com again that day (last release, whether archived, any new advisory) and write what you found in the decision note. The same note gains one dated line each time a later task changes the vault module (the migrations in 2.2, 2.9a and 2.11a; the `random_array` re-export in 2.14). After: `just setup && just audit && just guards` pass and the `cargo tree` command lists all four. 2026-12-17: done except whether each repository is archived, which is the open line below.
- [ ] **Step 1, still open: read whether each repository is archived.** On 2026-12-17 GitHub refused this session both the four repositories' web pages and its interface for programs ("access to this repository is not enabled for this session"), so the archived mark was not read; the release tags and the last commits, read through `git`, were recorded instead (note 0014), and they do not rule out a repository archived since its last commit (`csv`'s is 2026-08-04). The refusal is not worked around: the owner is asked (AGENTS.md, "Network access") either to enable read access for `BurntSushi/rust-csv`, `hsivonen/encoding_rs`, `toml-rs/toml` and `composefs/tar-rs`, or to open those four pages and say whether any shows the banner "This repository has been archived by the owner". Until an answer arrives the four crates stay adopted on what was read (the fallback). When it arrives, add a dated line to note 0014 and tick this line; an archived repository means its crate is reconsidered, with a decision note, before the next task that relies on it (`csv`, `encoding_rs` and `toml`: task 2.4; `tar`: task 2.13).
- [x] **Step 2: Write the failing tests.**
```rust
// money.rs
#[test] fn overflow_is_an_error_never_a_wrap() {
    let usd = |minor| Money { minor, currency: Currency::Usd };
    assert_eq!(usd(i64::MAX).checked_add(usd(1)).unwrap_err().code(), "money.overflow");
    assert_eq!(usd(i64::MIN).checked_neg().unwrap_err().code(), "money.overflow");
    assert_eq!(checked_sum([i64::MAX, 1]).unwrap_err().code(), "money.overflow");
    assert_eq!(usd(1).checked_add(Money { minor: 1, currency: Currency::Eur }).unwrap_err().code(), "money.currency_mismatch");
    assert_eq!(Currency::from_code("GBP").unwrap_err().code(), "money.unknown_currency");
}
#[test] fn decimal_text_pads_and_signs() { for (minor, text) in [(-1234, "-12.34"), (5, "0.05"), (-5, "-0.05"), (0, "0.00"), (i64::MIN, "-92233720368547758.08")] { assert_eq!(decimal_text(minor), text); } }
// time.rs
#[test] fn same_text_reads_by_the_stated_order() {
    assert_eq!(parse_date("03/04/2026", DateFormat::DmySlash), Some(ymd(2026, 4, 3).unwrap()));
    assert_eq!(parse_date("03/04/2026", DateFormat::MdySlash), Some(ymd(2026, 3, 4).unwrap()));
    assert_eq!(parse_date("3/4/2026", DateFormat::MdySlash), Some(ymd(2026, 3, 4).unwrap()));
    assert_eq!(parse_date("03/04/26", DateFormat::DmySlash2), Some(ymd(2026, 4, 3).unwrap()));
    assert_eq!(parse_date("20260403", DateFormat::YmdCompact), Some(ymd(2026, 4, 3).unwrap()));
    for text in ["31/02/2026", "13/14/2026", "2026-04-03", "03/04/26", "03/04/2026 x"] { assert_eq!(parse_date(text, DateFormat::DmySlash), None); }
    assert_eq!(date_from_text("2026-4-3").unwrap_err().code(), "time.invalid_date"); assert_eq!(now_utc_text().len(), 27);
}
// import/numbers.rs
fn us() -> NumberFormat { NumberFormat { decimal: DecimalMark::Dot, grouping: vec![GroupMark::Comma], negative: vec![NegativeStyle::LeadingMinus, NegativeStyle::TrailingMinus, NegativeStyle::Parentheses] } }
fn fr() -> NumberFormat { NumberFormat { decimal: DecimalMark::Comma, grouping: vec![GroupMark::Dot, GroupMark::Space, GroupMark::NoBreakSpace, GroupMark::NarrowNoBreakSpace], negative: vec![NegativeStyle::LeadingMinus, NegativeStyle::UnicodeMinus] } }
fn usd(text: &str) -> AmountReading { parse_amount(text, &us(), Currency::Usd) }
fn eur(text: &str) -> AmountReading { parse_amount(text, &fr(), Currency::Eur) }
use AmountReading::{Minor, NeedsReview};
#[test] fn french_grouping_and_decimal_comma() {
    for text in ["1.234,56", "1\u{a0}234,56", "1\u{202f}234,56"] { assert_eq!(eur(text), Minor(123456)); }
    assert_eq!(eur("12.345"), Minor(1234500)); assert_eq!(eur("\u{2212}4,5"), Minor(-450)); assert_eq!(eur("12"), Minor(1200));
}
#[test] fn us_parentheses_and_trailing_minus() { assert_eq!(usd("(12.34)"), Minor(-1234)); assert_eq!(usd("12.34-"), Minor(-1234)); assert_eq!(usd("1,234.56"), Minor(123456)); }
#[test] fn what_the_profile_does_not_state_goes_to_review() {
    assert_eq!(eur("1,234.56"), NeedsReview("amount.malformed")); assert_eq!(usd("12.345"), NeedsReview("amount.too_many_decimals"));
    assert_eq!(eur("(12,34)"), NeedsReview("amount.sign_style")); assert_eq!(usd("\u{2212}12.34"), NeedsReview("amount.sign_style"));
    assert_eq!(usd("1,23.45"), NeedsReview("amount.malformed")); assert_eq!(usd("+12.34"), NeedsReview("amount.malformed"));
    assert_eq!(usd(" "), NeedsReview("amount.empty")); assert_eq!(usd("99999999999999999999.00"), NeedsReview("amount.overflow"));
}
#[test] fn currency_mark_must_be_the_accounts() {
    assert_eq!(usd("$12.34"), Minor(1234)); assert_eq!(eur("12,34 EUR"), Minor(1234)); assert_eq!(eur("12,34\u{a0}€"), Minor(1234));
    assert_eq!(usd("€12.34"), NeedsReview("amount.other_currency")); assert_eq!(eur("12,34 USD"), NeedsReview("amount.other_currency"));
}
#[test] fn debit_and_credit_columns() {
    let cells = |debit, credit| read_amount(AmountCells::DebitCredit { debit, credit }, &fr(), Currency::Eur);
    assert_eq!(cells("4,50", ""), Minor(-450)); assert_eq!(cells("", "1 000,00"), Minor(100000));
    assert_eq!(cells("4,50", "4,50"), NeedsReview("amount.both_columns")); assert_eq!(cells("", " "), NeedsReview("amount.empty"));
    assert_eq!(cells("-4,50", ""), NeedsReview("amount.sign_in_split_column"));
    assert_eq!(read_amount(AmountCells::Inverted("12.34"), &us(), Currency::Usd), Minor(-1234));   // a card's inverted column
}
```
- [x] **Step 3: Run and see them fail.** With the modules declared in `lib.rs` and `import/mod.rs` and holding only these tests, `cargo test --locked -p croesus-core --lib -- money:: time:: import::numbers` does not compile: `cannot find function` (`parse_date`, `parse_amount`, …), `cannot find type` (`Currency`, `DateFormat`, …) and, where a test builds `Money` or `NumberFormat` with braces, `cannot find struct, variant or union type` (Rust 1.97; corrected 2026-12-17, note 0014).
- [x] **Step 4: Implement the signatures above.** Dates: build with `time::Date::from_calendar_date(year, time::Month::try_from(month)?, day)`, difference with `to_julian_day()`, split and check the digits by hand, not with `time`'s format descriptions (stage 1 turned on `formatting` and `parsing` for RFC 3339 only); with separators, day and month are one or two digits and the year exactly four (exactly two for the `YY` names, meaning 2000 plus that number); `YYYYMMDD` is exactly eight digits; surrounding white space is trimmed; anything else is `None`. Where the local module `time` is in scope, write the library as `::time`. `parse_amount` and `read_amount` apply these rules in this order and nothing else:
  1. Trim white space (including U+00A0 and U+202F) at both ends. Empty: `amount.empty`.
  2. A currency mark may stand at either end, with optional white space beside it: `$`, `US$`, `USD` for USD; `€`, `EUR` for EUR. The account's own is removed; the other currency's: `amount.other_currency`.
  3. Find the sign: a leading `-` (`LeadingMinus`), a leading U+2212 (`UnicodeMinus`), a trailing `-` (`TrailingMinus`), or surrounding `(` `)` (`Parentheses`). A style the format does not list, or two signs: `amount.sign_style`.
  4. Split what is left at the format's decimal mark. Two decimal marks: `amount.malformed`. A fraction that is not all digits: `amount.malformed`; all digits but more than 2: `amount.too_many_decimals`; 1 digit is padded to 2.
  5. The whole part is digits, or digit groups divided by one and the same mark from the format's grouping list, first group 1 to 3 digits, every later group exactly 3. Any other character: `amount.malformed`.
  6. Build the result with checked `i64` arithmetic; overflow: `amount.overflow`.
  7. `read_amount`: `Signed` is rules 1 to 6; `Inverted` is the same, negated; `DebitCredit` needs exactly one non-blank cell (`amount.both_columns`, `amount.empty`), which must carry no sign (`amount.sign_in_split_column`); a debit gives a negative amount, a credit a positive one.
- [x] **Step 5: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- money:: time:: import::numbers`
- [x] **Step 6: Commit.** `git add Cargo.toml Cargo.lock crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add money, dates and profile-driven number reading"`

### Task 2.2: Ledger tables and rules
**Files:**
- Create: `crates/core/migrations/0002_ledger.sql`, `crates/core/src/ledger/mod.rs`, `crates/core/src/ledger/accounts.rs`, `crates/core/src/ledger/transactions.rs`, `crates/core/src/ledger/invariants.rs`, `crates/core/tests/support/mod.rs`
- Modify: `crates/core/src/vault/db.rs` (append `Migration { number: 2, name: "ledger", sql: include_str!("../../migrations/0002_ledger.sql") }` to `MIGRATIONS`; a dated line in the stage 2 library note, because this is the vault module), `crates/core/tests/vault_versions.rs` (`number_of_upgrade_files_is_pinned`: 1 becomes 2), `crates/core/tests/vault_fixture.rs`, `crates/core/src/lib.rs`, `crates/core/src/error.rs`
- Test: `crates/core/tests/ledger.rs`; `crates/core/tests/vault_fixture.rs`

Stage 1's own migration tests need no change: `migrations_apply_once` counts `MIGRATIONS.len()`, `migration_0001_creates_exactly_five_tables` applies `&MIGRATIONS[..1]`, the upgrade tests in `db.rs`, `backup.rs` and `rotate.rs` add `testkit::one_more()` (numbered one above the last real file), and `every_migration_file_is_listed_in_order` checks that each file is named `{:04}_{name}.sql`, numbered from 1, and embedded whole. Weaken none of them.

**Interfaces:**
- Consumes: `vault::create_at(&VaultPaths, &Passphrase, VaultKind, KdfParams, OffsetDateTime) -> Result<(VaultSession, RecoveryKey)>`, `KdfParams::FLOOR`, `vault::unlock_at`, `VaultSession::{conn, conn_mut, verify, lock}`, `VerifyReport`, `VaultPaths::snapshots()`; `crate::vault::db::{Migration, MIGRATIONS, map_sqlite}` (crate-internal); `Currency`, `now_utc_text`, `checked_sum` (2.1).
- Produces:
```rust
// ledger/mod.rs
pub struct InstitutionId(pub i64); pub struct AccountId(pub i64); pub struct TransactionId(pub i64); pub struct SplitId(pub i64);
pub struct CategoryId(pub i64); pub struct BatchId(pub i64); pub struct ReviewId(pub i64);   // ids also derive Ord and Hash
pub enum Country { Us, Fr }                                   // stored "US" | "FR"
pub enum AccountType { Checking, Savings, Card, Cash, Loan, Investment, Other }   // stored lower-case
pub enum Status { Pending, Posted }                           // stored "pending" | "posted"
pub enum SourceKind { File, Manual, Connection }              // stored "file" | "manual" | "connection"
pub enum SystemCategory { Uncategorised, Transfer }           // system_key "uncategorised" | "transfer"
// ledger/accounts.rs
pub struct NewAccount { pub institution: InstitutionId, pub name: String, pub kind: AccountType, pub currency: Currency, pub country: Country, pub number_last4: Option<String>, pub settled_by: Option<AccountId> }
pub struct Account { pub id: AccountId, pub closed: bool, /* and every field of NewAccount */ }
pub fn add_institution(conn: &rusqlite::Connection, name: &str, country: Country) -> Result<InstitutionId>;   // an existing name is reused
pub fn add_account(conn: &rusqlite::Connection, new: &NewAccount) -> Result<AccountId>;
pub fn account(conn: &rusqlite::Connection, id: AccountId) -> Result<Account>;
pub fn account_by_name(conn: &rusqlite::Connection, name: &str) -> Result<Option<Account>>;
pub fn close_account(conn: &rusqlite::Connection, id: AccountId) -> Result<()>;
// ledger/transactions.rs
pub struct NewTransaction { pub account: AccountId, pub posted_date: time::Date, pub transaction_date: Option<time::Date>, pub amount_minor: i64, pub original_description: String, pub cleaned_description: String, pub status: Status, pub source_kind: SourceKind, pub source_id: Option<String>, pub fingerprint: String, pub fingerprint_ordinal: u32, pub batch: Option<BatchId>, pub at: String }
pub struct NewSplit { pub category: CategoryId, pub amount_minor: i64, pub note: Option<String> }
pub fn insert(tx: &rusqlite::Transaction<'_>, new: &NewTransaction, splits: &[NewSplit]) -> Result<TransactionId>;
pub fn set_splits(tx: &rusqlite::Transaction<'_>, id: TransactionId, splits: &[NewSplit], at: &str) -> Result<()>;   // 2026-12-17 (note 0018): also sets updated_at to at
pub fn system_category(conn: &rusqlite::Connection, which: SystemCategory) -> Result<CategoryId>;
pub fn from_sqlite(err: rusqlite::Error) -> Error;            // the three trigger messages to their variants; anything else through stage 1's map_sqlite
// ledger/invariants.rs (re-exported as ledger::check_invariants)
pub struct InvariantReport { pub no_split: Vec<TransactionId>, pub split_sum: Vec<TransactionId>, pub one_way_transfer: Vec<TransactionId>, pub lone_counter_entry: Vec<TransactionId> }
impl InvariantReport { pub fn is_clean(&self) -> bool; }
pub fn check_invariants(conn: &rusqlite::Connection) -> Result<InvariantReport>;
pub fn verify(session: &VaultSession) -> Result<(VerifyReport, InvariantReport)>;   // re-exported as ledger::verify: session.verify(), then check_invariants
// tests/support/mod.rs
pub const P1: &str = "invented fixture passphrase only";       // stage 1's test passphrase
pub fn invented_vault() -> (tempfile::TempDir, VaultSession);  // vault::create_at(<tmp>/v, P1, VaultKind::Invented, KdfParams::FLOOR, now)
pub fn ymd(y: i32, m: u8, d: u8) -> time::Date;
pub fn count(conn: &rusqlite::Connection, sql: &str) -> i64;
pub fn open_account(conn: &rusqlite::Connection, name: &str, kind: AccountType, currency: Currency) -> AccountId;  // institution "Invented Bank US" for USD, "Invented Bank FR" for EUR
pub fn split(minor: i64) -> NewSplit;                          // category Uncategorised, no note
pub fn new_transaction(account: AccountId, date: time::Date, minor: i64, description: &str) -> NewTransaction;  // manual, posted, cleaned = upper-cased text, fingerprint = "t:" + date + minor + text, ordinal 0
pub fn posted(conn: &mut rusqlite::Connection, account: AccountId, date: time::Date, minor: i64, description: &str) -> TransactionId;  // new_transaction + one split, committed
pub fn bare_transaction(conn: &rusqlite::Connection, account: AccountId) -> TransactionId;   // raw SQL INSERT with no split, to break the rules on purpose
```
Errors: `InstitutionCountry` (`ledger.institution_country`), `NoSplits` (`ledger.no_splits`), `SplitSum` (`ledger.split_sum`), `OriginalDescriptionFixed` (`ledger.original_description_fixed`), `SplitTransactionFixed` (`ledger.split_transaction_fixed`), `LastSplit` (`ledger.last_split`), `AccountNumber` (`ledger.account_number`), `DeferredCard` (`ledger.deferred_card`), `AccountNotFound` (`ledger.account_not_found`), `TransactionNotFound` (`ledger.transaction_not_found`), `InvariantBroken(InvariantReport)` (`ledger.invariant`).

- [x] **Step 1: Write the failing tests.**
```rust
#[test] fn fresh_vault_has_two_system_categories_and_is_clean() {
    let (_dir, s) = invented_vault(); assert_eq!(count(s.conn(), "SELECT count(*) FROM categories"), 2);
    assert_eq!(count(s.conn(), "SELECT count(*) FROM categories WHERE (name, kind, system_key) IN (('Uncategorised','expense','uncategorised'), ('Transfer','transfer','transfer'))"), 2);
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}
#[test] fn database_refuses_the_three_forbidden_changes() {
    let (_dir, mut s) = invented_vault(); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd);
    let t = posted(s.conn_mut(), a, ymd(2026, 9, 3), -1234, "CANARY-7QX2M9KA COFFEE"); let u = posted(s.conn_mut(), a, ymd(2026, 9, 4), -500, "TWO");
    let refused = |sql: &str| from_sqlite(s.conn().execute(sql, [t.0]).unwrap_err()).code();
    assert_eq!(refused("UPDATE transactions SET original_description = 'x' WHERE id = ?1"), "ledger.original_description_fixed");
    assert_eq!(refused("UPDATE splits SET transaction_id = transaction_id + 1 WHERE transaction_id = ?1"), "ledger.split_transaction_fixed");
    assert_eq!(refused("DELETE FROM splits WHERE transaction_id = ?1"), "ledger.last_split");
    assert_eq!(s.conn().execute("DELETE FROM transactions WHERE id = ?1", [u.0]).unwrap(), 1);   // a whole transaction may go; its splits go with it
    assert_eq!(count(s.conn(), "SELECT count(*) FROM splits"), 1);
}
#[test] fn interface_refuses_no_split_and_a_wrong_sum() {
    let (_dir, mut s) = invented_vault(); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd);
    let tx = s.conn_mut().transaction().unwrap(); let new = new_transaction(a, ymd(2026, 9, 3), -1234, "X");
    assert_eq!(insert(&tx, &new, &[]).unwrap_err().code(), "ledger.no_splits");
    assert_eq!(insert(&tx, &new, &[split(-1000), split(-200)]).unwrap_err().code(), "ledger.split_sum");
    assert_eq!(count(&tx, "SELECT count(*) FROM transactions"), 0);
    let t = insert(&tx, &new, &[split(-1000), split(-234)]).unwrap();
    assert_eq!(set_splits(&tx, t, &[split(-1234), split(1)], &now_utc_text()).unwrap_err().code(), "ledger.split_sum");
    set_splits(&tx, t, &[split(-1234)], &now_utc_text()).unwrap(); assert_eq!(count(&tx, "SELECT count(*) FROM splits"), 1);
}
#[test] fn invariant_check_names_each_broken_row() {
    let (_dir, mut s) = invented_vault(); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd); let none = bare_transaction(s.conn(), a);
    let sum = posted(s.conn_mut(), a, ymd(2026, 9, 3), -1234, "SUM"); let one_way = posted(s.conn_mut(), a, ymd(2026, 9, 4), -500, "ONE WAY"); let lone = posted(s.conn_mut(), a, ymd(2026, 9, 5), 700, "Card settlement");
    s.conn().execute("UPDATE splits SET amount_minor = amount_minor + 1 WHERE transaction_id = ?1", [sum.0]).unwrap();
    s.conn().execute("UPDATE transactions SET transfer_partner_id = ?1 WHERE id = ?2", [sum.0, one_way.0]).unwrap(); s.conn().execute("UPDATE transactions SET source_id = 'settlement:1' WHERE id = ?1", [lone.0]).unwrap();
    assert_eq!(check_invariants(s.conn()).unwrap(), InvariantReport { no_split: vec![none], split_sum: vec![sum], one_way_transfer: vec![one_way], lone_counter_entry: vec![lone] });
}
#[test] fn account_keeps_four_characters_and_a_deferred_card_needs_a_settling_account_in_its_currency() {
    let (_dir, s) = invented_vault(); let main = open_account(s.conn(), "Main", AccountType::Checking, Currency::Eur); let usd = open_account(s.conn(), "Dollars", AccountType::Checking, Currency::Usd);
    let bank = add_institution(s.conn(), "Card Bank", Country::Fr).unwrap();
    let card = |last4: &str, kind, settled_by| NewAccount { institution: bank, name: format!("Card {last4}"), kind, currency: Currency::Eur, country: Country::Fr, number_last4: Some(last4.into()), settled_by };
    assert_eq!(add_account(s.conn(), &card("00004", AccountType::Card, None)).unwrap_err().code(), "ledger.account_number");
    assert_eq!(add_account(s.conn(), &card("0005", AccountType::Card, Some(usd))).unwrap_err().code(), "ledger.deferred_card");
    assert_eq!(add_account(s.conn(), &card("0006", AccountType::Savings, Some(main))).unwrap_err().code(), "ledger.deferred_card");
    let id = add_account(s.conn(), &card("0004", AccountType::Card, Some(main))).unwrap(); assert_eq!(accounts::account(s.conn(), id).unwrap().settled_by, Some(main));
    assert_eq!(add_institution(s.conn(), "Card Bank", Country::Fr).unwrap(), bank); assert_eq!(add_institution(s.conn(), "Card Bank", Country::Us).unwrap_err().code(), "ledger.institution_country");
}
#[test] fn verify_runs_the_vault_checks_then_the_ledger_rules() {
    let (_dir, s) = invented_vault(); let (report, rules) = verify(&s).unwrap(); assert_eq!((report.documents, rules.is_clean()), (0, true)); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd); let none = bare_transaction(s.conn(), a); assert_eq!(verify(&s).unwrap().1.no_split, [none]);
}
// tests/vault_fixture.rs: the only run of the real upgrade files over a database that holds data
#[test] fn vault_v1_upgrades_to_the_ledger_tables() {
    let (_tmp, root) = copy_of(FIXTURE); let paths = VaultPaths::new(&root); let s = vault::unlock_at(&paths, &Passphrase::new("invented fixture passphrase only"), t0()).unwrap();
    assert_eq!(s.conn().query_row("SELECT count(*) FROM categories", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
    let (report, rules) = croesus_core::ledger::verify(&s).unwrap(); assert_eq!(report.documents, 2); assert!(rules.is_clean());
    assert_eq!(fs::read_dir(paths.snapshots()).unwrap().count(), 1); s.lock();   // stage 1 took its snapshot before the upgrade
}
```
- [x] **Step 2: Run and see them fail.** With `tests/support/mod.rs` written beside the tests (its helpers are test code; without the file the run reports the missing module instead), `cargo test --locked -p croesus-core --test ledger --test vault_fixture` does not compile: unresolved import `croesus_core::ledger`, and, for the longer paths, cannot find `ledger` in `croesus_core` (Rust 1.97; corrected 2026-12-17, note 0014).
- [x] **Step 3: Write `crates/core/migrations/0002_ledger.sql` exactly as below and register it after `0001`; raise `number_of_upgrade_files_is_pinned` to 2.** `import_batches` is created here, not in `0003`, because `transactions` refers to it.
```sql
CREATE TABLE institutions (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, country TEXT NOT NULL CHECK (country IN ('US','FR')), created_at TEXT NOT NULL) STRICT;
CREATE TABLE accounts (
  id INTEGER PRIMARY KEY, institution_id INTEGER NOT NULL REFERENCES institutions(id), name TEXT NOT NULL UNIQUE,
  type TEXT NOT NULL CHECK (type IN ('checking','savings','card','cash','loan','investment','other')),
  currency TEXT NOT NULL CHECK (currency IN ('USD','EUR')), country TEXT NOT NULL CHECK (country IN ('US','FR')),
  number_last4 TEXT CHECK (number_last4 IS NULL OR length(number_last4) BETWEEN 1 AND 4),
  deferred_debit INTEGER NOT NULL DEFAULT 0 CHECK (deferred_debit IN (0,1)),
  settled_by_account_id INTEGER REFERENCES accounts(id),
  closed INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0,1)), created_at TEXT NOT NULL,
  CHECK ((deferred_debit = 1) = (settled_by_account_id IS NOT NULL))
) STRICT;
CREATE TABLE categories (
  id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES categories(id), name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('income','expense','transfer','saving','debt')),
  essential INTEGER NOT NULL DEFAULT 0 CHECK (essential IN (0,1)),
  system_key TEXT UNIQUE CHECK (system_key IN ('uncategorised','transfer'))
) STRICT;
INSERT INTO categories (id, parent_id, name, kind, essential, system_key) VALUES
  (1, NULL, 'Uncategorised', 'expense', 0, 'uncategorised'), (2, NULL, 'Transfer', 'transfer', 0, 'transfer');
CREATE TABLE import_batches (
  id INTEGER PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id),
  file_sha256 TEXT NOT NULL CHECK (length(file_sha256) = 64), profile_id TEXT NOT NULL,
  rows_read INTEGER NOT NULL DEFAULT 0, rows_created INTEGER NOT NULL DEFAULT 0, rows_merged INTEGER NOT NULL DEFAULT 0, rows_review INTEGER NOT NULL DEFAULT 0,
  closing_balance_minor INTEGER, closing_balance_date TEXT, created_at TEXT NOT NULL, undone_at TEXT
) STRICT;
CREATE TABLE transactions (
  id INTEGER PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id),
  posted_date TEXT NOT NULL, transaction_date TEXT, amount_minor INTEGER NOT NULL,
  original_description TEXT NOT NULL, cleaned_description TEXT NOT NULL, payee_id INTEGER,
  status TEXT NOT NULL CHECK (status IN ('pending','posted')),
  source_kind TEXT NOT NULL CHECK (source_kind IN ('file','manual','connection')), source_id TEXT,
  fingerprint TEXT NOT NULL, fingerprint_ordinal INTEGER NOT NULL CHECK (fingerprint_ordinal >= 0),
  import_batch_id INTEGER REFERENCES import_batches(id), transfer_partner_id INTEGER REFERENCES transactions(id),
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX transactions_fingerprint ON transactions (account_id, fingerprint, fingerprint_ordinal);
CREATE INDEX transactions_amount ON transactions (account_id, amount_minor, posted_date);
CREATE TABLE splits (
  id INTEGER PRIMARY KEY, transaction_id INTEGER NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
  category_id INTEGER NOT NULL REFERENCES categories(id), amount_minor INTEGER NOT NULL, item_id INTEGER, note TEXT
) STRICT;
CREATE INDEX splits_by_transaction ON splits (transaction_id);
CREATE TRIGGER transactions_original_description_fixed BEFORE UPDATE OF original_description ON transactions
  BEGIN SELECT RAISE(ABORT, 'ledger.original_description_fixed'); END;
CREATE TRIGGER splits_transaction_fixed BEFORE UPDATE OF transaction_id ON splits
  BEGIN SELECT RAISE(ABORT, 'ledger.split_transaction_fixed'); END;
CREATE TRIGGER splits_keep_one BEFORE DELETE ON splits
  WHEN (SELECT count(*) FROM splits WHERE transaction_id = OLD.transaction_id) = 1
   AND EXISTS (SELECT 1 FROM transactions WHERE id = OLD.transaction_id)
  BEGIN SELECT RAISE(ABORT, 'ledger.last_split'); END;
```
The file name of an import is deliberately not a column. `payee_id` and `item_id` stay NULL until stages 3 and 7. These triggers were run against `rusqlite` 0.43.0 on 2026-12-11: each raises `rusqlite::Error::SqliteFailure` whose message is the quoted code, and deleting a transaction still removes its last split through the cascade.
- [x] **Step 4: Implement the `ledger` signatures and the support helpers.** `insert` and `set_splits` check `splits` is not empty and `checked_sum` of the split amounts equals the transaction amount before writing anything; `set_splits` inserts the new splits and then deletes the old ones; 2026-12-17 (note 0018, review of task 2.9b): it also sets the row's `updated_at` to its new `at` argument, since new splits are a change that an undo of the row's batch must ask about (2.9b, step 3), and its two callers in this test pass `&now_utc_text()`. `add_institution` returns the id of an institution already stored under `name`, or `InstitutionCountry` when its country differs. `from_sqlite` maps a `SqliteFailure` whose message is one of the three trigger codes to its variant and hands every other error to `map_sqlite`; every `rusqlite` call in this stage's code uses it. `add_account` refuses a `number_last4` longer than 4 characters, and a `settled_by` unless the kind is `Card` and the settling account has the same currency. `check_invariants` returns, each list in id order: transactions with no split; transactions whose splits do not add up to `amount_minor`; transactions whose partner does not point back or is in the same account; card counter-entries (source `manual` and a `source_id` beginning `settlement:`, which only task 2.10 writes) with no partner.
- [x] **Step 5: Run and see them pass.** `cargo test --locked -p croesus-core` (stage 1's tests included: the migration, backup and rotation tests run the new file too)
- [x] **Step 6: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add ledger tables, database rules and the invariant check"`

### Task 2.3: Invented bank files
**Files:**
- Create: `crates/fixturegen/src/bank/mod.rs`, `crates/fixturegen/src/bank/csv.rs`, `crates/fixturegen/src/bank/ofx.rs`, `crates/fixturegen/src/bank/qif.rs`, `crates/fixturegen/src/bank/broken.rs`, `crates/fixturegen/src/rates.rs`, generated `fixtures/bank/**` and `fixtures/rates/ecb-history-invented.csv`
- Modify: `crates/fixturegen/src/main.rs` (`mod bank; mod rates;`), `crates/fixturegen/src/tree.rs`, `crates/fixturegen/src/manifest.rs`, generated `fixtures/manifest.json`
- Test: inline in `crates/fixturegen/src/bank/mod.rs`

**Interfaces:**
- Consumes: stage 0's generator as built: `rng::stream(label: &str) -> SplitMix64` with `below(n)`, `pick(&[T])`, `digits(count)`; `rng::canary(&mut SplitMix64) -> String`; `names::{Country, people, banks, merchants}`; `accounts::{us_account_number, fr_iban, card_ending}`; `tree::{GeneratedFile, generate}`; the `time` dependency it already has (note 0012), for dates and weekdays. No new dependency. The tests below look only at returned bytes.
- Produces: `pub fn bank_files() -> Vec<(String, Vec<u8>)>` (path under `fixtures/`, bytes; sorted by path) and `pub fn rate_file() -> (String, Vec<u8>)`. Later tasks read the files and `fixtures/bank/expected.json`.

- [x] **Step 1: Write the failing tests.**
```rust
fn file(name: &str) -> Vec<u8> { bank_files().into_iter().find(|(path, _)| path == name).unwrap().1 }
#[test] fn same_bytes_every_run_and_every_family_has_two_files_with_markers() {
    assert_eq!(bank_files(), bank_files()); assert_eq!(rate_file(), rate_file());
    let names: Vec<String> = bank_files().into_iter().map(|(path, _)| path).collect();
    for family in ["us-checking", "us-card", "fr-checking", "fr-savings", "fr-ofx-bank", "fr-ofx-card", "us-ofx2-bank", "us-qfx-card", "us-qif"] { assert_eq!(names.iter().filter(|n| n.starts_with(&format!("bank/{family}-"))).count(), 2); }
    assert!(names.contains(&"bank/expected.json".to_string())); assert_eq!(names.iter().filter(|n| n.starts_with("bank/broken/")).count(), 18);   // 17 until 2026-12-17: csv-missing-footer.csv added, note 0015
    for (path, bytes) in bank_files() { if !path.ends_with(".json") && !path.contains("too-deep") { assert!(bytes.windows(7).any(|w| w == b"CANARY-"), "{path}"); } }
}
#[test] fn encodings_are_as_stated() {
    let fr = file("bank/fr-checking-1.csv"); assert!(std::str::from_utf8(&fr).is_err()); assert!(fr.contains(&0xE9)); assert!(fr.windows(2).any(|w| w == b"\r\n"));   // Windows-1252 e-acute, CRLF
    assert!(file("bank/fr-savings-1.csv").starts_with(&[0xEF, 0xBB, 0xBF])); assert!(file("bank/fr-ofx-bank-1.ofx").starts_with(b"OFXHEADER:100"));
    assert!(file("bank/us-ofx2-bank-1.ofx").starts_with(b"<?xml")); assert!(file("bank/us-qif-1.qif").starts_with(b"!Type:Bank"));
}
```
- [x] **Step 2: Run and see them fail.** With `mod bank;` declared in `main.rs` and `bank/mod.rs` holding only these tests (under `use super::*;` and `use crate::rates::rate_file;`), `cargo test --locked -p croesus-fixturegen bank::` does not compile: `cannot find function bank_files in this scope`, and `unresolved import crate::rates` while `rates.rs` does not exist (Rust 1.97; corrected 2026-12-17, note 0014).
- [x] **Step 3: Implement `bank_files()` and `rate_file()`.** Each of the nine families is one invented account; file 1 covers 2026-09-01 to 2026-09-30 and file 2 covers 2026-09-21 to 2026-10-20 (ten shared days). One scenario, drawn once per family from the seeded stream, feeds both files:
  - one purchase on every odd day from 2026-09-01 to 2026-10-19 (merchant from the country's name table; amount 1.00 to 199.99, in `fr-ofx-card` 1.00 to 49.99; no two rows of a family share an amount except the two cases below); in the French families the row dated 09-03 begins `ÉPICERIE`;
  - twins: two identical purchases on 2026-09-24; the weekly case: the same merchant and amount on 2026-09-28 and on 2026-10-02;
  - one income row of 2,400.00 on 2026-09-26, except in the three card families;
  - a fresh `canary()` appended to the description of the rows dated 09-05, 09-23 and 10-07;
  - `us-checking`: -500.00 `TRANSFER TO SAVINGS` on 09-10 and -1,085.00 `WIRE TO FR` on 09-15; `us-ofx2-bank`: +500.00 on 09-11; `fr-checking`: +1 000,00 `VIREMENT RECU` on 09-17, and on 09-30 a debit `PRELEVEMENT CARTE DEBIT DIFFERE` equal to the total of the `fr-ofx-card` rows dated up to 09-25; no other `fr-checking` amount equals a running total of the `fr-ofx-card` rows summed day by day from 09-01 or from 09-26 (a clashing amount is drawn again), so task 2.10's settlement check raises no other question;
  - every OFX row has a unique `FITID`; `fr-savings` rows have a unique `Référence`; `LEDGERBAL` in each OFX file is an opening balance (10,000.00 for bank families, 0.00 for card families) plus every scenario row dated up to the file's last day.

  Layouts (first lines of each; `fr-checking` and the two `fr-ofx` families are Windows-1252, written by a small encoder inside the generator: U+00A0 to U+00FF map to the same byte, `€` to 0x80; `fr-checking` uses CRLF; the others are UTF-8 with LF):
```text
us-checking   Date,Description,Amount,Balance
              09/03/2026,POS DEBIT BRASSFERN COFFEE CO 00412345,-4.50,"12,395.50"
us-card       Transaction Date,Posted Date,Description,Amount           (purchases positive, payments negative; the scenario date is the posted date)
              09/02/2026,09/03/2026,PINDLEWICK GROCERS,54.20
fr-checking   Banque Fontclair - Relevé de compte
              Titulaire : Capucine Ardouval
              Compte : FR0097372407807290624109193 ; Période : 01/09/2026 - 30/09/2026
              Date;Libellé;Débit;Crédit
              03/09/2026;CARTE X0004 02/09 ÉPICERIE VAUCLOS;4,50;
              17/09/2026;VIREMENT RECU;;1 000,00
              Total des opérations : 21                                 (footer, last line)
fr-savings    <EF BB BF>Date;Référence;Libellé;Montant;Devise
              26/09/2026;INV20260926001;VIREMENT SALAIRE;2<U+202F>400,00;EUR
fr-ofx-bank   OFXHEADER:100 / DATA:OFXSGML / VERSION:102 / SECURITY:NONE / ENCODING:USASCII / CHARSET:1252 / COMPRESSION:NONE / OLDFILEUID:NONE / NEWFILEUID:NONE   (one per line, then a blank line)
              <OFX><SIGNONMSGSRSV1><SONRS><STATUS><CODE>0<SEVERITY>INFO</STATUS><DTSERVER>20260930120000<LANGUAGE>FRA</SONRS></SIGNONMSGSRSV1>
              <BANKMSGSRSV1><STMTTRNRS><TRNUID>1<STATUS><CODE>0<SEVERITY>INFO</STATUS><STMTRS><CURDEF>EUR
              <BANKACCTFROM><BANKID>00000<BRANCHID>00000<ACCTID>FR0038925120237483347753914<ACCTTYPE>CHECKING</BANKACCTFROM>
              <BANKTRANLIST><DTSTART>20260901<DTEND>20260930
              <STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20260903<DTUSER>20260902<TRNAMT>-12.30<FITID>INV20260903001<NAME>ÉPICERIE VAUCLOS<MEMO>CARTE X0004</STMTTRN>
              </BANKTRANLIST><LEDGERBAL><BALAMT>11840.22<DTASOF>20260930</LEDGERBAL></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>
fr-ofx-card   the same header; <CREDITCARDMSGSRSV1><CCSTMTTRNRS>…<CCSTMTRS><CURDEF>EUR<CCACCTFROM><ACCTID>0000000000000004</CCACCTFROM>…</CCSTMTRS></CCSTMTTRNRS></CREDITCARDMSGSRSV1>
us-ofx2-bank  <?xml version="1.0" encoding="UTF-8"?> then <?OFX OFXHEADER="200" VERSION="220" SECURITY="NONE" OLDFILEUID="NONE" NEWFILEUID="NONE"?> then the bank tree with every element closed
us-qfx-card   the SGML header with CHARSET:1252, the card tree, and <FI><ORG>Larkmoor<FID>00000</FI><INTU.BID>00000 inside <SONRS>
us-qif        !Type:Bank  then per row the lines  D09/03/2026  T-4.50  PBRASSFERN COFFEE CO  MCARD 0003  N1042  LDining  ^
```
  `bank/broken/` (each is the named good file with one change, and each except `ofx-too-deep.ofx` keeps a marker): `csv-utf8-not-1252.csv` (fr-checking-1 written as UTF-8), `csv-columns-reordered.csv` (us-checking-1 with Description and Amount swapped), `csv-extra-preamble.csv` (fr-checking-1 with two more preamble lines), `csv-extra-footer.csv` (fr-checking-1 with a second footer line after the first), `csv-missing-footer.csv` (fr-checking-1 without its footer line; added 2026-12-17, note 0015), `csv-day-first.csv` (us-checking-1 with dates written DD/MM/YYYY), `csv-unknown.csv` (tab-separated date, text, amount; no heading row), `csv-other-currency.csv` (fr-savings-1 with `USD` in one row's Devise), `ofx-truncated.ofx` (fr-ofx-bank-1 cut inside its fifth STMTTRN), `ofx-missing-fitid.ofx` (one row without FITID), `ofx-duplicate-fitid.ofx` (two rows share one FITID), `ofx-decimal-comma.ofx` (every TRNAMT with a comma), `ofx-date-timezone.ofx` (every DTPOSTED like `20260903120000[-5:EST]`), `ofx-too-deep.ofx` (33 nested aggregates), `ofx-oversized-field.ofx` (one MEMO of 65,537 bytes), `qif-ambiguous-dates.qif` (five records, first `D03/04/2026`, no day or month above 12), `qif-mixed-dates.qif` (one `D13/02/2026`, one `D02/13/2026`), `qif-investment.qif` (`!Type:Invst`).

  `bank/expected.json`, written as hand-formatted strings with exactly these keys (`rows` and `distinct` are counted by the generator from the scenario; `last4` is the last four characters of the account number where the file carries one; `fr-ofx-card` has `"settled_by": "fr-checking"`):
```json
{"accounts": [{"key": "us-checking", "type": "checking", "currency": "USD", "country": "US", "last4": null, "settled_by": null,
               "files": ["us-checking-1.csv", "us-checking-2.csv"], "rows": [21, 20], "distinct": 32, "twin_date": "2026-09-24"}],
 "transfers": [{"out": "us-checking", "in": "us-ofx2-bank", "date_out": "2026-09-10"}, {"out": "us-checking", "in": "fr-checking", "date_out": "2026-09-15"}],
 "settlement": {"main": "fr-checking", "card": "fr-ofx-card", "date": "2026-09-30"}}
```
  `rate_file()` returns `rates/ecb-history-invented.csv`: first line `Date,USD,JPY,GBP,` (with the trailing comma), then one line per weekday from 2026-10-20 back to 2026-09-01, newest first, such as `2026-09-15,1.0850,161.20,0.8410,`; the USD value is exactly `1.0850` on 2026-09-15, within 1.0700 to 1.1000 elsewhere, and `N/A` on 2026-09-22. Add both functions' output to `tree::generate()`, which `write_tree` writes and the manifest lists. `GeneratedFile::path` becomes a `String` (it is `&'static str` today): `generate()` sorts with `sort_by(|a, b| a.path.cmp(&b.path))`, `manifest::generator_entries` takes `f.path.clone()`, `write_tree` joins `&f.path`, `generate()`'s two entries and `manifest.rs`'s tests build `path: "b.txt".into()`, and `tree.rs`'s tests compare `f.path.as_str()`. Dates come from `time::Date` (2026-09-01 is a Tuesday; `weekday()` confirms it).
- [x] **Step 4: Run and see them pass, then generate.** `cargo test --locked -p croesus-fixturegen bank::`, then `just fixtures` and `just fixtures-check` (prints nothing and exits 0).
- [x] **Step 5: Commit.** `git add crates/fixturegen fixtures docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Generate invented bank files in every format"`

### Task 2.4: CSV reader and profiles
**Files:**
- Create: `crates/core/src/import/shape.rs`, `headings.rs`, `profile.rs`, `detect.rs`, `csv.rs` (all under `crates/core/src/import/`), `data/import-profiles/inv-us-checking.toml`, `inv-us-card.toml`, `inv-fr-checking.toml`, `inv-fr-savings.toml`, `docs/decisions/<next free number>-layouts-and-wording-unconfirmed.md`
- Modify: `crates/core/src/import/mod.rs`, `crates/core/src/error.rs`, `crates/core/tests/support/mod.rs`
- Test: inline in `import/mod.rs`, `shape.rs`, `profile.rs`, `detect.rs`; `crates/core/tests/readers.rs`

**Interfaces:**
- Consumes: `NumberFormat`, `AmountCells`, `read_amount`, `AmountReading`, `DateFormat`, `parse_date`, `Currency`, `Country`, `ReasonCode` (2.1, 2.2); `fixtures/bank/` (2.3).
- Produces:
```rust
// import/mod.rs
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
pub(crate) fn check_size(len: usize) -> Result<()>;                         // above MAX_FILE_BYTES: import.too_large, stage file.size
pub struct RawRecord { pub row: u32, pub fields: Vec<(String, String)> }      // row: 1-based line or record number; every original field, in order
pub struct ParsedRow { pub row: u32, pub posted_date: time::Date, pub transaction_date: Option<time::Date>, pub amount_minor: i64, pub description: String, pub source_id: Option<String> }
pub enum RowReading { Parsed(ParsedRow), NeedsReview { row: u32, reason: ReasonCode } }
pub struct ReadFile { pub profile_id: String, pub stable_ids: bool, pub raw: Vec<RawRecord>, pub rows: Vec<RowReading>, pub closing_balance: Option<(time::Date, i64)>, pub account_last4: Option<String> }   // raw and rows have the same length and order
pub enum FieldKind { Empty, Number, Date, Text }
pub struct FieldShape { pub index: usize, pub kind: FieldKind, pub shape: String }
pub struct ImportFailure { pub stage: &'static str, pub code: &'static str, pub profile_id: Option<String>, pub row: Option<u32>, pub fields: Vec<FieldShape> }   // stage: one of the values listed below
// error.rs: Error::ImportFailed(Box<ImportFailure>) with code() == failure.code; impl Error { pub fn import_failure(&self) -> Option<&ImportFailure>; }
// import/shape.rs
pub enum CharClass { Digit, Upper, Lower, Kept, Other }                    // shared with the layout sample (2.14)
pub fn char_class(c: char) -> CharClass;
pub fn shape(text: &str) -> String;
pub fn field_kind(text: &str) -> FieldKind;
// import/headings.rs
pub enum Role { Date, TransactionDate, Description, Amount, Debit, Credit, Balance, Currency, SourceId, Ignore }
pub fn heading_role(cell: &str) -> Option<Role>;                             // cell is trimmed and lower-cased first
// import/profile.rs
pub enum HeadingMatch { Cells(Vec<String>), Fingerprint(String) }
pub enum AmountColumns { Signed { column: usize }, Inverted { column: usize }, DebitCredit { debit: usize, credit: usize } }
pub enum CurrencySource { Fixed(Currency), Column(usize) }
pub struct Profile { pub id: String, pub name: String, pub country: Country, pub encoding: Option<TextEncoding>, pub separator: Option<char>, pub quote: char, pub heading: HeadingMatch, pub skip_above: u32, pub skip_below: u32, pub stable_ids: bool, pub date_column: usize, pub date_format: DateFormat, pub transaction_date_column: Option<usize>, pub description_columns: Vec<usize>, pub amount: AmountColumns, pub number: NumberFormat, pub currency: CurrencySource, pub source_id_column: Option<usize>, pub balance_column: Option<usize> }
impl Profile { pub fn from_toml(text: &str) -> Result<Profile>; pub fn heading_fingerprint(&self) -> String; }
pub fn heading_fingerprint(cells: &[&str]) -> String;                        // SHA-256, lower-case hex, of the trimmed lower-cased cells joined by U+001F
pub fn built_in() -> Vec<Profile>;                                           // every data/import-profiles/*.toml, embedded with include_str!, in id order
// import/detect.rs
pub enum FileKind { Csv, Ofx, Qif }
pub fn sniff_kind(bytes: &[u8]) -> FileKind;
pub enum TextEncoding { Utf8, Utf8Bom, Windows1252 }
pub fn decode(bytes: &[u8], pinned: Option<TextEncoding>) -> Result<(String, TextEncoding)>;
pub fn detect_separator(text: &str) -> Option<char>;
// import/csv.rs
pub struct ColumnProposal { pub index: usize, pub heading: Option<String>, pub shape: String, pub role: Role, pub evidence: &'static str }   // evidence: "heading" | "shape"
pub struct MappingProposal { pub encoding: TextEncoding, pub separator: Option<char>, pub heading_row: Option<u32>, pub columns: Vec<ColumnProposal> }
pub enum CsvOutcome { Read(ReadFile), NeedsMapping(MappingProposal) }
pub fn read_csv(bytes: &[u8], profiles: &[Profile], currency: Currency) -> Result<CsvOutcome>;
// tests/support/mod.rs — add
pub fn fixture(relative: &str) -> Vec<u8>;                                   // reads <repository>/fixtures/<relative>
pub fn expected() -> serde_json::Value;                                      // fixtures/bank/expected.json
pub fn expected_rows(file: &str) -> usize;                                   // from "files" and "rows"
```
Errors: `ProfileInvalid { field: &'static str }` (`import.profile_invalid`). `ImportFailed` codes, each with its `stage`, for the whole stage: `import.too_large` (`file.size`); `import.encoding` (`file.decode`); `import.csv.column_count`, `import.csv.date`, `import.csv.currency`, `import.csv.footer` (the last added 2026-12-17, note 0015) (`csv.rows`); `import.ofx.header`, `import.ofx.charset` (`ofx.header`); `import.ofx.markup`, `import.ofx.truncated`, `import.ofx.structure`, `import.ofx.depth`, `import.ofx.field_too_large` (`ofx.markup`); `import.ofx.statement_count`, `import.ofx.currency` (`ofx.statement`); `import.ofx.date` (`ofx.rows`); `import.qif.type` (`qif.type`); `import.qif.record`, `import.qif.dates` (`qif.records`); `import.account_mismatch` (`import.account`).

- [x] **Step 1: Write the failing tests.**
```rust
// import/mod.rs
#[test] fn size_limit_is_checked_before_reading() { check_size(MAX_FILE_BYTES).unwrap(); let err = check_size(MAX_FILE_BYTES + 1).unwrap_err(); assert_eq!((err.code(), err.import_failure().unwrap().stage), ("import.too_large", "file.size")); }
// shape.rs
#[test] fn shapes_hold_no_value() {
    assert_eq!(shape("03/04/2026"), "dd/dd/dddd"); assert_eq!(shape("-1.234,56"), "-d.ddd,dd"); assert_eq!(shape("BOULANGERIEXX tourn"), "A{13} a{5}"); assert_eq!(shape("Épicerie\u{a0}n°7"), "Aa{7} a°d");
    assert_eq!(shape("東京メトロ שלום ١٢٣٤٥ ☕"), "a{5} aaaa d{5} ?"); assert_eq!(field_kind("١٢٣٤٥"), FieldKind::Number);   // other scripts and digits keep only their class
    assert_eq!(field_kind("03/04/2026"), FieldKind::Date); assert_eq!(field_kind("(1,234.56)"), FieldKind::Number); assert_eq!(field_kind(" "), FieldKind::Empty); assert_eq!(field_kind("CB 1234"), FieldKind::Text);
}
// profile.rs
#[test] fn heading_fingerprint_is_pinned() { assert_eq!(heading_fingerprint(&[" Date", "Description", "AMOUNT", "Balance "]), "5360792149f409f01feb5b17223675beca21950e74caf836c3a7bfc5e9bac031"); }
#[test] fn unknown_key_and_unknown_mark_are_refused() {
    let good = include_str!("../../../../data/import-profiles/inv-fr-checking.toml"); assert_eq!(built_in().len(), 4);
    assert_eq!(Profile::from_toml(&good.replace("skip_below", "skip_bellow")).unwrap_err().code(), "import.profile_invalid");
    assert_eq!(Profile::from_toml(&good.replace("decimal_mark = \",\"", "decimal_mark = \" \"")).unwrap_err().code(), "import.profile_invalid");
}
// detect.rs
#[test] fn detection_order() {
    assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a'], None).unwrap(), ("a".to_string(), TextEncoding::Utf8Bom));
    assert_eq!(decode("é".as_bytes(), None).unwrap().1, TextEncoding::Utf8); assert_eq!(decode(&[0xE9], None).unwrap(), ("é".to_string(), TextEncoding::Windows1252));
    assert_eq!(decode(&[0xE9], Some(TextEncoding::Utf8)).unwrap_err().code(), "import.encoding"); assert_eq!(decode(&[0xFF, 0xFE, b'a', 0], None).unwrap_err().code(), "import.encoding");
    assert_eq!(detect_separator("a;b;c\n1;2,5;3\n4;5,5;6\n"), Some(';')); assert_eq!(detect_separator("one line of prose\n"), None);
    assert_eq!(detect_separator("Solde : 1 234,56\nDate;Libellé;Montant\n01/09/2026;CAFE;-4,50\n02/09/2026;LIVRES;-12,00\n03/09/2026;PAIN;-1,20\n"), Some(';'));   // a comma ties on score; more columns win
    assert_eq!(detect_separator("Date;Libellé;Montant\n01/09/2026;CAFE;-4,50\n02/09/2026;LIVRES;-12,00\nSolde au 30/09/2026 : 1 234,56\n"), Some(';'));
    assert_eq!(sniff_kind(b"OFXHEADER:100\r\n"), FileKind::Ofx); assert_eq!(sniff_kind(b"<?xml version=\"1.0\"?><?OFX OFXHEADER=\"200\"?>"), FileKind::Ofx); assert_eq!(sniff_kind(b"\n!Type:Bank\n"), FileKind::Qif); assert_eq!(sniff_kind(b"Date,Amount\n"), FileKind::Csv);
    assert_eq!(sniff_kind(b"\xEF\xBB\xBF <ofx>"), FileKind::Ofx); assert_eq!(sniff_kind(b"  <?OFX OFXHEADER=\"200\"?>"), FileKind::Ofx); assert_eq!(sniff_kind(b"!Account\nNA\n^\n"), FileKind::Qif); assert_eq!(sniff_kind(b"!Option:AutoSwitch\n"), FileKind::Qif); assert_eq!(sniff_kind(b"Memo,!Type:Bank\n"), FileKind::Csv);
}
// tests/readers.rs
fn read(file: &str, currency: Currency) -> Result<CsvOutcome> { read_csv(&fixture(file), &built_in(), currency) }
fn rows(file: &str, currency: Currency) -> ReadFile { match read(file, currency).unwrap() { CsvOutcome::Read(r) => r, CsvOutcome::NeedsMapping(_) => panic!("no profile matched {file}") } }
fn parsed(r: &ReadFile) -> Vec<&ParsedRow> { r.rows.iter().filter_map(|row| match row { RowReading::Parsed(p) => Some(p), _ => None }).collect() }
#[test] fn four_invented_layouts_read_every_row_with_the_profiles_signs() {
    for (file, profile, currency) in [("bank/us-checking-1.csv", "inv-us-checking", Currency::Usd), ("bank/us-card-1.csv", "inv-us-card", Currency::Usd), ("bank/fr-checking-1.csv", "inv-fr-checking", Currency::Eur), ("bank/fr-savings-1.csv", "inv-fr-savings", Currency::Eur)] {
        let r = rows(file, currency); assert_eq!(r.profile_id, profile); assert_eq!(r.raw.len(), r.rows.len()); assert_eq!(parsed(&r).len(), expected_rows(file.trim_start_matches("bank/")));
    }
    let fr = rows("bank/fr-checking-1.csv", Currency::Eur);
    assert!(parsed(&fr).iter().any(|p| p.posted_date == ymd(2026, 9, 17) && p.amount_minor == 100000));       // Crédit column
    assert!(parsed(&fr).iter().filter(|p| p.posted_date == ymd(2026, 9, 3)).all(|p| p.amount_minor < 0));      // Débit column
    assert!(parsed(&rows("bank/us-card-1.csv", Currency::Usd)).iter().filter(|p| p.posted_date == ymd(2026, 9, 24)).all(|p| p.amount_minor < 0));   // inverted column
    assert!(parsed(&rows("bank/us-checking-1.csv", Currency::Usd)).iter().any(|p| p.posted_date == ymd(2026, 9, 15) && p.amount_minor == -108500));   // "-1,085.00" in quotes
}
#[test] fn byte_order_mark_is_skipped() { let r = rows("bank/fr-savings-1.csv", Currency::Eur); assert_eq!(r.raw[0].fields[0].0, "Date"); assert!(r.stable_ids); assert!(parsed(&r).iter().all(|p| p.source_id.is_some())); assert!(parsed(&r).iter().any(|p| p.amount_minor == 240000)); }
#[test] fn utf8_file_for_a_1252_profile_gets_a_mapping_proposal() { assert!(matches!(read("bank/broken/csv-utf8-not-1252.csv", Currency::Eur).unwrap(), CsvOutcome::NeedsMapping(_))); }
#[test] fn reordered_columns_get_a_mapping_proposal_with_roles() {
    let CsvOutcome::NeedsMapping(p) = read("bank/broken/csv-columns-reordered.csv", Currency::Usd).unwrap() else { panic!() };
    assert_eq!((p.heading_row, p.separator), (Some(1), Some(',')));
    assert_eq!(p.columns.iter().map(|c| c.role).collect::<Vec<_>>(), [Role::Date, Role::Amount, Role::Description, Role::Balance]); assert!(p.columns.iter().all(|c| c.evidence == "heading"));
}
#[test] fn headingless_file_gets_a_proposal_from_shapes() {
    let CsvOutcome::NeedsMapping(p) = read("bank/broken/csv-unknown.csv", Currency::Usd).unwrap() else { panic!() };
    assert_eq!((p.heading_row, p.separator), (None, Some('\t'))); assert_eq!(p.columns.iter().map(|c| c.role).collect::<Vec<_>>(), [Role::Date, Role::Description, Role::Amount]);
    assert!(p.columns.iter().all(|c| c.evidence == "shape" && c.heading.is_none()));
}
#[test] fn extra_preamble_lines_still_find_the_heading() { assert_eq!(parsed(&rows("bank/broken/csv-extra-preamble.csv", Currency::Eur)).len(), expected_rows("fr-checking-1.csv")); }
#[test] fn extra_footer_line_fails_the_whole_file() {
    let err = read("bank/broken/csv-extra-footer.csv", Currency::Eur).err().unwrap(); assert_eq!(err.code(), "import.csv.column_count");
    let failure = err.import_failure().unwrap(); assert_eq!((failure.stage, failure.profile_id.as_deref()), ("csv.rows", Some("inv-fr-checking"))); assert!(failure.row.is_some());
}
#[test] fn missing_footer_line_fails_the_whole_file() {   // added 2026-12-17, note 0015: the last row is not dropped as a footer
    let err = read("bank/broken/csv-missing-footer.csv", Currency::Eur).err().unwrap(); assert_eq!(err.code(), "import.csv.footer");
    let failure = err.import_failure().unwrap(); assert_eq!((failure.stage, failure.profile_id.as_deref()), ("csv.rows", Some("inv-fr-checking")));
    assert_eq!((failure.row, failure.fields.len()), (Some(4 + u32::try_from(expected_rows("fr-checking-1.csv")).unwrap()), 4));
}
#[test] fn day_first_dates_under_a_month_first_profile_fail_the_whole_file() { assert_eq!(read("bank/broken/csv-day-first.csv", Currency::Usd).err().unwrap().code(), "import.csv.date"); }
#[test] fn amount_in_another_currency_goes_to_review() {
    let r = rows("bank/broken/csv-other-currency.csv", Currency::Eur); assert_eq!(r.rows.iter().filter(|row| matches!(row, RowReading::NeedsReview { reason: "amount.other_currency", .. })).count(), 1);
    assert_eq!(read("bank/us-checking-1.csv", Currency::Eur).err().unwrap().code(), "import.csv.currency");   // a fixed currency is judged once, for the whole file
}
```
- [x] **Step 2: Run and see them fail.** With the five modules declared (each file holding only its tests; `csv.rs` and `headings.rs` empty) and `tests/support/mod.rs` given its three helpers, `cargo test --locked -p croesus-core --lib -- import::` does not compile: `cannot find function` (`shape`, `decode`, `check_size`, …), `cannot find type` (`FieldKind`, `TextEncoding`, …), `cannot find value MAX_FILE_BYTES`, and `couldn't read` the reference profile, which step 3 writes; run on its own, `cargo test --locked -p croesus-core --test readers` does not compile: `unresolved import` of `read_csv`, `CsvOutcome`, `Role`, `built_in` and the shared types (Rust 1.97; corrected 2026-12-17, note 0015).
- [x] **Step 3: Write the four profile files.** The TOML form is exactly this (`inv-fr-checking.toml` in full; column numbers start at 0):
```toml
id = "inv-fr-checking"                # lower-case letters, digits and dashes
name = "Invented French current account"
country = "FR"                        # "US" | "FR"
encoding = "windows-1252"             # "auto" | "utf-8" | "windows-1252"
separator = ";"                       # "auto" | "," | ";" | "\t" | "|"
quote = "\""
heading = ["Date", "Libellé", "Débit", "Crédit"]   # or heading_fingerprint = "<64 hex characters>"; exactly one of the two
skip_above = 3                        # lines the layout has above the heading row; default 0
skip_below = 1                        # footer lines after the last row; default 0
stable_ids = false                    # default false
# source_id_column = 1                # optional
# balance_column = 3                  # optional
[date]
column = 0
format = "DD/MM/YYYY"                 # a DateFormat name from task 2.1
# transaction_column = 1              # optional
[description]
columns = [1]                         # joined with one space
[amount]
kind = "debit_credit"                 # "signed" | "inverted" | "debit_credit"
debit_column = 2                      # debit_credit only; "signed" and "inverted" take column = N instead
credit_column = 3
decimal_mark = ","                    # "." | ","
grouping = ["space", "nbsp", "narrow-nbsp"]   # any of "space", "nbsp", "narrow-nbsp", "apostrophe", ".", ","
negative = ["leading-minus"]          # any of "leading-minus", "unicode-minus", "trailing-minus", "parentheses"
[currency]
fixed = "EUR"                         # or column = N
```
  The other three are written in the same form and differ only as follows. `inv-us-checking`: encoding `utf-8`, separator `,`, heading `Date, Description, Amount, Balance`, no skips, date column 0 `MM/DD/YYYY`, description `[1]`, amount `signed` column 2, decimal `.`, grouping `[","]`, negative `["leading-minus"]`, fixed `USD`, `balance_column = 3`. `inv-us-card`: as `inv-us-checking` but heading `Transaction Date, Posted Date, Description, Amount`, date column 1, `transaction_column = 0`, description `[2]`, amount `inverted` column 3, no balance column. `inv-fr-savings`: encoding `auto`, separator `;`, heading `Date, Référence, Libellé, Montant, Devise`, date column 0 `DD/MM/YYYY`, description `[2]`, amount `signed` column 3, decimal `,`, grouping `["space", "nbsp", "narrow-nbsp"]`, negative `["leading-minus"]`, currency `column = 4`, `source_id_column = 1`, `stable_ids = true`.
- [x] **Step 4: Implement the signatures above.**
  - `char_class`, the one definition of a character's class for shapes and for the layout sample, in this order: `char::is_numeric` is `Digit` (any script); `char::is_alphabetic` and `char::is_uppercase` is `Upper`; any other `char::is_alphabetic`, caseless scripts included, is `Lower`; white space, ASCII punctuation and the closed list `° € £ « » ’ −` are `Kept`; everything else is `Other`. `shape`: `Digit` to `d`, `Upper` to `A`, `Lower` to `a`, white space to a space, other `Kept` characters unchanged, `Other` to `?`; a run of five or more `d`, `A` or `a` is written `d{n}`, `A{n}` or `a{n}`. `field_kind` reads the classes before runs are shortened: `Empty` if blank; `Date` if they are one or two digits, a `/`, `.` or `-`, one or two digits, the same mark, then two or four digits, or four digits, `-` or `/`, two digits, the same mark, two digits; `Number` if there is a digit and nothing but digits, white space and `+ - − ( ) . , ' $ €`; else `Text`.
  - `headings.rs`, the whole list (lower-case), under the comment `// General knowledge of bank export headings, not read from a source: see the decision note.`; the decision note created in this task names this list as unconfirmed, and tasks 2.5, 2.6, 2.7 and 2.10 add their own lists to it. Date: `date`, `posting date`, `post date`, `posted date`, `date opération`, `date operation`, `date de l'opération`, `date comptable`. TransactionDate: `transaction date`, `value date`, `date valeur`, `date de valeur`. Description: `description`, `memo`, `details`, `payee`, `name`, `libellé`, `libelle`, `détail`, `detail`. Amount: `amount`, `montant`. Debit: `debit`, `débit`, `withdrawal`, `withdrawals`. Credit: `credit`, `crédit`, `deposit`, `deposits`. Balance: `balance`, `running balance`, `solde`. Currency: `currency`, `devise`. SourceId: `reference`, `reference number`, `référence`, `id`, `transaction id`, `numéro`. Ignore: `type`, `category`, `catégorie`, `categorie`, `status`, `account`, `compte`, `check number`, `card no.`.
  - `Profile::from_toml`: deserialize into private structs marked `#[serde(deny_unknown_fields)]`, then check: exactly one of `heading` and `heading_fingerprint`; the columns the amount kind needs and no others; the decimal mark is not also a grouping mark; every name is from the lists above. Any failure is `ProfileInvalid` naming the field.
  - `sniff_kind`: skip a UTF-8 byte-order mark and leading white space; text starting `OFXHEADER:`, `<?xml`, `<?OFX` or `<OFX>` (case ignored) is `Ofx`; a first line starting `!Type:`, `!Account`, `!Option:` or `!Clear:` is `Qif`; anything else is `Csv`.
  - `decode`: a UTF-8 byte-order mark means `Utf8Bom` (mark removed); a UTF-16 mark is `import.encoding`; a pinned encoding is used as stated (`encoding_rs::UTF_8.decode_without_bom_handling_and_without_replacement`, `None` meaning `import.encoding`); otherwise valid UTF-8, else Windows-1252 (`encoding_rs::WINDOWS_1252.decode_without_bom_handling`). Its failures carry stage `file.decode` and no profile.
  - `detect_separator`: over the first 50 non-blank lines, for each of `,` `;` tab `|`, split each line with the `csv` crate (`csv::ReaderBuilder::new().delimiter(b).has_headers(false).flexible(true)`), take the most common column count that is at least 2 (the larger on a tie) and its score, the number of lines that have it. A mark whose score covers at least half the lines qualifies. Among qualifying marks the larger column count wins, then the higher score, then the earlier mark in that list; none qualifies: `None`. (A decimal comma gives two columns on most lines; the real separator gives more.)
  - `read_csv`: `check_size` first. For each profile in the order given: decode (its encoding, or detection; a pinned encoding that cannot decode the bytes means this profile does not match; 2026-12-17, note 0015: so does a profile pinned to Windows-1252 when the bytes, with no byte-order mark, are valid UTF-8 holding a byte of 0x80 or above, because Windows-1252 decodes any bytes and would garble UTF-8 text under a heading of plain ASCII letters), take its separator (or detection), and look for a line whose cells have the profile's heading fingerprint, first at line `skip_above + 1`, then at each of lines 1 to 20. The first profile that finds its heading reads the file; none gives `NeedsMapping`. Rows are the non-blank lines after the heading, without the last `skip_below` of them (2026-12-17, note 0015: each of those is looked at first, and one with the heading's cell count and a date cell `parse_date` reads would be a row, so the whole file fails with `import.csv.footer`, stage `csv.rows`, its line and its shapes; otherwise a missing or shorter footer would drop the last transaction without a trace). A row whose cell count differs from the heading's is `import.csv.column_count`; a date cell that `parse_date` refuses is `import.csv.date`; a profile with a fixed currency other than `currency` is `import.csv.currency`: each fails the whole file with stage `csv.rows`, the profile id, the line number and the `FieldShape` of every cell on that line. An amount that needs review, or a currency-column cell that is not the account's code, makes that row `NeedsReview` and the file carries on. `description` is the description cells joined by one space, otherwise untouched. `raw` pairs each heading cell with the row's cell. `closing_balance` and `account_last4` are `None` for CSV.
  - The proposal: the heading row is the first of lines 1 to 20 with at least two non-blank cells, every one of which has a `heading_role`; its columns take those roles with evidence `heading` (a blank heading cell: `Ignore`, no heading). With no such line, over the first 50 rows the first column whose non-blank cells are all `Date` is `Date`, the first column whose non-blank cells are all `Number` is `Amount`, the column of other text (not all `Date`, not all `Number`) with the longest average length is `Description`, the rest `Ignore`, evidence `shape`. `shape` in a proposal is the shape of the column's first non-blank data cell. (clarified 2026-12-17, note 0015)
- [x] **Step 5: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- import:: && cargo test --locked -p croesus-core --test readers`
- [x] **Step 6: Commit.** `git add crates/core data/import-profiles docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add CSV reader, import profiles and mapping proposals"` (`docs/decisions` added 2026-12-17: the step creates note 0015).

### Task 2.5: OFX and QFX reader
**Files:**
- Create: `crates/core/src/import/ofx.rs`
- Modify: `crates/core/src/import/mod.rs`, the layouts-and-wording note from 2.4
- Test: inline in `ofx.rs`; `crates/core/tests/readers.rs`

**Interfaces:**
- Consumes: `ReadFile`, `RawRecord`, `ParsedRow`, `RowReading`, `ImportFailure`, `FieldShape`, `shape`, `field_kind`, `MAX_FILE_BYTES` (2.4); `parse_amount`, `NumberFormat` (2.1); `encoding_rs` decoding as in 2.4.
- Produces: `pub const MAX_FIELD_BYTES: usize = 64 * 1024; pub const MAX_DEPTH: usize = 32; pub fn read_ofx(bytes: &[u8], currency: Currency) -> Result<ReadFile>;` with `profile_id == "ofx"`. `ImportFailed` codes and stages: as listed in 2.4 (`ofx.header`, `ofx.markup`, `ofx.statement`, `ofx.rows`).

- [x] **Step 1: Write the failing tests.**
```rust
// ofx.rs (private helpers under test: fn header_encoding(bytes: &[u8]) -> Result<TextEncoding>; fn leaf_text(body: &str, tag: &str) -> Result<Option<String>>)
#[test] fn header_decides_the_encoding_in_a_fixed_order() {
    let enc = |h: &str| header_encoding(h.as_bytes()).map_err(|e| e.code()); assert_eq!(enc("OFXHEADER:100\nENCODING:UTF-8\nCHARSET:NONE\n\n<OFX>"), Ok(TextEncoding::Utf8)); assert_eq!(enc("OFXHEADER:100\nENCODING:UNICODE\nCHARSET:1252\n\n<OFX>"), Ok(TextEncoding::Utf8));   // an É written in UTF-8 stays É
    for c in ["CHARSET:1252\n", "CHARSET:ISO-8859-1\n", "CHARSET:NONE\n", ""] { assert_eq!(enc(&format!("OFXHEADER:100\nENCODING:USASCII\n{c}\n<OFX>")), Ok(TextEncoding::Windows1252)); }
    assert_eq!(enc("OFXHEADER:100\nENCODING:USASCII\nCHARSET:8859-15\n\n<OFX>"), Err("import.ofx.charset")); assert_eq!(enc("<?xml version=\"1.0\" encoding=\"KOI8-R\"?>"), Err("import.ofx.charset")); assert_eq!(enc("Date,Amount"), Err("import.ofx.header"));
}
#[test] fn entities_bare_ampersands_both_forms_and_refused_markup() {
    assert_eq!(leaf_text("<OFX><NAME>AT&T &amp; CO &#233;&#xE9; &lt;x&gt; &quot;&apos; &nbsp;</OFX>", "NAME").unwrap().unwrap(), "AT&T & CO éé <x> \"' &nbsp;");
    for body in ["<OFX><A><B>1\n<C>2\n</A></OFX>", "<OFX><A><B>1</B><C>2</C></A></OFX>"] { assert_eq!(leaf_text(body, "C").unwrap().unwrap(), "2"); }
    assert_eq!(leaf_text("<!DOCTYPE OFX SYSTEM \"x\"><OFX><A>1</OFX>", "A").unwrap_err().code(), "import.ofx.markup");
    let empty_memo = "<OFX><STMTTRN><NAME>A<MEMO>\n<FITID>7</STMTTRN></OFX>"; assert_eq!(leaf_text(empty_memo, "MEMO").unwrap().unwrap(), ""); assert_eq!(leaf_text(empty_memo, "FITID").unwrap().unwrap(), "7");
    assert_eq!(leaf_text("<OFX><NAME>A</OF", "NAME").unwrap_err().code(), "import.ofx.truncated");   // input that ends inside a tag
}
// tests/readers.rs
fn ofx(file: &str, currency: Currency) -> Result<ReadFile> { read_ofx(&fixture(file), currency) }
fn dated(r: &ReadFile) -> Vec<(time::Date, i64)> { parsed(r).iter().map(|p| (p.posted_date, p.amount_minor)).collect() }
#[test] fn bank_and_card_statements_read_in_both_forms() {
    for (file, currency) in [("bank/fr-ofx-bank-1.ofx", Currency::Eur), ("bank/fr-ofx-card-1.ofx", Currency::Eur), ("bank/us-ofx2-bank-1.ofx", Currency::Usd), ("bank/us-qfx-card-1.qfx", Currency::Usd)] {
        let r = ofx(file, currency).unwrap(); assert_eq!(r.profile_id, "ofx"); assert!(r.stable_ids); assert!(r.closing_balance.is_some()); assert_eq!(r.account_last4.as_ref().map(|s| s.len()), Some(4));
        assert_eq!(parsed(&r).len(), expected_rows(file.trim_start_matches("bank/"))); assert!(parsed(&r).iter().all(|p| p.source_id.is_some()));
    }
    assert!(parsed(&ofx("bank/fr-ofx-bank-1.ofx", Currency::Eur).unwrap()).iter().any(|p| p.description.contains('É')));   // the charset comes from the header
}
#[test] fn broken_files_fail_or_degrade_as_stated() {
    let code = |file: &str| ofx(file, Currency::Eur).err().unwrap().code(); let good = ofx("bank/fr-ofx-bank-1.ofx", Currency::Eur).unwrap();
    assert_eq!(code("bank/broken/ofx-truncated.ofx"), "import.ofx.truncated"); assert_eq!(code("bank/broken/ofx-too-deep.ofx"), "import.ofx.depth"); assert_eq!(code("bank/broken/ofx-oversized-field.ofx"), "import.ofx.field_too_large");
    assert_eq!(ofx("bank/fr-ofx-bank-1.ofx", Currency::Usd).err().unwrap().code(), "import.ofx.currency");
    let missing = ofx("bank/broken/ofx-missing-fitid.ofx", Currency::Eur).unwrap(); assert!(!missing.stable_ids); assert_eq!(parsed(&missing).iter().filter(|p| p.source_id.is_none()).count(), 1);
    let twice = ofx("bank/broken/ofx-duplicate-fitid.ofx", Currency::Eur).unwrap(); assert!(!twice.stable_ids); assert_eq!(dated(&twice), dated(&good)); assert_eq!(dated(&missing), dated(&good));   // every row is kept
    for file in ["bank/broken/ofx-decimal-comma.ofx", "bank/broken/ofx-date-timezone.ofx"] { assert_eq!(dated(&ofx(file, Currency::Eur).unwrap()), dated(&good)); }
}
```
- [x] **Step 2: Run and see them fail.** With `pub mod ofx;` declared and the file holding only the tests, `cargo test --locked -p croesus-core --lib -- import::ofx` does not compile: `cannot find function` `header_encoding` and `leaf_text`, `cannot find type` `TextEncoding`; run on its own, `cargo test --locked -p croesus-core --test readers` does not compile: `unresolved import` of `read_ofx` (Rust 1.97; corrected 2026-12-17, note 0015).
- [x] **Step 3: Implement `read_ofx` in `import/ofx.rs`.** Begin the file with this comment, and add the same sentence to the decision note of task 2.4:
```rust
//! Built from invented samples; confirm against layout samples in stage 3.
//! The OFX and QFX layout handled here comes from general knowledge of the format, not from a source read for this project.
```
  1. Header (`check_size` first; failures here have stage `ofx.header`). A file starting `OFXHEADER:` has `KEY:VALUE` lines up to the first `<`, judged in this order: `ENCODING:UTF-8` or `ENCODING:UNICODE` means UTF-8, whatever `CHARSET` says; otherwise `ENCODING:USASCII` (or no `ENCODING`) with `CHARSET` `1252`, `ISO-8859-1`, `NONE` or no `CHARSET` means Windows-1252; anything else is `import.ofx.charset`. A file starting `<?xml` or `<?OFX` takes `encoding="…"` from the XML declaration: `UTF-8` (or none) is UTF-8, `windows-1252` or `ISO-8859-1` is Windows-1252, anything else `import.ofx.charset`. Neither start: `import.ofx.header`.
  2. One tokenizer for both forms, over the decoded text: open tag, close tag, text. `<?…?>` is skipped; any `<!` is `import.ofx.markup`; in text only `&amp; &lt; &gt; &quot; &apos;`, `&#N;` and `&#xN;` are replaced and every other `&` stays as written. No XML library, no outside reference, no document type processing.
  3. Tree (failures in items 2 and 3 have stage `ofx.markup`): an open tag followed by non-blank text is a leaf (a close tag of the same name directly after it is consumed); so is one of `NAME`, `MEMO`, `CHECKNUM`, `REFNUM`, `PAYEEID`, `DTUSER` followed by blank text, with empty text (SGML files write empty fields that way); otherwise it is an aggregate, pushed on a stack. A close tag must match the top of the stack, else `import.ofx.structure`. Depth above `MAX_DEPTH`: `import.ofx.depth`. A leaf text above `MAX_FIELD_BYTES`: `import.ofx.field_too_large`. End of input inside a tag, or with the stack not empty: `import.ofx.truncated`. Unknown tags are read and ignored.
  4. Stage `ofx.statement`: exactly one statement, at `OFX/BANKMSGSRSV1/STMTTRNRS/STMTRS` or `OFX/CREDITCARDMSGSRSV1/CCSTMTTRNRS/CCSTMTRS`; none or several: `import.ofx.statement_count`. `CURDEF` must be the account's code, else `import.ofx.currency`. `account_last4` is the last four characters of `BANKACCTFROM/ACCTID` or `CCACCTFROM/ACCTID`. `closing_balance` is `LEDGERBAL` (`DTASOF`, `BALAMT`), or `None` when either cannot be read.
  5. Each `BANKTRANLIST/STMTTRN`, numbered from 1, becomes one raw record holding every leaf as (tag, text), and one row: `DTPOSTED` and `DTUSER` are the first eight characters read as `YYYYMMDD`, never shifted by any time zone that follows (missing or unreadable `DTPOSTED`: `import.ofx.date`, stage `ofx.rows`, with the record's field shapes); `TRNAMT` goes through `parse_amount` with no grouping marks, `LeadingMinus` only, and the decimal mark `,` if the text has a comma, `.` otherwise; `source_id` is `FITID` when not blank; `description` is `NAME`, then a space and `MEMO` when `MEMO` is present, not empty and different; `MEMO` alone when `NAME` is absent or empty; `CHECK <CHECKNUM>` when both are absent or empty.
  6. `stable_ids` is true only when every row has a `FITID` and none repeats within the file.
- [x] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- import::ofx && cargo test --locked -p croesus-core --test readers`
- [x] **Step 5: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add in-house OFX and QFX reader"`

### Task 2.6: QIF reader
**Files:**
- Create: `crates/core/src/import/qif.rs`
- Modify: `crates/core/src/import/mod.rs`, the layouts-and-wording note from 2.4
- Test: inline in `qif.rs`; `crates/core/tests/readers.rs`

**Interfaces:**
- Consumes: `ReadFile`, `RawRecord`, `ParsedRow`, `RowReading`, `ImportFailure`, `decode`, `MAX_FILE_BYTES` (2.4); `AmountReading`, `time::ymd` (2.1).
- Produces: `pub enum DateOrder { DayFirst, MonthFirst }`, `pub enum QifOutcome { Read(ReadFile), NeedsDateOrder }`, `pub fn read_qif(bytes: &[u8], order: Option<DateOrder>) -> Result<QifOutcome>;` with `profile_id == "qif"`, `stable_ids == false`, every `source_id` `None`. `ImportFailed` codes and stages: as listed in 2.4 (`qif.type`, `qif.records`).

- [x] **Step 1: Write the failing tests.**
```rust
// qif.rs (private helper under test: fn qif_amount(text: &str) -> AmountReading)
#[test] fn amounts_are_read_only_when_one_reading_is_possible() {
    use AmountReading::{Minor, NeedsReview};
    assert_eq!(qif_amount("-4.50"), Minor(-450)); assert_eq!(qif_amount("-1,234.56"), Minor(-123456)); assert_eq!(qif_amount("1.234,56"), Minor(123456)); assert_eq!(qif_amount("12"), Minor(1200));
    assert_eq!(qif_amount("1,234"), NeedsReview("amount.ambiguous")); assert_eq!(qif_amount("1.2.3"), NeedsReview("amount.malformed"));
}
// tests/readers.rs
#[test] fn bank_file_finds_its_own_date_order() {
    let QifOutcome::Read(r) = read_qif(&fixture("bank/us-qif-1.qif"), None).unwrap() else { panic!() };
    assert_eq!(r.profile_id, "qif"); assert!(!r.stable_ids); assert_eq!(parsed(&r).len(), expected_rows("us-qif-1.qif")); assert!(parsed(&r).iter().any(|p| p.posted_date == ymd(2026, 9, 24)));
}
#[test] fn ambiguous_dates_import_nothing_until_the_order_is_given() {
    let bytes = fixture("bank/broken/qif-ambiguous-dates.qif"); assert!(matches!(read_qif(&bytes, None).unwrap(), QifOutcome::NeedsDateOrder));
    let first = |order| match read_qif(&bytes, Some(order)).unwrap() { QifOutcome::Read(r) => parsed(&r)[0].posted_date, _ => panic!() };
    assert_eq!(first(DateOrder::DayFirst), ymd(2026, 4, 3)); assert_eq!(first(DateOrder::MonthFirst), ymd(2026, 3, 4));
}
#[test] fn mixed_dates_and_other_types_fail() {
    assert_eq!(read_qif(&fixture("bank/broken/qif-mixed-dates.qif"), None).err().unwrap().code(), "import.qif.dates");
    assert_eq!(read_qif(&fixture("bank/broken/qif-investment.qif"), None).err().unwrap().code(), "import.qif.type");
    assert_eq!(read_qif(&fixture("bank/us-qif-1.qif"), Some(DateOrder::DayFirst)).err().unwrap().code(), "import.qif.dates");   // a stated order that does not fit is refused, not bent
}
```
- [x] **Step 2: Run and see them fail.** With `pub mod qif;` declared and the file holding only the test, `cargo test --locked -p croesus-core --lib -- import::qif && cargo test --locked -p croesus-core --test readers` does not compile: `cannot find function` `qif_amount` and `unresolved import` `AmountReading` in the inline test; run on its own, the integration test reports `unresolved import` of `DateOrder`, `QifOutcome` and `read_qif` (Rust 1.97; corrected 2026-12-17, note 0015).
- [x] **Step 3: Implement `read_qif` in `import/qif.rs`,** starting the file with the same two comment lines as `ofx.rs` (with "QIF" for "OFX and QFX"), and add that sentence to the decision note.
  1. `check_size`, then decode with `decode(bytes, None)`. Lines are trimmed of line endings only. `!Type:Bank`, `!Type:CCard` and `!Type:Cash` start a list of records; `!Option:` and `!Clear:` lines are skipped; after `!Account`, lines up to the next `^` are skipped; any other `!Type:` is `import.qif.type`.
  2. A record is the lines up to `^`; its first character is the field code, the rest the text. Every line goes into the raw record as (code, text). `D` is the date, `T` the amount (`U` is used when there is no `T`; a `T` and `U` that differ make the row `NeedsReview("qif.amount_conflict")`), `P` then a space and `M` the description. `N`, `L` and every other code are kept in the raw record only. A record with no `D`, or with neither `T` nor `U`, is `import.qif.record`.
  3. Amount: optional leading `-`; digits with at most `,` and `.` as marks. No mark: whole units. One kind of mark, once, followed by 1 or 2 digits: the decimal mark. Both kinds, the later one once and followed by exactly 2 digits, the earlier one only between 3-digit groups: the later is the decimal mark. One kind of mark followed by exactly 3 digits: `amount.ambiguous`. Anything else: `amount.malformed`. (2026-12-17, note 0015: a value too large for the ledger is `amount.overflow`, as in task 2.1; one kind of mark written more than once, as in `1,234,567`, is `amount.malformed`.)
  4. Date: three numbers divided by `/`, `-`, `.` or `'`, spaces allowed around them; a two-digit year means 2000 plus it; a first part of four digits is year, month, day. Order for the others: try `DayFirst` and `MonthFirst` over every record. Only one fits every date: use it. Both fit: return `NeedsDateOrder` unless `order` is given. Neither fits, or the given `order` does not fit every date: `import.qif.dates`. (2026-12-17, note 0015: when both fit and read every date alike, as year-first dates or a day equal to its month do, no order is needed and none is asked for.)
- [x] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- import::qif && cargo test --locked -p croesus-core --test readers`
- [x] **Step 5: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add best-effort QIF reader"`

### Task 2.7: Normalising and fingerprints
**Files:**
- Create: `crates/core/src/import/normalise.rs`
- Modify: `crates/core/src/import/mod.rs`, the layouts-and-wording note from 2.4
- Test: inline in `normalise.rs`

**Interfaces:**
- Consumes: `AccountId` (2.2), `date_to_text` (2.1), `sha2::Sha256`.
- Produces: `pub fn clean_description(original: &str) -> String; pub fn fingerprint(account: AccountId, posted: time::Date, amount_minor: i64, cleaned: &str) -> String; pub fn ordinals(fingerprints: &[String]) -> Vec<u32>;`

- [x] **Step 1: Write the failing tests.**
```rust
#[test] fn cleaning_is_the_closed_list_and_nothing_more() {
    for (original, cleaned) in [
        ("  Brassfern   Coffee\tCo.  ", "BRASSFERN COFFEE CO."), ("POS DEBIT Brassfern Coffee Co 00412345", "BRASSFERN COFFEE CO"),
        ("CARTE X0004 02/09 Boulangerie Tournepierre", "BOULANGERIE TOURNEPIERRE"), ("PAIEMENT CB *0004 Épicerie Vauclos", "ÉPICERIE VAUCLOS"),
        ("Marrowgate Pharmacy #212", "MARROWGATE PHARMACY #212"), ("Wrenfield Books CANARY-7QX2M9KA", "WRENFIELD BOOKS CANARY-7QX2M9KA"),
        ("Okaloo Rideshare 20260903 #0041234567", "OKALOO RIDESHARE"), ("VISA", "VISA"), ("Carter's Diner", "CARTER'S DINER"), ("", ""),
    ] { assert_eq!(clean_description(original), cleaned); }
}
#[test] fn fingerprint_is_pinned() { assert_eq!(fingerprint(AccountId(7), crate::time::ymd(2026, 11, 3).unwrap(), -450, "BRASSFERN COFFEE CO"), "d9c7f0db37bc231e2e19e2d8b0f7e87c2c2b2710eeb118ae776cdd5e99e6c0e7"); }
#[test] fn ordinal_counts_earlier_equal_fingerprints() { let f = |s: &str| s.to_string(); assert_eq!(ordinals(&[f("a"), f("b"), f("a"), f("a"), f("b")]), [0, 0, 1, 2, 1]); }
```
- [x] **Step 2: Run and see them fail.** With `pub mod normalise;` declared and the file holding only the tests, `cargo test --locked -p croesus-core --lib -- import::normalise` does not compile: `cannot find function` `clean_description`, `fingerprint`, `ordinals`, and `cannot find function, tuple struct or tuple variant` `AccountId`, which the module's own `use` line (step 3) brings into the tests (Rust 1.97; corrected 2026-12-17, note 0015).
- [x] **Step 3: Implement the three functions in `import/normalise.rs`.** `clean_description`: (1) collapse every run of white space to one space and trim; (2) upper-case with `str::to_uppercase`; (3) while the text starts with one of `POS DEBIT`, `POS PURCHASE`, `DEBIT CARD PURCHASE`, `CHECKCARD`, `VISA`, `MASTERCARD`, `PAIEMENT PAR CARTE`, `PAIEMENT CB`, `ACHAT CB`, `CARTE`, `CB` (a constant `NOISE_PREFIXES`, under the comment `// General knowledge of card-payment wording, not read from a source: see the decision note.`, and listed in that note; longest first) followed by a space, remove it, then remove one following word of the form `X` or `*` plus four digits, then one following word of the form `dd/dd`; (4) while the last word is six or more digits, or `#` followed by six or more digits, remove it; (5) if nothing is left, return the result of step 2. `fingerprint`: lower-case hex SHA-256 of the account id in decimal, the date as `YYYY-MM-DD`, the amount in decimal with a leading `-` when negative, and the cleaned description, joined by U+001F. This list is version 1: changing it later means recomputing every stored cleaned description and fingerprint from the original in the same change, with a decision note.
- [x] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- import::normalise`
- [x] **Step 5: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add cleaned descriptions and fingerprints"`

### Task 2.8: Matching
**Files:**
- Create: `crates/core/src/import/matcher.rs`
- Modify: `crates/core/src/settings.rs` (stage 1's module for the settings table; the struct goes beside its functions and stores nothing), `crates/core/src/import/mod.rs`
- Test: inline in `matcher.rs`

**Interfaces:**
- Consumes: `TransactionId`, `Status`, `AccountId` (2.2); `fingerprint`, `ordinals`, `clean_description` (2.7); `days_between` (2.1); `ReasonCode`; 2026-12-17 (note 0016): `SourceKind` (2.2).
- Produces:
```rust
// settings.rs
pub struct Settings { pub loose_match_days: u32, pub loose_match_shared_words_permille: u32, pub transfer_days: u32, pub rate_max_age_days: u32, pub transfer_rate_tolerance_percent: u32, pub transfer_review_tolerance_percent: u32, pub transfer_rate_band_e8: (i64, i64) }
impl Default for Settings   // 7, 600, 5, 7, 3, 10, (50_000_000, 200_000_000)
// import/matcher.rs
pub struct Incoming { pub posted_date: time::Date, pub amount_minor: i64, pub cleaned: String, pub source_id: Option<String>, pub fingerprint: String, pub ordinal: u32, pub status: Status }
pub struct Stored { pub id: TransactionId, pub posted_date: time::Date, pub amount_minor: i64, pub cleaned: String, pub source_id: Option<String>, pub fingerprint: String, pub ordinal: u32, pub status: Status, pub source_kind: SourceKind, pub same_source: bool, pub aliases: Vec<(String, u32)> }   // source_kind and aliases: 2026-12-17, note 0016
pub enum Layer { SourceId, Fingerprint, Loose }
pub enum Decision { Create, Merge { into: TransactionId, layer: Layer }, CreateAndReview { candidate: TransactionId, reason: ReasonCode } }
pub fn decide(incoming: &[Incoming], stored: &[Stored], stable_ids: bool, settings: &Settings) -> Vec<Decision>;   // one decision per incoming row, same order
```
`same_source` means: the stored row is posted and a raw record of a batch read with the same profile id as this one points at it, with outcome `created` or `merged` (task 2.9a reads it so). A row once manual or pending that a file of this profile merged into is therefore `same_source`, and so is a row that two profiles reached, for both. A pending row, a manual row never merged, and a row only a connection or another profile reached are not. 2026-12-17 (review of tasks 2.8 to 2.9b, note 0016): `source_kind` is the row's own; `aliases` are the fingerprints and ordinals the row's raw records were read as, other than its own (task 2.9a, decision 36). A row "from elsewhere" is one that is posted, not `same_source` and not `manual`: a file of another profile or a connection reached it.

- [x] **Step 1: Write the failing tests.** 2026-12-17 (review of tasks 2.8 to 2.9b, note 0016): `st` fills the two new fields of `Stored`, a row that is not `same_source` being a manual one, and `elsewhere` gives a posted row of another profile, which `same_days_in_csv_then_ofx_merge_or_ask` now uses; every expected decision is unchanged.
```rust
const A: AccountId = AccountId(1);
fn day(d: u8) -> time::Date { crate::time::ymd(2026, 9, d).unwrap() }
fn inc(d: u8, minor: i64, text: &str) -> Incoming { let cleaned = clean_description(text); Incoming { posted_date: day(d), amount_minor: minor, fingerprint: fingerprint(A, day(d), minor, &cleaned), cleaned, source_id: None, ordinal: 0, status: Status::Posted } }
fn numbered(mut rows: Vec<Incoming>) -> Vec<Incoming> { let n = ordinals(&rows.iter().map(|r| r.fingerprint.clone()).collect::<Vec<_>>()); for (row, ordinal) in rows.iter_mut().zip(n) { row.ordinal = ordinal; } rows }
fn st(id: i64, row: &Incoming, same_source: bool) -> Stored { Stored { id: TransactionId(id), posted_date: row.posted_date, amount_minor: row.amount_minor, cleaned: row.cleaned.clone(), source_id: row.source_id.clone(), fingerprint: row.fingerprint.clone(), ordinal: row.ordinal, status: row.status, source_kind: if same_source { SourceKind::File } else { SourceKind::Manual }, same_source, aliases: Vec::new() } }
fn elsewhere(id: i64, row: &Incoming) -> Stored { Stored { source_kind: SourceKind::File, ..st(id, row, false) } }   // a posted row a file of another profile created
fn run(incoming: &[Incoming], stored: &[Stored]) -> Vec<Decision> { decide(incoming, stored, false, &Settings::default()) }
fn merge(id: i64, layer: Layer) -> Decision { Decision::Merge { into: TransactionId(id), layer } }
#[test] fn overlap_creates_nothing_new() { let file = numbered(vec![inc(21, -450, "COFFEE"), inc(22, -1200, "BOOKS")]); let stored = [st(1, &file[0], true), st(2, &file[1], true)]; assert_eq!(run(&file, &stored), [merge(1, Layer::Fingerprint), merge(2, Layer::Fingerprint)]); }
#[test] fn twins_survive_overlap() {
    let file = numbered(vec![inc(24, -450, "COFFEE"), inc(24, -450, "COFFEE"), inc(24, -450, "COFFEE")]); let stored = [st(1, &file[0], true), st(2, &file[1], true)];
    assert_eq!(run(&file, &stored), [merge(1, Layer::Fingerprint), merge(2, Layer::Fingerprint), Decision::Create]);
}
#[test] fn rows_from_one_file_never_merge() { let file = numbered(vec![inc(24, -450, "COFFEE"), inc(24, -450, "COFFEE")]); assert_eq!(run(&file, &[]), [Decision::Create, Decision::Create]); }
#[test] fn weekly_identical_purchase_is_not_merged() {
    let last_week = numbered(vec![inc(28, -450, "BRASSFERN COFFEE CO")]); let file = numbered(vec![inc(28, -450, "BRASSFERN COFFEE CO"), inc(30, -450, "BRASSFERN COFFEE CO")]);
    assert_eq!(run(&file, &[st(1, &last_week[0], true)]), [merge(1, Layer::Fingerprint), Decision::Create]);
    assert_eq!(run(&file[1..], &[st(1, &inc(25, -450, "BRASSFERN COFFEE CO"), true)]), [Decision::Create]);   // stored row lies before the file's first day: no question raised
}
#[test] fn same_source_lookalike_inside_the_files_days_is_flagged_not_merged() {
    let file = numbered(vec![inc(20, -100, "A"), inc(27, -450, "BRASSFERN COFFEE"), inc(30, -100, "B")]); let stored = [st(9, &inc(25, -450, "BRASSFERN COFFEE CO"), true)];
    assert_eq!(run(&file, &stored)[1], Decision::CreateAndReview { candidate: TransactionId(9), reason: "match.same_source_lookalike" });
}
#[test] fn manual_or_pending_row_is_found_by_the_loose_layer() {
    let file = numbered(vec![inc(4, -450, "BRASSFERN COFFEE CO")]);
    assert_eq!(run(&file, &[st(3, &inc(3, -450, "Brassfern coffee"), false)]), [merge(3, Layer::Loose)]);                       // 2 of 3 words shared
    assert_eq!(run(&file, &[st(3, &inc(3, -450, "Brassfern"), false)]), [Decision::CreateAndReview { candidate: TransactionId(3), reason: "match.different_wording" }]);   // 1 of 3: asked, never merged
    assert_eq!(run(&numbered(vec![inc(12, -450, "BRASSFERN COFFEE CO")]), &[st(3, &inc(4, -450, "Brassfern coffee"), false)]), [Decision::Create]);   // 8 days
    let two = [st(3, &inc(1, -450, "Brassfern coffee"), false), st(5, &inc(3, -450, "Brassfern coffee"), false)];
    assert_eq!(run(&file, &two), [Decision::CreateAndReview { candidate: TransactionId(5), reason: "match.several_candidates" }]);   // two candidates: the nearest is named, nothing merges
}
#[test] fn source_id_is_used_only_when_stable_and_the_amount_agrees() {
    let mut row = inc(4, -450, "NEW WORDING"); row.source_id = Some("F1".into()); let mut old = st(8, &inc(2, -450, "OLD WORDING"), true); old.source_id = Some("F1".into());
    assert_eq!(decide(&[row.clone()], &[old.clone()], true, &Settings::default()), [merge(8, Layer::SourceId)]);
    assert_eq!(decide(&[row.clone()], &[old.clone()], false, &Settings::default()), [Decision::Create]);
    old.amount_minor = -999; assert_eq!(decide(&[row], &[old], true, &Settings::default()), [Decision::Create]);
}
#[test] fn same_days_in_csv_then_ofx_merge_or_ask() {   // one account's days read once as CSV and once as OFX (task 2.3's wordings): the other profile's row is open, so nothing is silently doubled
    let csv = inc(3, -450, "CARTE X0004 02/09 ÉPICERIE VAUCLOS"); let ofx = inc(3, -450, "ÉPICERIE VAUCLOS CARTE X0004"); let asked = [Decision::CreateAndReview { candidate: TransactionId(1), reason: "match.different_wording" }];
    assert_eq!(run(&numbered(vec![ofx.clone()]), &[elsewhere(1, &csv)]), asked); assert_eq!(run(&numbered(vec![csv]), &[elsewhere(1, &ofx)]), asked);
}
#[test] fn pending_row_with_a_different_posted_amount_raises_a_question() {
    let mut hold = st(4, &inc(2, -5000, "HOTEL VAUCLOS"), false); hold.status = Status::Pending; let file = numbered(vec![inc(5, -6240, "HOTEL VAUCLOS")]);
    assert_eq!(run(&file, &[hold.clone()]), [Decision::CreateAndReview { candidate: TransactionId(4), reason: "match.pending_amount_changed" }]);
    hold.status = Status::Posted; assert_eq!(run(&file, &[hold]), [Decision::Create]);   // only a pending row is replaced by another amount
}
```
- [x] **Step 2: Run and see them fail.** With `pub mod matcher;` declared and the file holding only the tests, `cargo test --locked -p croesus-core --lib -- import::matcher` does not compile: `cannot find type` `Settings`, `Incoming`, `Stored` and `cannot find function` `decide`; Rust 1.97 also reports `cannot find struct, variant or union type` `Incoming` and `Stored`, `cannot find type` `Decision`, `Layer`, `Status` and `AccountId`, `cannot find function, tuple struct or tuple variant` `TransactionId` and `AccountId`, and `cannot find function` `clean_description`, `fingerprint` and `ordinals`, which the module's `use` lines and the test module's own (step 3) bring into the tests (corrected 2026-12-17, note 0016).
- [x] **Step 3: Implement `Settings` and `decide`.** Three passes over the incoming rows in order, sharing one set of claimed stored ids; a stored row is claimed by at most one incoming row, and incoming rows are never compared with each other. 2026-12-17 (note 0016): only a merge claims a stored row; a question names its candidate and leaves it open to the file's later rows.
  1. Only when `stable_ids`: an incoming row with a `source_id` merges into the unclaimed stored row with the same `source_id` and the same amount (lowest id if several): `Layer::SourceId`.
  2. Each undecided row merges into the unclaimed stored row with the same `fingerprint` and `ordinal`: `Layer::Fingerprint`.
  3. Each undecided row: `L` = unclaimed stored rows with the same amount, posted dates at most `loose_match_days` apart, and shared words (the two cleaned descriptions split on spaces, as sets) with `intersection * 1000 >= union * loose_match_shared_words_permille`. `open` = rows of `L` that are not `same_source`. Exactly one in `open`: merge, `Layer::Loose`. More than one: `CreateAndReview` with the one nearest in date (lowest id on a tie), reason `match.several_candidates`. Otherwise the first of these three that finds an unclaimed stored row gives `CreateAndReview` with the nearest such row (lowest id on a tie): a `same_source` row of `L` dated within the first and last posted dates of the incoming rows, reason `match.same_source_lookalike`; for a posted incoming row, a pending row within `loose_match_days` with enough shared words and another amount of the same sign, reason `match.pending_amount_changed`; a row that is not `same_source`, with the same amount, within `loose_match_days` and too few shared words, reason `match.different_wording`. Otherwise `Create`. The last two never merge: a hold or tip that changes the amount, and a bank whose CSV and OFX word one purchase differently, become questions, not silent doubles.
  4. 2026-12-17 (review of tasks 2.8 to 2.9b, note 0016): pass 2 also merges into the unclaimed stored row one of whose `aliases` is the row's `fingerprint` and `ordinal` (decision 36). In pass 3, exactly one row in `open` that is from elsewhere (posted, not `same_source`, not `manual`) and dated another day than the incoming row is not merged: `CreateAndReview` naming it, reason `match.other_source_other_day` (decision 13). And every question of pass 3 names, among the rows its rule allows, the nearest one that no earlier question of the same file named, falling back to the nearest when all were named (decision 31). 2026-12-17 (re-check of tasks 2.8 to 2.9b, note 0016): "nearest" there means among the rows the fewest days away: a row not yet named is preferred only among those, so a farther row is never named while a nearer one is allowed.
- [x] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- import::matcher`
- [x] **Step 5: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add three-layer matching"` (`docs/decisions` added 2026-12-17: note 0016 holds the builder's choices)

### Task 2.9a: Import batches and the review queue
**Files:**
- Create: `crates/core/migrations/0003_import.sql`, `crates/core/src/import/batch.rs`, `crates/core/src/ledger/review.rs`
- Modify: `crates/core/src/vault/db.rs` (append `Migration { number: 3, name: "import", … }`; a dated line in the stage 2 library note), `crates/core/tests/vault_versions.rs` (`number_of_upgrade_files_is_pinned`: 3), `crates/core/src/import/profile.rs`, `crates/core/src/import/mod.rs`, `crates/core/src/ledger/mod.rs`, `crates/core/src/error.rs`, `crates/core/src/log.rs`, `crates/core/tests/support/mod.rs`; 2026-12-17 (note 0017): also `crates/core/src/ledger/transactions.rs`, the only writer of transactions and splits, which gains `set_columns`, `set_amount`, `delete` and `lowest_free_ordinal` for merges
- Test: `crates/core/tests/batches.rs`

**Interfaces:**
- Consumes: `read_csv`, `CsvOutcome`, `MappingProposal`, `built_in`, `Profile::from_toml`, `heading_fingerprint`, `sniff_kind`, `ReadFile`, `RowReading` (2.4); `read_ofx` (2.5); `read_qif`, `QifOutcome`, `DateOrder` (2.6); `clean_description`, `fingerprint`, `ordinals` (2.7); `decide`, `Incoming`, `Stored`, `Decision`, `Settings` (2.8); `transactions::insert`, `account`, `check_invariants`, `from_sqlite`, the id types (2.2); stage 1's `log::record(conn: &rusqlite::Connection, code: LogCode, rows: &[i64]) -> Result<()>`.
- Produces:
```rust
// import/batch.rs
pub struct ImportRequest<'a> { pub account: AccountId, pub bytes: &'a [u8], pub qif_date_order: Option<DateOrder> }
pub struct BatchReport { pub batch: BatchId, pub rows: u32, pub created: u32, pub merged: u32, pub review: u32, pub transfers_linked: u32 }
pub enum ImportOutcome { Imported(BatchReport), AlreadyImported { batch: BatchId }, NeedsMapping(MappingProposal), NeedsDateOrder }
pub fn import_file(conn: &mut rusqlite::Connection, request: &ImportRequest<'_>, settings: &Settings) -> Result<ImportOutcome>;
// import/profile.rs — add
pub fn save_mapping(conn: &rusqlite::Connection, profile_toml: &str) -> Result<()>;
pub fn saved_mappings(conn: &rusqlite::Connection) -> Result<Vec<Profile>>;
// ledger/review.rs
pub enum ReviewKind { PossibleDuplicate, PossibleTransfer, UnreadableRow, BalanceMismatch, CardSettlement }   // stored snake_case
pub enum Resolution { Merged, KeptBoth, Linked, Dismissed }                                                  // stored snake_case
pub struct NewReviewItem { pub kind: ReviewKind, pub transaction: Option<TransactionId>, pub candidate: Option<TransactionId>, pub batch: Option<BatchId>, pub raw_record: Option<i64>, pub reason: ReasonCode }
pub struct ReviewItem { pub id: ReviewId, pub kind: ReviewKind, pub transaction: Option<TransactionId>, pub candidate: Option<TransactionId>, pub batch: Option<BatchId>, pub raw_record: Option<i64>, pub reason: String, pub created_at: String, pub resolved_at: Option<String>, pub resolution: Option<Resolution> }
pub fn add(tx: &rusqlite::Transaction<'_>, item: &NewReviewItem, at: &str) -> Result<ReviewId>;
pub fn open_items(conn: &rusqlite::Connection) -> Result<Vec<ReviewItem>>;                        // unresolved, oldest first
pub fn resolve(conn: &mut rusqlite::Connection, id: ReviewId, resolution: Resolution) -> Result<()>;
// tests/support/mod.rs — add
pub fn fixture_accounts(conn: &rusqlite::Connection) -> std::collections::BTreeMap<String, AccountId>;   // one account per expected.json entry, named by its key, with its type, currency, country, last4 and settled_by
pub fn import(conn: &mut rusqlite::Connection, account: AccountId, bytes: &[u8]) -> BatchReport;   // import_file with default settings; panics unless Imported
pub fn stored(conn: &mut rusqlite::Connection, account: AccountId, date: time::Date, minor: i64, description: &str, status: Status) -> TransactionId;   // a manual-source row built with clean_description and fingerprint, lowest free ordinal, one Uncategorised split
pub fn dump(conn: &rusqlite::Connection) -> std::collections::BTreeMap<String, Vec<String>>;      // every table but `log` and `sqlite_%`: each row's values (NULL as "∅", BLOB as hex) joined by U+001F, ordered by the first column (stage 1's `secrets` has no rowid)
pub fn dump_without_batches(conn: &rusqlite::Connection) -> std::collections::BTreeMap<String, Vec<String>>;   // dump() minus the import_batches table
```
Errors: `AccountClosed` (`ledger.account_closed`), `ReviewNotFound` (`review.not_found`), `ResolutionNotAllowed` (`review.resolution_not_allowed`); `ImportFailed` code `import.account_mismatch`. Log code `LogCode::ImportCommitted`, whose `as_str()` is `import.committed`.

- [x] **Step 1: Write the failing tests.** 2026-12-17 (note 0017): in `answering_merged_replaces_a_pending_hold_with_its_posted_amount` the item's id is read into `question` before `resolve` takes `s.conn_mut()`, which Rust's borrow checker otherwise refuses (`cannot borrow s as immutable because it is also borrowed as mutable`); task 2.9b's `undo_is_blocked_by_a_merge_answered_into_its_row` has the same line and the same fix.
```rust
fn setup() -> (tempfile::TempDir, VaultSession, std::collections::BTreeMap<String, AccountId>) { let (dir, s) = invented_vault(); let acc = fixture_accounts(s.conn()); (dir, s, acc) }
fn request(account: AccountId, bytes: &[u8]) -> ImportRequest<'_> { ImportRequest { account, bytes, qif_date_order: None } }
const ONE_ROW: &[u8] = b"Date,Description,Amount,Balance\n09/03/2026,BRASSFERN COFFEE CO,-4.50,100.00\n";
fn duplicate(s: &mut VaultSession, a: AccountId) -> (ReviewItem, TransactionId) { stored(s.conn_mut(), a, ymd(2026, 9, 1), -450, "Brassfern coffee", Status::Pending); let near = stored(s.conn_mut(), a, ymd(2026, 9, 2), -450, "Brassfern coffee", Status::Pending); assert_eq!(import(s.conn_mut(), a, ONE_ROW).review, 1); (open_items(s.conn()).unwrap().remove(0), near) }   // two loose candidates: a new row and a question naming the nearer
fn distinct(key: &str) -> i64 { expected()["accounts"].as_array().unwrap().iter().find(|a| a["key"] == key).unwrap()["distinct"].as_i64().unwrap() }
#[test] fn import_creates_rows_splits_and_raw_records() {
    let (_dir, mut s, acc) = setup(); let n = expected_rows("us-checking-1.csv") as i64;
    let report = import(s.conn_mut(), acc["us-checking"], &fixture("bank/us-checking-1.csv"));
    assert_eq!((report.rows as i64, report.created as i64, report.merged, report.review), (n, n, 0, 0));
    for table in ["transactions", "splits", "raw_records"] { assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM {table}")), n); }
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions WHERE source_kind = 'file' AND status = 'posted' AND import_batch_id = 1 AND created_at = updated_at"), n);
    assert_eq!(count(s.conn(), "SELECT count(*) FROM import_batches WHERE profile_id = 'inv-us-checking' AND rows_created = rows_read AND undone_at IS NULL"), 1);
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}
#[test] fn same_file_again_creates_nothing_and_says_so() {
    let (_dir, mut s, acc) = setup(); let bytes = fixture("bank/fr-checking-1.csv"); import(s.conn_mut(), acc["fr-checking"], &bytes); let before = dump(s.conn());
    assert!(matches!(import_file(s.conn_mut(), &request(acc["fr-checking"], &bytes), &Settings::default()).unwrap(), ImportOutcome::AlreadyImported { batch: BatchId(1) })); assert_eq!(dump(s.conn()), before);
}
#[test] fn overlapping_file_adds_only_the_new_rows() {
    let (_dir, mut s, acc) = setup();
    for (key, one, two) in [("us-checking", "bank/us-checking-1.csv", "bank/us-checking-2.csv"), ("fr-ofx-bank", "bank/fr-ofx-bank-1.ofx", "bank/fr-ofx-bank-2.ofx"), ("us-qif", "bank/us-qif-1.qif", "bank/us-qif-2.qif")] {
        import(s.conn_mut(), acc[key], &fixture(one)); let second = import(s.conn_mut(), acc[key], &fixture(two)); assert_eq!((second.created + second.merged, second.review), (second.rows, 0));
        assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM transactions WHERE account_id = {}", acc[key].0)), distinct(key));
        assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM transactions WHERE account_id = {} AND posted_date = '2026-09-24' AND fingerprint_ordinal = 1", acc[key].0)), 1);   // the second twin
    }
}
#[test] fn unreadable_amount_becomes_a_review_item_not_a_row() {
    let (_dir, mut s, acc) = setup(); let report = import(s.conn_mut(), acc["fr-savings"], &fixture("bank/broken/csv-other-currency.csv")); assert_eq!((report.review, report.created), (1, report.rows - 1));
    let items = open_items(s.conn()).unwrap(); assert_eq!((items[0].kind, items[0].reason.as_str(), items[0].transaction), (ReviewKind::UnreadableRow, "amount.other_currency", None)); assert!(items[0].raw_record.is_some());
}
#[test] fn broken_file_closed_account_and_wrong_account_import_nothing() {
    let (_dir, mut s, acc) = setup(); close_account(s.conn(), acc["us-card"]).unwrap(); let before = dump(s.conn());
    let mut fail = |key: &str, file: &str| import_file(s.conn_mut(), &request(acc[key], &fixture(file)), &Settings::default()).err().unwrap().code();
    assert_eq!(fail("fr-checking", "bank/broken/csv-extra-footer.csv"), "import.csv.column_count");
    assert_eq!(fail("fr-ofx-card", "bank/fr-ofx-bank-1.ofx"), "import.account_mismatch");   // the file's last four characters are another account's
    assert_eq!(fail("us-card", "bank/us-card-1.csv"), "ledger.account_closed"); assert_eq!(dump(s.conn()), before);
}
#[test] fn closing_balance_disagreement_is_a_review_item_and_does_not_block() {
    let (_dir, mut s, acc) = setup(); import(s.conn_mut(), acc["fr-ofx-bank"], &fixture("bank/fr-ofx-bank-1.ofx")); assert!(open_items(s.conn()).unwrap().is_empty());
    let mut bytes = fixture("bank/fr-ofx-bank-2.ofx"); let at = bytes.windows(8).position(|w| w == b"<BALAMT>").unwrap() + 8; bytes.insert(at, b'9');   // one more leading digit
    assert_eq!(import(s.conn_mut(), acc["fr-ofx-bank"], &bytes).review, 1);
    let items = open_items(s.conn()).unwrap(); assert_eq!((items[0].kind, items[0].reason.as_str()), (ReviewKind::BalanceMismatch, "balance.mismatch"));
    assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM transactions WHERE account_id = {}", acc["fr-ofx-bank"].0)), distinct("fr-ofx-bank"));
    assert_eq!(resolve(s.conn_mut(), items[0].id, Resolution::Merged).unwrap_err().code(), "review.resolution_not_allowed");
}
#[test] fn resolving_records_the_answer_and_a_merge_keeps_the_raw_record() {
    let (_dir, mut s, acc) = setup(); let (item, near) = duplicate(&mut s, acc["us-checking"]); assert_eq!((item.kind, item.candidate), (ReviewKind::PossibleDuplicate, Some(near)));
    resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap(); assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 2); assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM raw_records WHERE outcome = 'merged' AND transaction_id = {}", near.0)), 1);
    assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM review_items WHERE id = {} AND resolution = 'merged' AND resolved_at IS NOT NULL AND transaction_id IS NULL", item.id.0)), 1);
    for answer in [Resolution::KeptBoth, Resolution::Dismissed] { let (_d, mut t, acc) = setup(); let (item, _) = duplicate(&mut t, acc["us-checking"]); resolve(t.conn_mut(), item.id, answer).unwrap(); assert_eq!((count(t.conn(), "SELECT count(*) FROM transactions"), open_items(t.conn()).unwrap().len()), (3, 0)); }
    assert_eq!(resolve(s.conn_mut(), ReviewId(99), Resolution::Dismissed).unwrap_err().code(), "review.not_found");
}
#[test] fn merge_is_refused_when_the_candidate_is_gone() {
    let (_dir, mut s, acc) = setup(); let (item, near) = duplicate(&mut s, acc["us-checking"]); s.conn().execute("DELETE FROM transactions WHERE id = ?1", [near.0]).unwrap();   // as an undo of the candidate's batch would
    assert_eq!(resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap_err().code(), "review.resolution_not_allowed"); assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 2);
}
#[test] fn a_merge_by_answer_is_found_by_the_next_overlapping_file() {
    let (_dir, mut s, acc) = setup(); let a = acc["us-checking"]; let (item, near) = duplicate(&mut s, a); resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap();   // the pending row took the file row's fields
    let next = import(s.conn_mut(), a, b"Date,Description,Amount,Balance\n09/03/2026,BRASSFERN COFFEE CO,-4.50,100.00\n09/04/2026,WRENFIELD BOOKS,-12.00,88.00\n");
    assert_eq!((next.merged, next.created, next.review), (1, 1, 0)); assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM transactions WHERE id = {} AND status = 'posted' AND posted_date = '2026-09-03'", near.0)), 1);
}
#[test] fn answering_merged_replaces_a_pending_hold_with_its_posted_amount() {
    let (_dir, mut s, acc) = setup(); let a = acc["us-checking"]; let hold = stored(s.conn_mut(), a, ymd(2026, 9, 2), -400, "Brassfern coffee co", Status::Pending);
    assert_eq!(import(s.conn_mut(), a, ONE_ROW).review, 1); let question = open_items(s.conn()).unwrap()[0].id; resolve(s.conn_mut(), question, Resolution::Merged).unwrap();   // match.pending_amount_changed
    assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM transactions WHERE id = {} AND amount_minor = -450 AND status = 'posted'", hold.0)), 1); assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 1); assert!(check_invariants(s.conn()).unwrap().is_clean());
}
#[test] fn same_file_into_another_account_is_refused() {
    let (_dir, mut s, acc) = setup(); let bytes = fixture("bank/us-checking-1.csv"); import(s.conn_mut(), acc["us-checking"], &bytes); let before = dump(s.conn());
    assert!(matches!(import_file(s.conn_mut(), &request(acc["us-qif"], &bytes), &Settings::default()).unwrap(), ImportOutcome::AlreadyImported { batch: BatchId(1) })); assert_eq!(dump(s.conn()), before);
}
fn coffee(qif: bool, day: u8) -> Vec<u8> { if qif { format!("!Type:Bank\nD09/{day}/2026\nT-4.50\nPBRASSFERN COFFEE CO\n^\n") } else { format!("Date,Description,Amount,Balance\n09/{day}/2026,BRASSFERN COFFEE CO,-4.50,100.00\n") }.into_bytes() }
#[test] fn once_manual_row_is_protected_like_a_file_row() {
    let (_dir, mut s, acc) = setup(); let a = acc["us-checking"]; stored(s.conn_mut(), a, ymd(2026, 9, 12), -450, "Brassfern coffee", Status::Pending);
    assert_eq!(import(s.conn_mut(), a, &coffee(false, 13)).merged, 1); assert_eq!(import(s.conn_mut(), a, &coffee(false, 18)).created, 1);   // the 09-12 entry became the file's 09-13 row; the 09-18 coffee is a new purchase
}
#[test] fn row_merged_from_another_profile_is_protected_for_both() {
    for first_is_qif in [false, true] { let (_dir, mut s, acc) = setup(); let a = acc["us-checking"]; import(s.conn_mut(), a, &coffee(first_is_qif, 13));
        assert_eq!(import(s.conn_mut(), a, &coffee(!first_is_qif, 13)).merged, 1); assert_eq!(import(s.conn_mut(), a, &coffee(!first_is_qif, 18)).created, 1); }
}
#[test] fn saved_mapping_is_used_on_the_next_import() {
    let (_dir, mut s, acc) = setup(); let bytes = fixture("bank/broken/csv-columns-reordered.csv");
    assert!(matches!(import_file(s.conn_mut(), &request(acc["us-checking"], &bytes), &Settings::default()).unwrap(), ImportOutcome::NeedsMapping(_)));
    let id = format!("mapping-{}", &heading_fingerprint(&["Date", "Amount", "Description", "Balance"])[..12]);
    let toml = include_str!("../../../data/import-profiles/inv-us-checking.toml").replace("inv-us-checking", &id).replace("\"Description\", \"Amount\"", "\"Amount\", \"Description\"").replace("columns = [1]", "columns = [2]").replace("column = 2", "column = 1");
    save_mapping(s.conn(), &toml).unwrap(); import(s.conn_mut(), acc["us-checking"], &bytes);
    assert_eq!(save_mapping(s.conn(), &toml.replace(&id, "mapping-000000000000")).unwrap_err().code(), "import.profile_invalid");   // the id must carry the heading fingerprint
}
```
- [x] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --test batches` does not compile: `import::batch` does not exist. Rust 1.97 reports `unresolved import` `croesus_core::import::batch`, `croesus_core::ledger::review` and `croesus_core::import::profile::save_mapping`, and `cannot find function` `fixture_accounts`, `import`, `stored` and `dump`, which step 4 adds to `tests/support/mod.rs` (corrected 2026-12-17, note 0017).
- [x] **Step 3: Write `crates/core/migrations/0003_import.sql` exactly as below, register it after `0002` and raise `number_of_upgrade_files_is_pinned` to 3.** 2026-12-17 (review of tasks 2.8 to 2.9b, note 0017): `raw_records` gains `fingerprint` and `fingerprint_ordinal`, what each row read was read as (decision 36), and two indexes for the lookups by row and by fingerprint; the file had not left the build machine, and no vault but a test's holds version 3.
```sql
CREATE TABLE raw_records (
  id INTEGER PRIMARY KEY, batch_id INTEGER NOT NULL REFERENCES import_batches(id), row_number INTEGER NOT NULL,
  fields TEXT NOT NULL CHECK (json_valid(fields)),                       -- [["name","text"],…], every original field in order
  outcome TEXT NOT NULL CHECK (outcome IN ('created','merged','review')),
  transaction_id INTEGER REFERENCES transactions(id) ON DELETE SET NULL,
  fingerprint TEXT, fingerprint_ordinal INTEGER CHECK (fingerprint_ordinal >= 0),   -- what the row was read as (task 2.7); NULL for outcome 'review'
  UNIQUE (batch_id, row_number),
  CHECK ((fingerprint IS NULL) = (fingerprint_ordinal IS NULL) AND (fingerprint IS NULL) = (outcome = 'review'))
) STRICT;
CREATE INDEX raw_records_by_transaction ON raw_records (transaction_id);
CREATE INDEX raw_records_by_fingerprint ON raw_records (fingerprint);
CREATE TABLE import_changes (
  id INTEGER PRIMARY KEY, batch_id INTEGER NOT NULL REFERENCES import_batches(id),
  transaction_id INTEGER NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
  field TEXT NOT NULL CHECK (field IN ('matched','status','posted_date','transaction_date','amount_minor','cleaned_description','source_kind','source_id',
                                       'fingerprint','fingerprint_ordinal','transfer_partner_id','splits','review','updated_at')),
  old_value TEXT                                                         -- the value before, as text; NULL when it was NULL
) STRICT;
CREATE INDEX import_changes_by_batch ON import_changes (batch_id);
CREATE TABLE review_items (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('possible_duplicate','possible_transfer','unreadable_row','balance_mismatch','card_settlement')),
  transaction_id INTEGER REFERENCES transactions(id) ON DELETE CASCADE, candidate_id INTEGER REFERENCES transactions(id) ON DELETE SET NULL,
  batch_id INTEGER REFERENCES import_batches(id), raw_record_id INTEGER REFERENCES raw_records(id) ON DELETE CASCADE,
  reason TEXT NOT NULL, created_at TEXT NOT NULL, resolved_at TEXT,
  resolution TEXT CHECK (resolution IN ('merged','kept_both','linked','dismissed'))
) STRICT;
CREATE TABLE import_mappings (id INTEGER PRIMARY KEY, heading_fingerprint TEXT NOT NULL UNIQUE, profile_toml TEXT NOT NULL, created_at TEXT NOT NULL) STRICT;
```
- [x] **Step 4: Implement `import_file`, the mapping functions, `review` and the support helpers.** `import_file`, in this order:
  1. `check_size`. Load the account; closed: `AccountClosed`. A batch of any account with the same SHA-256 of `bytes` and no `undone_at`: return `AlreadyImported` with that batch (one statement belongs to one account, so the same bytes picked for a second account import nothing).
  2. Read by `sniff_kind`: CSV with `built_in()` followed by `saved_mappings(conn)`; OFX; QIF with `qif_date_order`. `NeedsMapping` and `NeedsDateOrder` are returned as they are. When the file carries `account_last4` and the account has a `number_last4` that differs: `import.account_mismatch`, stage `import.account`.
  3. Open one database transaction and take one `now_utc_text()` for every write in it. Insert the batch row.
  4. Build one `Incoming` per parsed row (`clean_description`, `fingerprint`, `ordinals` over the file; status posted). Load as `Stored` the account's transactions dated from `loose_match_days` before the file's first posted date to `loose_match_days` after its last, with `same_source` = `t.status = 'posted' AND EXISTS (SELECT 1 FROM raw_records r JOIN import_batches b ON b.id = r.batch_id WHERE r.transaction_id = t.id AND r.outcome IN ('created','merged') AND b.profile_id = ?)` bound to the file's profile id (never derived from `import_batch_id`, which a merged row does not carry). Call `decide`.
  5. `Create` and `CreateAndReview`: `transactions::insert` with one Uncategorised split of the full amount and `fingerprint_ordinal` = the lowest ordinal no stored row of that account and fingerprint uses; `CreateAndReview` also adds a `PossibleDuplicate` item with the candidate and reason. Each row's raw record is inserted with it: outcome `created` (for `CreateAndReview` too) and the new id. A `NeedsReview` row's raw record has outcome `review` and no transaction, and an `UnreadableRow` item points at it.
  6. `Merge`: insert the raw record with outcome `merged` and the stored row's id, and write an `import_changes` row with field `matched`. If the stored row is pending or manual it takes the incoming row's `posted_date`, `transaction_date`, `cleaned_description`, `fingerprint` (with the lowest free ordinal), `source_kind` `file`, `source_id` and status `posted`; otherwise only a NULL `transaction_date` or `source_id` is filled. Every field that changes, and `updated_at`, gets one `import_changes` row holding the old value. `original_description` is never touched.
  7. Closing balance: when the file has one, store it on the batch. The anchor is the batch of this account, not undone, with the latest closing-balance date before this one (the higher id on a tie). Check that its balance plus every posted transaction of the account dated after it and up to this one equals this balance; if not, add a `BalanceMismatch` item (reason `balance.mismatch`, no transaction). No earlier balance: no check.
  8. Write the counts (`rows_created` and `rows_merged` count file rows only, never an entry the app adds such as a card settlement in 2.10; `rows_review` counts every review item added), run `check_invariants` (not clean: roll back and return `InvariantBroken`), `log::record(&tx, LogCode::ImportCommitted, &[batch])`, commit.

  `save_mapping` parses with `Profile::from_toml`, requires the id to be `mapping-` plus the first 12 hex characters of the profile's heading fingerprint and the fingerprint not to belong to a built-in profile (else `ProfileInvalid { field: "id" }` or `"heading"`), and stores the text. `resolve`: any kind accepts `KeptBoth` and `Dismissed`, which only record the answer. `Merged` is for `PossibleDuplicate` whose transaction has no transfer partner and whose candidate still exists, is in the same account and has no transfer partner, otherwise `ResolutionNotAllowed`; in one database transaction and in this order it points that row's raw records at `candidate` with outcome `merged`, sets the item's `transaction_id` to NULL while recording the answer (the cascade would otherwise delete the item), deletes the row, and then treats the candidate as step 6 treats a merged stored row, taking the deleted row's fields (so a pending or manual candidate becomes the posted row, with the lowest ordinal now free, and the next overlapping file finds it by fingerprint). For reason `match.pending_amount_changed` the candidate also takes the deleted row's amount, its single split moving with it (several splits: `ResolutionNotAllowed`). The `matched` row and every change row go under the item's batch when it has one, so the candidate's own batch cannot be undone while the item's batch stands, and undoing the item's batch puts the candidate back. `Linked` is `ResolutionNotAllowed` until task 2.10 adds it. An unknown or already resolved id is `ReviewNotFound`.

  2026-12-17 (note 0017), what the text above left open, as built: `Merged` is also `ResolutionNotAllowed` when a raw record of one batch points at the row and another of the same batch at the candidate (a question claims nothing, note 0016, so a later row of the same file may have merged into the candidate, and two rows of one file never merge); when the two amounts differ and the reason is not `match.pending_amount_changed`; and, for that reason, when the candidate is no longer pending. Before the row is deleted, its change rows of other batches are pointed at the candidate as its raw records are, so a later batch that merged into the row still has to be undone before the item's batch (2.9b, step 2) instead of losing its `matched` row to the cascade. 2026-12-17 (note 0018, task 2.9b): only its `matched` and `review` change rows move; a field's change row holds the deleted row's own old value, which undoing its batch would write over the candidate's, so it goes with the row. A merge that changes no field writes only its `matched` row and leaves `updated_at` as it was. A new amount gives the candidate a new split (category and note kept) through `transactions::set_amount`, so the `splits` change row can put the old one back by its id (2.9b, step 4). Every write to a transaction goes through `ledger::transactions` (`set_columns` writes a fingerprint and its ordinal in one statement, under the unique index). `save_mapping` over a heading already mapped replaces the stored text. A file's last four characters are compared with the account's without regard to ASCII letter case.

  2026-12-17 (review of tasks 2.8 to 2.9b, note 0017): a merge into a posted row keeps that row's fingerprint, and a `Merged` answer deletes the row that held the other, so the next file holding the merged row found nothing by fingerprint and, the row being `same_source` for it, created the purchase again or asked again. Now each raw record of a row that was read keeps that row's `fingerprint` and its `ordinal` among the file's rows (a new row of item 5 above and a merge of item 6 alike), and moves with the raw record when an answer merges; item 4 loads each stored row's `source_kind` and its `aliases` (the fingerprints and ordinals its raw records were read as, other than its own), and `lowest_free_ordinal` counts the ordinals of raw records as used, leaving out those of the row it is asked for (decision 36). An undo deletes the batch's raw records, so their aliases go with it. `resolve` with `Merged`, before it deletes the row, has every other open item that named the row as its candidate name the candidate instead, unless that item is about the candidate itself or a raw record of one batch points at its row and another at the candidate; those keep the table's `ON DELETE SET NULL`. Undoing the answer's batch later leaves them naming the candidate, since the row they named is gone with that batch.
- [x] **Step 5: Run and see them pass.** `cargo test --locked -p croesus-core --test batches`
- [x] **Step 6: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Import files as batches with a review queue"`

### Task 2.9b: Undo
**Files:**
- Modify: `crates/core/src/import/batch.rs`, `crates/core/src/error.rs`, `crates/core/src/log.rs`; 2026-12-17 (note 0018): also `crates/core/src/ledger/transactions.rs`, the only writer of transactions and splits, which gains `restore_splits`, `delete_batch_rows` and `Column::TransferPartnerId`, and `crates/core/src/ledger/review.rs`, whose `Merged` answer moves only the `matched` and `review` change rows of the row it deletes
- Test: `crates/core/tests/batches.rs`

**Interfaces:**
- Consumes: everything in 2.9a; `transactions::set_splits` (2.2).
- Produces: `pub struct UndoReport { pub removed: u32, pub restored: u32, pub edited_since: u32 }` and `pub fn undo(conn: &mut rusqlite::Connection, batch: BatchId, confirm_edited: bool) -> Result<UndoReport>;`. Errors: `BatchNotFound` (`import.batch_not_found`), `BatchAlreadyUndone` (`import.already_undone`), `UndoBlocked { by: BatchId }` (`import.undo_blocked`), `UndoNeedsConfirmation { edited: u32 }` (`import.undo_needs_confirmation`). Log code `LogCode::ImportUndone` (`as_str()` `import.undone`). 2026-12-17 (note 0018), in `ledger/transactions.rs`: `pub struct StoredSplit { pub id: SplitId, pub category: CategoryId, pub amount_minor: i64, pub item: Option<i64>, pub note: Option<String> }`, `pub fn restore_splits(tx: &rusqlite::Transaction<'_>, id: TransactionId, amount_minor: i64, splits: &[StoredSplit]) -> Result<()>;` (the amount, then the splits inserted under their ids, then the others deleted), `pub fn delete_batch_rows(tx: &rusqlite::Transaction<'_>, batch: BatchId, also: &[TransactionId]) -> Result<usize>;` (step 5's one statement), and `Column::TransferPartnerId`.

- [x] **Step 1: Write the failing tests.** 2026-12-17 (review of task 2.9b, note 0018): in `undo_is_blocked_by_a_merge_answered_into_its_row` the second batch's undo first asks for confirmation, since it throws the `Merged` answer away (step 3).
```rust
#[test] fn import_then_undo_restores_every_table() {
    let (_dir, mut s, acc) = setup(); import(s.conn_mut(), acc["us-checking"], &fixture("bank/us-checking-1.csv"));
    stored(s.conn_mut(), acc["fr-checking"], ymd(2026, 9, 16), 100000, "Virement recu", Status::Pending);   // the French file's posted row replaces this one, and undo must put it back
    for (key, file) in [("us-checking", "bank/us-checking-2.csv"), ("fr-checking", "bank/fr-checking-1.csv"), ("fr-ofx-card", "bank/fr-ofx-card-1.ofx"), ("us-qif", "bank/us-qif-1.qif")] {
        let before = dump_without_batches(s.conn()); let report = import(s.conn_mut(), acc[key], &fixture(file)); assert!(report.created > 0);
        let undone = undo(s.conn_mut(), report.batch, false).unwrap(); assert_eq!((undone.removed, undone.edited_since), (report.created, 0));
        assert_eq!(dump_without_batches(s.conn()), before, "{file}");
        assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM import_batches WHERE id = {} AND undone_at IS NOT NULL", report.batch.0)), 1);   // the batch row stays
    }
    import(s.conn_mut(), acc["us-qif"], &fixture("bank/us-qif-1.qif"));   // an undone file may be imported again
}
#[test] fn undo_needs_confirmation_when_the_owner_edited_a_row() {
    let (_dir, mut s, acc) = setup(); let report = import(s.conn_mut(), acc["us-card"], &fixture("bank/us-card-1.csv"));
    s.conn().execute("UPDATE transactions SET updated_at = '2030-01-01T00:00:00.000000Z' WHERE id = (SELECT min(id) FROM transactions)", []).unwrap();
    assert_eq!(undo(s.conn_mut(), report.batch, false).unwrap_err().code(), "import.undo_needs_confirmation"); assert_eq!(undo(s.conn_mut(), report.batch, true).unwrap().edited_since, 1);
    assert_eq!(undo(s.conn_mut(), report.batch, true).unwrap_err().code(), "import.already_undone"); assert_eq!(undo(s.conn_mut(), BatchId(99), true).unwrap_err().code(), "import.batch_not_found");
}
#[test] fn undo_is_refused_while_a_later_batch_depends_on_it() {
    let (_dir, mut s, acc) = setup(); let first = import(s.conn_mut(), acc["us-qif"], &fixture("bank/us-qif-1.qif")); let second = import(s.conn_mut(), acc["us-qif"], &fixture("bank/us-qif-2.qif"));
    assert_eq!(undo(s.conn_mut(), first.batch, false).unwrap_err().code(), "import.undo_blocked");
    undo(s.conn_mut(), second.batch, false).unwrap(); undo(s.conn_mut(), first.batch, false).unwrap(); assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 0);
}
#[test] fn undo_is_blocked_by_a_merge_answered_into_its_row() {
    let (_dir, mut s, acc) = setup(); let a = acc["us-checking"]; let first = import(s.conn_mut(), a, &coffee(false, 15));
    let second = import(s.conn_mut(), a, b"Date,Description,Amount,Balance\n09/13/2026,WRENFIELD BOOKS,-12.00,88.00\n09/16/2026,BRASSFERN COFFEE,-4.50,83.50\n09/18/2026,PINDLEWICK GROCERS,-20.00,63.50\n"); assert_eq!(second.review, 1);   // a same-source look-alike of the 09-15 row, and no merge
    let question = open_items(s.conn()).unwrap()[0].id; resolve(s.conn_mut(), question, Resolution::Merged).unwrap(); assert_eq!(undo(s.conn_mut(), first.batch, false).unwrap_err().code(), "import.undo_blocked");
    assert_eq!(undo(s.conn_mut(), second.batch, false).unwrap_err().code(), "import.undo_needs_confirmation");   // the answer belongs to the second batch (2026-12-17, note 0018)
    undo(s.conn_mut(), second.batch, true).unwrap(); undo(s.conn_mut(), first.batch, false).unwrap(); assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 0);
}
```
- [x] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --test batches undo` does not compile: `undo` is not defined. Rust 1.97 reports `unresolved import` `croesus_core::import::batch::undo` (2026-12-17, note 0018).
- [x] **Step 3: Implement `undo` in `import/batch.rs`,** in one database transaction:
  1. No such batch: `BatchNotFound`. `undone_at` set: `BatchAlreadyUndone`.
  2. If a later batch that is not undone has an `import_changes` row for any transaction this batch created or changed: `UndoBlocked` naming the earliest such batch. (Every merge, by a file or by a `Merged` answer, and every card row a settlement summed (task 2.10) leaves a `matched` row, so an overlapping later file, such an answer and a later settlement count.)
  3. `edited_since` = transactions this batch created whose `updated_at` differs from `created_at`: an owner's edit, and also a link made later, by answering a question or by a manual entry (task 2.10's `link` sets `updated_at`), since the undo throws that answer away. Not zero and `confirm_edited` false: `UndoNeedsConfirmation`.
  4. Walk this batch's `import_changes` from the newest to the oldest and put each old value back: a column for the plain fields; `splits` holds a JSON array of `[id, category_id, amount_minor, item_id, note]`, restored by inserting those rows with their ids and then deleting the others; `review` holds a review item id whose `resolved_at` and `resolution` go back to NULL; `matched` restores nothing. A row outside the batch that is still the transfer partner of a row this batch created with no change row (linked during `ledger::manual::add`) is, when it is a card counter-entry (`source_id` beginning `settlement:`, task 2.10), deleted in step 5 with the row it settles; any other such row is unlinked and gets one Uncategorised split. `restored` = the number of distinct transactions touched.
  5. Delete this batch's review items, exchange-rate rows (from task 2.11b on), raw records, then its transactions and the counter-entries found in step 4 in one `DELETE … WHERE import_batch_id = ?1 OR id IN (…)` statement (one statement, because foreign keys are on and a pair refers both ways; splits follow by cascade), then its `import_changes`. `removed` = file rows deleted (an entry the app made in this batch, such as a card settlement, is deleted but not counted, as in `rows_created`).
  6. Set `undone_at`, `log::record(&tx, LogCode::ImportUndone, &[batch])`, commit.

  2026-12-17 (note 0018), what the text above left open, as built: in step 2, "changed" means any change row of this batch, `matched` included, and "later" means a higher batch id. In step 4, nothing is put back into a row this batch created, which step 5 deletes; a row's old values go back in one statement (`transactions::set_columns`), its amount and splits together (`transactions::restore_splits`; an amount change with no splits change cannot go back alone and is `ledger.split_sum`); and where another batch changed the same field of the same row after this batch did (an earlier batch whose question was answered later, decision 32), the row keeps its value and that later change row takes this batch's old value, so that undoing both in the order step 2 allows puts back the state from before either. An unlinked row also gets `updated_at` set to the undo's time (decision 18). Step 5's one statement is `transactions::delete_batch_rows`. `removed` counts the deleted rows that a raw record of this batch created; `restored` counts the rows a value went back into and the rows unlinked (a `matched` row alone puts nothing back). After `undone_at` is set, `check_invariants` runs as after an import (not clean: `InvariantBroken`, and nothing changes). Task 2.9a's `resolve` now moves only the `matched` and `review` change rows of the row it deletes (decision 32).

  2026-12-17 (review of task 2.9b, note 0018): in step 3, `edited_since` also counts the batch's items answered `Merged`: such an answer deleted one of the batch's rows and changed a row outside it, so no row the batch created shows it, and the undo throws it away. New splits are a change too: `transactions::set_splits` now sets the row's `updated_at` (task 2.2), so a row re-split since its import counts. In step 4, a fingerprint goes back with its old ordinal unless another row of the account holds that pair since (the owner entered the purchase again, or a later file's row did not match it); then it takes the lowest ordinal free of that fingerprint (decision 14), so the unique index never refuses the undo. The ordinal only tells twins apart.

  2026-12-17 (re-check of tasks 2.8 to 2.9b, note 0018): in step 4, a raw record of another row read as the old pair also holds it (decision 36); a raw record of this batch does not, as step 5 deletes it. When a later batch made the hold (it created the holding row, its change row moved that row onto the pair last, or it owns the raw record), the undo is `UndoBlocked` naming the earliest such batch, as in step 2, and changes nothing; only a hold no later batch made (the owner entered the purchase again, or an earlier batch's row) gives the lowest ordinal free. This refusal is found while putting back, so it comes before step 3's question. And `updated_at` follows step 4's walk, but an old value goes over the row's value, or over a later change row's old value, only when that value is an instant at which this batch wrote the row's `updated_at`: its import's, or that of one of its items answered `Merged` into the row (task 2.10 adds its links' instants). A value written since by the owner (new splits) or a link stays, so undoing the row's own batch afterwards still asks.
- [x] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --test batches`
- [x] **Step 5: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Undo an import batch exactly"` (2026-12-17: `docs/decisions` added for note 0018)

### Task 2.10: Transfers and deferred-debit cards
Cross-currency pairs are added in task 2.11b, after the rate table exists.

**Files:**
- Create: `crates/core/src/ledger/transfer.rs`
- Modify: `crates/core/src/import/batch.rs` (call `detect` after step 6 of `import_file` with the rows the batch created or merged, fill `transfers_linked`, add its review items to `review`), `crates/core/src/ledger/review.rs` (`Linked`), `crates/core/src/ledger/mod.rs`, `crates/core/src/error.rs`, the layouts-and-wording note from 2.4
- Test: `crates/core/tests/transfers.rs`

**Interfaces:**
- Consumes: `transactions::insert`, `set_splits`, `system_category`, `account`, id types (2.2); `review::add`, `NewReviewItem`, `ReviewKind` (2.9a); `Settings::transfer_days` (2.8); `clean_description`, `fingerprint` (2.7); `days_between` (2.1).
- Produces:
```rust
pub struct TransferReport { pub linked: u32, pub review: u32 }      // also derives Default
pub const SETTLEMENT_PHRASES: [&str; 3] = ["DEBIT DIFFERE", "DÉBIT DIFFÉRÉ", "RELEVE CARTE"];   // under the comment "General knowledge of French card wording, not read from a source: see the decision note."
pub fn detect(tx: &rusqlite::Transaction<'_>, batch: Option<BatchId>, new_rows: &[TransactionId], settings: &Settings, at: &str) -> Result<TransferReport>;
pub fn link(tx: &rusqlite::Transaction<'_>, a: TransactionId, b: TransactionId, batch: Option<BatchId>, at: &str) -> Result<()>;
```
Error: `TransferNotAllowed` (`ledger.transfer_not_allowed`): same account, a row already linked, an amount of zero or two amounts of the same sign, or same-currency amounts that are not exact opposites.

- [ ] **Step 1: Write the failing tests.**
```rust
fn two_accounts() -> (tempfile::TempDir, VaultSession, AccountId, AccountId) { let (dir, s) = invented_vault(); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd); let b = open_account(s.conn(), "B", AccountType::Savings, Currency::Usd); (dir, s, a, b) }
fn run(s: &mut VaultSession, rows: &[TransactionId]) -> TransferReport { let tx = s.conn_mut().transaction().unwrap(); let r = detect(&tx, None, rows, &Settings::default(), &now_utc_text()).unwrap(); tx.commit().unwrap(); r }
fn partner(s: &VaultSession, t: TransactionId) -> Option<i64> { s.conn().query_row("SELECT transfer_partner_id FROM transactions WHERE id = ?1", [t.0], |r| r.get(0)).unwrap() }
fn category(s: &VaultSession, t: TransactionId) -> i64 { s.conn().query_row("SELECT min(category_id) FROM splits WHERE transaction_id = ?1", [t.0], |r| r.get(0)).unwrap() }
#[test] fn opposite_equal_rows_in_two_accounts_link_both_ways() {
    let (_dir, mut s, a, b) = two_accounts(); let out = posted(s.conn_mut(), a, ymd(2026, 9, 10), -50000, "TRANSFER TO SAVINGS");
    let late = posted(s.conn_mut(), b, ymd(2026, 9, 16), 50000, "SIX DAYS LATER"); let same = posted(s.conn_mut(), a, ymd(2026, 9, 11), 50000, "SAME ACCOUNT"); let off = posted(s.conn_mut(), b, ymd(2026, 9, 11), 50001, "ONE CENT OFF");
    assert_eq!(run(&mut s, &[out, late, same, off]), TransferReport::default());
    let into = posted(s.conn_mut(), b, ymd(2026, 9, 15), 50000, "TRANSFER IN"); assert_eq!(run(&mut s, &[into]), TransferReport { linked: 1, review: 0 });
    assert_eq!((partner(&s, out), partner(&s, into)), (Some(into.0), Some(out.0))); assert_eq!((category(&s, out), category(&s, into)), (2, 2)); assert!(check_invariants(s.conn()).unwrap().is_clean());
}
#[test] fn two_candidates_become_one_review_item_whichever_side_is_new() {
    for deposits_are_new in [false, true] {
        let (_dir, mut s, a, b) = two_accounts(); let out = posted(s.conn_mut(), a, ymd(2026, 9, 10), -50000, "OUT"); let first = posted(s.conn_mut(), b, ymd(2026, 9, 9), 50000, "FIRST"); let near = posted(s.conn_mut(), b, ymd(2026, 9, 10), 50000, "SECOND");   // either side may be the new one
        assert_eq!(run(&mut s, &if deposits_are_new { vec![first, near] } else { vec![out] }), TransferReport { linked: 0, review: 1 }); assert_eq!(partner(&s, out), None);
        let item = &open_items(s.conn()).unwrap()[0]; assert_eq!((item.kind, item.reason.as_str(), item.transaction, item.candidate), (ReviewKind::PossibleTransfer, "transfer.several_candidates", Some(out), Some(near)));
        resolve(s.conn_mut(), item.id, Resolution::Linked).unwrap(); assert_eq!(partner(&s, out), Some(near.0));
    }
}
fn card_setup() -> (tempfile::TempDir, VaultSession, AccountId, AccountId) {
    let (dir, s) = invented_vault(); let main = open_account(s.conn(), "Courant", AccountType::Checking, Currency::Eur); let bank = add_institution(s.conn(), "Card Bank", Country::Fr).unwrap();
    let card = add_account(s.conn(), &NewAccount { institution: bank, name: "Carte".into(), kind: AccountType::Card, currency: Currency::Eur, country: Country::Fr, number_last4: None, settled_by: Some(main) }).unwrap(); (dir, s, main, card)
}
#[test] fn settlement_links_when_the_card_holds_the_purchases() {
    let (_dir, mut s, main, card) = card_setup(); for (d, minor) in [(3, -1000), (20, -2000), (28, -700)] { posted(s.conn_mut(), card, ymd(2026, 9, d), minor, "ACHAT"); }
    let settlement = posted(s.conn_mut(), main, ymd(2026, 9, 30), -3000, "PRELEVEMENT CARTE DEBIT DIFFERE"); assert_eq!(run(&mut s, &[settlement]), TransferReport { linked: 1, review: 0 });
    let entry: (i64, i64, String, String, String, String) = s.conn().query_row("SELECT id, amount_minor, posted_date, transaction_date, source_kind, cleaned_description FROM transactions WHERE account_id = ?1 AND amount_minor > 0", [card.0], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).unwrap();
    assert_eq!((entry.1, entry.2.as_str(), entry.3.as_str(), entry.4.as_str(), entry.5.as_str()), (3000, "2026-09-30", "2026-09-20", "manual", "CARD SETTLEMENT"));
    assert_eq!(partner(&s, settlement), Some(entry.0)); assert_eq!(category(&s, settlement), 2); assert!(check_invariants(s.conn()).unwrap().is_clean());
}
#[test] fn second_settlement_links_too_and_a_third_can_be_linked_by_hand() {
    let (_dir, mut s, main, card) = card_setup(); for (m, d, minor) in [(9, 3, -1000), (9, 20, -2000), (9, 28, -700), (10, 15, -800)] { posted(s.conn_mut(), card, ymd(2026, m, d), minor, "ACHAT"); }
    let entry_date = |s: &VaultSession, settlement: TransactionId| -> String { s.conn().query_row("SELECT transaction_date FROM transactions WHERE id = (SELECT transfer_partner_id FROM transactions WHERE id = ?1)", [settlement.0], |r| r.get(0)).unwrap() };
    let first = posted(s.conn_mut(), main, ymd(2026, 9, 30), -3000, "PRELEVEMENT CARTE DEBIT DIFFERE"); assert_eq!(run(&mut s, &[first]), TransferReport { linked: 1, review: 0 });
    let second = posted(s.conn_mut(), main, ymd(2026, 10, 31), -1500, "PRELEVEMENT CARTE DEBIT DIFFERE"); assert_eq!(run(&mut s, &[second]), TransferReport { linked: 1, review: 0 });   // the first entry, which has a partner, is not a purchase
    assert_eq!((entry_date(&s, first), entry_date(&s, second)), ("2026-09-20".to_string(), "2026-10-15".to_string()));
    let third = posted(s.conn_mut(), main, ymd(2026, 11, 30), -999, "PRELEVEMENT CARTE DEBIT DIFFERE"); assert_eq!(run(&mut s, &[third]), TransferReport { linked: 0, review: 1 });
    resolve(s.conn_mut(), open_items(s.conn()).unwrap()[0].id, Resolution::Linked).unwrap(); assert_eq!((entry_date(&s, third), category(&s, third)), ("2026-11-30".to_string(), 2)); assert!(check_invariants(s.conn()).unwrap().is_clean());
}
#[test] fn settlement_without_purchases_stays_spending_until_they_arrive() {
    let (_dir, mut s, main, card) = card_setup(); let settlement = posted(s.conn_mut(), main, ymd(2026, 9, 30), -3000, "PRELEVEMENT CARTE DEBIT DIFFERE");
    assert_eq!(run(&mut s, &[settlement]), TransferReport { linked: 0, review: 1 }); assert_eq!(category(&s, settlement), 1);
    let item = &open_items(s.conn()).unwrap()[0]; assert_eq!((item.kind, item.reason.as_str(), item.transaction), (ReviewKind::CardSettlement, "settlement.no_purchases", Some(settlement)));
    let purchase = posted(s.conn_mut(), card, ymd(2026, 9, 12), -3000, "ACHAT");
    assert_eq!(run(&mut s, &[purchase]), TransferReport { linked: 1, review: 0 }); assert!(open_items(s.conn()).unwrap().is_empty()); assert_eq!(category(&s, settlement), 2);
}
#[test] fn settlement_in_unknown_wording_whose_total_matches_raises_a_question() {
    let (_dir, mut s, main, card) = card_setup(); for (d, minor) in [(3, -1000), (20, -2000)] { posted(s.conn_mut(), card, ymd(2026, 9, d), minor, "ACHAT"); }
    let odd = posted(s.conn_mut(), main, ymd(2026, 9, 30), -3000, "PRLV SEPA CARTE 0004"); assert_eq!(run(&mut s, &[odd]), TransferReport { linked: 0, review: 1 }); assert_eq!(category(&s, odd), 1);   // asked, never linked by itself
    let item = &open_items(s.conn()).unwrap()[0]; assert_eq!((item.kind, item.reason.as_str(), item.transaction), (ReviewKind::CardSettlement, "settlement.unrecognised_wording", Some(odd)));
    let lunch = posted(s.conn_mut(), main, ymd(2026, 9, 30), -2500, "DEJEUNER"); assert_eq!(run(&mut s, &[lunch]), TransferReport::default());   // no running total is 25.00
}
#[test] fn fixture_transfer_links_when_the_second_account_arrives() {
    let (_dir, mut s) = invented_vault(); let acc = fixture_accounts(s.conn());
    assert_eq!(import(s.conn_mut(), acc["us-checking"], &fixture("bank/us-checking-1.csv")).transfers_linked, 0); assert_eq!(import(s.conn_mut(), acc["us-ofx2-bank"], &fixture("bank/us-ofx2-bank-1.ofx")).transfers_linked, 1);
}
#[test] fn fixture_settlement_links_when_the_card_file_arrives_and_comes_apart_on_undo() {
    let (_dir, mut s) = invented_vault(); let acc = fixture_accounts(s.conn());
    let main = import(s.conn_mut(), acc["fr-checking"], &fixture("bank/fr-checking-1.csv")); assert_eq!((main.transfers_linked, main.review), (0, 1));
    let before = dump_without_batches(s.conn()); let card = import(s.conn_mut(), acc["fr-ofx-card"], &fixture("bank/fr-ofx-card-1.ofx")); assert_eq!(card.transfers_linked, 1); assert!(open_items(s.conn()).unwrap().is_empty());
    undo(s.conn_mut(), card.batch, false).unwrap(); assert_eq!(dump_without_batches(s.conn()), before);
}
#[test] fn card_file_first_then_main_links_and_undo_of_the_card_is_refused() {
    let (_dir, mut s) = invented_vault(); let acc = fixture_accounts(s.conn()); let before = dump_without_batches(s.conn());
    let card = import(s.conn_mut(), acc["fr-ofx-card"], &fixture("bank/fr-ofx-card-1.ofx")); let main = import(s.conn_mut(), acc["fr-checking"], &fixture("bank/fr-checking-1.csv")); assert_eq!((main.transfers_linked, main.review), (1, 0));
    assert_eq!(undo(s.conn_mut(), card.batch, false).unwrap_err().code(), "import.undo_blocked");   // the main batch summed the card's rows
    undo(s.conn_mut(), main.batch, false).unwrap(); undo(s.conn_mut(), card.batch, false).unwrap(); assert_eq!(dump_without_batches(s.conn()), before);
}
```
- [ ] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --test transfers` does not compile: `ledger::transfer` does not exist.
- [ ] **Step 3: Implement `link` and `detect` in `ledger/transfer.rs`.**
  - `link`: refuse with `TransferNotAllowed` as listed above. Set each row's `transfer_partner_id` to the other, replace each row's splits with one split of the full amount in the Transfer category, and set both rows' `updated_at` to `at`. When `batch` is given, for each of the two rows that this batch did not create, first write `import_changes` rows for `transfer_partner_id`, `splits` (the old splits as the JSON array described in 2.9b) and `updated_at`. On a row the batch created, a link made inside the import leaves `updated_at` equal to `created_at`; a link made later, by `resolve` or a manual entry, does not, so undoing that batch asks for `confirm_edited` (2.9b step 3). 2026-12-17 (re-check of 2.9b, note 0018): an undo puts back `updated_at` only over an instant at which the batch wrote it (`batch::instants_written`); a link written under a batch at an instant other than the import's (an answer `Linked`) adds that instant there.
  - `detect`, part 1, pairs: a row with a zero amount is never looked at and never a candidate. The candidates of a row are the rows in another, open account with no partner, the same currency, the exactly opposite amount and a posted date at most `transfer_days` away. For each row of `new_rows` without a partner: exactly one candidate, whose own only candidate is this row, links. Exactly one candidate that has other candidates itself: one `PossibleTransfer` item on that candidate row. More than one candidate: one `PossibleTransfer` item on this row. Such an item names the nearest of its row's candidates (nearest date, then lowest id), has reason `transfer.several_candidates`, and is not added while its row already has an open `PossibleTransfer` item. None does nothing.
  - `detect`, part 2, settlements (run after part 1, over every unlinked negative row whose account settles a card and whose cleaned description contains one of `SETTLEMENT_PHRASES`, new or already stored): for each card the account settles, take the card's posted rows with no transfer partner whose `posted_date` is after the cut-off (the `transaction_date` of the card's newest linked settlement entry; no cut-off if there is none) and not later than the settlement's `posted_date`, order them by date, and add them up day by day. If on exactly one card the running total at the end of some day equals the settlement amount: insert on that card a row of the opposite amount, posted on the settlement's date, `transaction_date` that day, source `manual`, `source_id` `settlement:<the settlement's id>` (the counter-entry's mark, which 2.2's invariant and 2.9b's undo read), status posted, description `Card settlement`, in this batch; `link` the two; when `batch` is given, write an `import_changes` row with field `matched` for every card row the total summed, so the card's batch cannot be undone while this one stands; and close any open `CardSettlement` item of the settlement with `linked` (writing an `import_changes` row with field `review` and the item id when `batch` is given). Otherwise, if the settlement has no `CardSettlement` item yet, add one with reason `settlement.no_purchases`; its category stays as it was.
  - `detect`, part 3, a check that needs no phrase (the phrases are unconfirmed), run after part 2: every unlinked negative row of an account that settles a card whose cleaned description holds none of the phrases, dated after that card's cut-off, whose amount equals the card's running total (as in part 2) at the end of a day not later than its own date, and which has no `CardSettlement` item yet, gets one with reason `settlement.unrecognised_wording`. It is never linked automatically.
  - `review::resolve` with `Linked`: on a `PossibleTransfer` item it calls `link(tx, transaction, candidate, item.batch, at)`, so that undoing the item's batch restores the other row exactly; on a `CardSettlement` item whose account settles exactly one card it inserts that card's counter-entry as part 2 does, in the item's batch, dated on the day the card's running total equals the settlement amount (with part 2's `matched` rows for the rows summed) or, when no day does, on the settlement's date, and links the two; on any other item, or an account settling several cards, it is `ResolutionNotAllowed`.
- [ ] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --test transfers && cargo test --locked -p croesus-core --test batches`
- [ ] **Step 5: Commit.** `git add crates/core docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Link transfers and deferred-debit card settlements"`

### Task 2.11a: Exchange rates
**Files:**
- Create: `crates/core/migrations/0004_fx.sql`, `crates/core/src/fx.rs`, `docs/decisions/<next free number>-central-bank-rate-file-unconfirmed.md`
- Modify: `crates/core/src/vault/db.rs` (append `Migration { number: 4, name: "fx", … }`; a dated line in the stage 2 library note), `crates/core/tests/vault_versions.rs` (`number_of_upgrade_files_is_pinned`: 4), `crates/core/src/lib.rs`, `crates/core/src/error.rs`
- Test: inline in `fx.rs`; `crates/core/tests/rates.rs`

**Interfaces:**
- Consumes: `Money`, `Currency`, `date_from_text`, `date_to_text`, `days_between` (2.1); `BatchId` (2.2); `fixtures/rates/ecb-history-invented.csv` (2.3).
- Produces:
```rust
pub const RATE_SCALE: i64 = 100_000_000;                                     // a rate is US dollars per one euro, times RATE_SCALE
pub enum RateSource { Transfer, Manual, EcbFile }                            // stored "transfer" | "manual" | "ecb_file"
pub struct Rate { pub date: time::Date, pub rate_e8: i64, pub source: RateSource }
pub fn parse_rate(text: &str) -> Result<i64>;                                // "1.0850" -> 108_500_000
pub fn implied_rate(eur_minor: i64, usd_minor: i64) -> Result<i64>;          // |usd| * RATE_SCALE / |eur|, half away from zero
pub fn set_manual(conn: &rusqlite::Connection, date: time::Date, rate_e8: i64) -> Result<()>;
pub fn add_from_transfer(tx: &rusqlite::Transaction<'_>, date: time::Date, rate_e8: i64, batch: Option<BatchId>, at: &str) -> Result<()>;
pub fn lookup(conn: &rusqlite::Connection, date: time::Date, max_age_days: u32) -> Result<Option<Rate>>;
pub fn convert(amount: Money, to: Currency, rate: &Rate) -> Result<Money>;   // for display only; never stored
pub fn read_ecb_history(bytes: &[u8]) -> Result<Vec<(time::Date, i64)>>;
pub fn import_ecb_history(conn: &mut rusqlite::Connection, bytes: &[u8]) -> Result<u32>;   // rows written
```
Errors: `RateInvalid` (`fx.rate_invalid`), `EcbLayout { line: u32 }` (`fx.ecb_layout`).

- [ ] **Step 1: Write the failing tests.**
```rust
// fx.rs
fn rate(text: &str) -> Rate { Rate { date: crate::time::ymd(2026, 9, 15).unwrap(), rate_e8: parse_rate(text).unwrap(), source: RateSource::Manual } }
fn eur(minor: i64) -> Money { Money { minor, currency: Currency::Eur } }
fn usd(minor: i64) -> Money { Money { minor, currency: Currency::Usd } }
#[test] fn rates_parse_exactly() {
    assert_eq!(parse_rate("1.0850").unwrap(), 108_500_000); assert_eq!(parse_rate("1").unwrap(), 100_000_000); assert_eq!(parse_rate("0.98765432").unwrap(), 98_765_432);
    for bad in ["1.123456789", "0", "-1.1", "1,08", "", "N/A"] { assert_eq!(parse_rate(bad).unwrap_err().code(), "fx.rate_invalid"); }
    assert_eq!(implied_rate(100000, -108500).unwrap(), 108_500_000); assert_eq!(implied_rate(0, 5).unwrap_err().code(), "fx.rate_invalid");
}
#[test] fn conversion_rounds_half_away_from_zero_in_128_bits() {
    assert_eq!(convert(eur(10000), Currency::Usd, &rate("1.0850")).unwrap(), usd(10850)); assert_eq!(convert(usd(10850), Currency::Eur, &rate("1.0850")).unwrap(), eur(10000));
    assert_eq!(convert(eur(50), Currency::Usd, &rate("1.05")).unwrap(), usd(53)); assert_eq!(convert(eur(-50), Currency::Usd, &rate("1.05")).unwrap(), usd(-53));
    assert_eq!(convert(usd(5), Currency::Eur, &rate("2")).unwrap(), eur(3)); assert_eq!(convert(usd(-5), Currency::Eur, &rate("2")).unwrap(), eur(-3)); assert_eq!(convert(usd(100), Currency::Eur, &rate("1.0850")).unwrap(), eur(92));
    assert_eq!(convert(usd(7), Currency::Usd, &rate("2")).unwrap(), usd(7)); assert_eq!(convert(eur(i64::MAX), Currency::Usd, &rate("2")).unwrap_err().code(), "money.overflow");
}
// tests/rates.rs
fn on(s: &VaultSession, m: u8, d: u8) -> Option<(time::Date, i64)> { lookup(s.conn(), ymd(2026, m, d), 7).unwrap().map(|r| (r.date, r.rate_e8)) }
#[test] fn lookup_takes_the_date_then_the_nearest_within_seven_days_earlier_first() {
    let (_dir, s) = invented_vault(); set_manual(s.conn(), ymd(2026, 9, 1), 108_000_000).unwrap(); set_manual(s.conn(), ymd(2026, 9, 15), 110_000_000).unwrap();
    assert_eq!(on(&s, 9, 1), Some((ymd(2026, 9, 1), 108_000_000))); assert_eq!(on(&s, 9, 8), Some((ymd(2026, 9, 1), 108_000_000)));   // seven days either way: the earlier wins
    assert_eq!(on(&s, 9, 9), Some((ymd(2026, 9, 15), 110_000_000))); assert_eq!(on(&s, 8, 25), Some((ymd(2026, 9, 1), 108_000_000)));
    assert_eq!(on(&s, 9, 23), None); assert_eq!(on(&s, 8, 24), None);
}
#[test] fn central_bank_file_reads_the_usd_column_skips_gaps_and_ranks_between_manual_and_transfer() {
    let (_dir, mut s) = invented_vault(); let day = ymd(2026, 9, 15); let bytes = fixture("rates/ecb-history-invented.csv");
    { let tx = s.conn_mut().transaction().unwrap(); add_from_transfer(&tx, day, 109_000_000, None, &now_utc_text()).unwrap(); tx.commit().unwrap(); }
    assert_eq!(import_ecb_history(s.conn_mut(), &bytes).unwrap(), 35);   // 36 weekdays from 2026-09-01 to 2026-10-20, less the N/A day
    assert_eq!(count(s.conn(), "SELECT count(*) FROM exchange_rates WHERE rate_date = '2026-09-22'"), 0);
    import_ecb_history(s.conn_mut(), &bytes).unwrap(); assert_eq!(count(s.conn(), "SELECT count(*) FROM exchange_rates WHERE source = 'ecb_file' AND base = 'EUR' AND quote = 'USD'"), 35);
    assert_eq!(lookup(s.conn(), day, 7).unwrap().unwrap(), Rate { date: day, rate_e8: 108_500_000, source: RateSource::EcbFile });
    set_manual(s.conn(), day, 107_000_000).unwrap(); set_manual(s.conn(), day, 107_500_000).unwrap(); assert_eq!(lookup(s.conn(), day, 7).unwrap().unwrap().rate_e8, 107_500_000);
    assert_eq!(read_ecb_history(b"Date,JPY,\n2026-09-15,161.20,\n").unwrap_err().code(), "fx.ecb_layout"); assert_eq!(read_ecb_history(b"Date,USD,\n15/09/2026,1.0850,\n").unwrap_err().code(), "fx.ecb_layout");
}
```
- [ ] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --lib -- fx:: && cargo test --locked -p croesus-core --test rates` does not compile: `fx` does not exist.
- [ ] **Step 3: Write `crates/core/migrations/0004_fx.sql` exactly as below, register it after `0003` and raise `number_of_upgrade_files_is_pinned` to 4.**
```sql
CREATE TABLE exchange_rates (
  id INTEGER PRIMARY KEY, rate_date TEXT NOT NULL,
  base TEXT NOT NULL CHECK (base = 'EUR'), quote TEXT NOT NULL CHECK (quote = 'USD'),
  rate_e8 INTEGER NOT NULL CHECK (rate_e8 > 0),                          -- US dollars per euro, times 100,000,000
  source TEXT NOT NULL CHECK (source IN ('transfer','manual','ecb_file')),
  import_batch_id INTEGER REFERENCES import_batches(id), created_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX exchange_rates_one_per_day ON exchange_rates (rate_date, source) WHERE source <> 'transfer';
CREATE INDEX exchange_rates_by_date ON exchange_rates (rate_date);
```
- [ ] **Step 4: Implement the `fx.rs` signatures.** `parse_rate`: digits, optionally a `.` and up to eight digits, built as an integer with no floating point; zero, a sign, a comma or more digits is `RateInvalid`. `lookup`: among dates at most `max_age_days` from `date`, the smallest distance wins and the earlier date wins a tie; on one date the order is manual, then `ecb_file`, then `transfer` (lowest id). `convert`: euro to dollar is `minor * rate_e8 / RATE_SCALE`, dollar to euro is `minor * RATE_SCALE / rate_e8`, in `i128`, rounded half away from zero; a result outside `i64` is `AmountOverflow`. `set_manual` and `import_ecb_history` replace an existing row of the same date and source. `read_ecb_history` (begin the function with the comment `// Layout from general knowledge, unconfirmed: see the decision note.`): a CSV whose first line holds `Date` and one column per currency; take the `USD` column (none: `EcbLayout { line: 1 }`); each later non-blank line gives a `YYYY-MM-DD` date and a rate, `N/A` or an empty cell is skipped, anything else is `EcbLayout` with its line number.
- [ ] **Step 5: Confirm the real layout, or record that it is unconfirmed.** Ask the owner once, in plain words, for one of two things: to allow `www.ecb.europa.eu` on the build machine so you can look at the bank's "euro foreign exchange reference rates" history file, or to download that file themselves and tell you its first three lines. Either way never commit the real file; compare it with the invented one, correct `read_ecb_history` and the generator if they differ, and write the result in the decision note. With no answer, the note says "built from an invented sample; unconfirmed" and stage 4 task 4.8 repeats the check.
- [ ] **Step 6: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- fx:: && cargo test --locked -p croesus-core --test rates`
- [ ] **Step 7: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add exchange-rate table, lookup and display conversion"`

### Task 2.11b: Cross-currency transfers and rates from them
**Files:**
- Modify: `crates/core/src/ledger/transfer.rs`, `crates/core/src/ledger/review.rs`, `crates/core/src/import/batch.rs` (undo deletes the batch's rate rows)
- Test: `crates/core/tests/transfers.rs`

**Interfaces:**
- Consumes: `fx::lookup`, `fx::implied_rate`, `fx::add_from_transfer`, `fx::set_manual`, `fx::import_ecb_history` (2.11a); `detect`, `link` (2.10); `Settings::rate_max_age_days`, `transfer_rate_tolerance_percent`, `transfer_review_tolerance_percent`, `transfer_rate_band_e8` (2.8).
- Produces: no new signatures. `detect` and `link` now handle a pair in two currencies; `link` no longer refuses different currencies.

- [ ] **Step 1: Write the failing tests.**
```rust
fn two_currencies() -> (tempfile::TempDir, VaultSession, AccountId, AccountId) { let (dir, s) = invented_vault(); let us = open_account(s.conn(), "US", AccountType::Checking, Currency::Usd); let fr = open_account(s.conn(), "FR", AccountType::Checking, Currency::Eur); (dir, s, us, fr) }
fn transfer_rates(s: &VaultSession) -> Vec<(String, i64)> { let mut q = s.conn().prepare("SELECT rate_date, rate_e8 FROM exchange_rates WHERE source = 'transfer'").unwrap(); q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect() }
#[test] fn cross_currency_pair_links_and_adds_a_transfer_rate() {
    let (_dir, mut s, us, fr) = two_currencies(); set_manual(s.conn(), ymd(2026, 9, 14), 108_000_000).unwrap();
    let out = posted(s.conn_mut(), us, ymd(2026, 9, 15), -108500, "WIRE TO FR"); let into = posted(s.conn_mut(), fr, ymd(2026, 9, 17), 100000, "VIREMENT RECU");
    assert_eq!(run(&mut s, &[into]), TransferReport { linked: 1, review: 0 }); assert_eq!(partner(&s, out), Some(into.0)); assert_eq!(transfer_rates(&s), [("2026-09-15".to_string(), 108_500_000)]);
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions WHERE amount_minor IN (-108500, 100000)"), 2);   // stored amounts are never converted
}
#[test] fn implied_rate_within_three_percent_links_up_to_ten_asks_and_beyond_is_nothing() {
    let (_dir, mut s, us, fr) = two_currencies(); set_manual(s.conn(), ymd(2026, 9, 15), 108_500_000).unwrap();
    let into = posted(s.conn_mut(), fr, ymd(2026, 9, 17), 100000, "VIREMENT RECU"); let wide = posted(s.conn_mut(), us, ymd(2026, 9, 14), -121520, "12 PERCENT OFF");
    assert_eq!(run(&mut s, &[wide, into]), TransferReport::default()); assert!(open_items(s.conn()).unwrap().is_empty());
    let far = posted(s.conn_mut(), us, ymd(2026, 9, 15), -111800, "3.04 PERCENT OFF"); assert_eq!(run(&mut s, &[far]), TransferReport { linked: 0, review: 1 });
    let item = &open_items(s.conn()).unwrap()[0]; assert_eq!((item.reason.as_str(), item.transaction, item.candidate), ("transfer.rate_off", Some(far), Some(into)));
    let near = posted(s.conn_mut(), us, ymd(2026, 9, 16), -111700, "2.95 PERCENT OFF"); assert_eq!(run(&mut s, &[near]), TransferReport { linked: 1, review: 0 }); assert_eq!(partner(&s, near), Some(into.0));
}
#[test] fn with_no_stored_rate_a_plausible_pair_is_a_review_item_and_an_implausible_one_is_nothing() {
    let (_dir, mut s, us, fr) = two_currencies(); let into = posted(s.conn_mut(), fr, ymd(2026, 9, 17), 100000, "VIREMENT RECU");
    let coffee = posted(s.conn_mut(), us, ymd(2026, 9, 16), -450, "COFFEE"); assert_eq!(run(&mut s, &[coffee]), TransferReport::default());
    let out = posted(s.conn_mut(), us, ymd(2026, 9, 15), -108500, "WIRE TO FR"); assert_eq!(run(&mut s, &[out]), TransferReport { linked: 0, review: 1 });
    let item = &open_items(s.conn()).unwrap()[0]; assert_eq!((item.kind, item.reason.as_str(), item.candidate), (ReviewKind::PossibleTransfer, "transfer.no_rate", Some(into)));
    resolve(s.conn_mut(), item.id, Resolution::Linked).unwrap(); assert_eq!(partner(&s, out), Some(into.0)); assert_eq!(transfer_rates(&s), [("2026-09-15".to_string(), 108_500_000)]);
}
#[test] fn zero_amount_rows_never_link_or_fail_an_import() {   // implied_rate(0, …) is never called
    let (_dir, mut s, us, fr) = two_currencies(); let other = open_account(s.conn(), "US2", AccountType::Savings, Currency::Usd);
    let zeros: Vec<TransactionId> = [(us, "FEE WAIVED"), (other, "NOTHING"), (fr, "RIEN")].into_iter().map(|(a, text)| posted(s.conn_mut(), a, ymd(2026, 9, 15), 0, text)).collect();
    assert_eq!(run(&mut s, &zeros), TransferReport::default()); assert!(open_items(s.conn()).unwrap().is_empty());
}
#[test] fn link_refuses_two_outflows_in_two_currencies() {
    let (_dir, mut s, us, fr) = two_currencies(); let (a, b) = (posted(s.conn_mut(), us, ymd(2026, 9, 15), -108500, "WIRE"), posted(s.conn_mut(), fr, ymd(2026, 9, 15), -100000, "VIREMENT"));
    let tx = s.conn_mut().transaction().unwrap(); assert_eq!(link(&tx, a, b, None, &now_utc_text()).unwrap_err().code(), "ledger.transfer_not_allowed");
}
#[test] fn fixture_cross_currency_transfer_links_and_undo_removes_its_rate() {
    let (_dir, mut s) = invented_vault(); let acc = fixture_accounts(s.conn()); import(s.conn_mut(), acc["us-checking"], &fixture("bank/us-checking-1.csv")); let before = dump_without_batches(s.conn());
    let fr = import(s.conn_mut(), acc["fr-checking"], &fixture("bank/fr-checking-1.csv")); assert_eq!(fr.transfers_linked, 0);   // no rate yet: a question, linked by hand
    let item = open_items(s.conn()).unwrap().into_iter().find(|i| i.reason == "transfer.no_rate").unwrap(); resolve(s.conn_mut(), item.id, Resolution::Linked).unwrap(); assert_eq!(transfer_rates(&s).len(), 1);
    assert_eq!(undo(s.conn_mut(), fr.batch, false).unwrap_err().code(), "import.undo_needs_confirmation");   // the hand link changed the batch's own row: an owner's answer the undo throws away
    assert_eq!(undo(s.conn_mut(), fr.batch, true).unwrap().edited_since, 1); assert_eq!(dump_without_batches(s.conn()), before);   // the link belongs to the item's batch, its rate too
    import_ecb_history(s.conn_mut(), &fixture("rates/ecb-history-invented.csv")).unwrap(); let before = dump_without_batches(s.conn());
    let fr = import(s.conn_mut(), acc["fr-checking"], &fixture("bank/fr-checking-1.csv")); assert_eq!(fr.transfers_linked, 1); assert_eq!(transfer_rates(&s), [("2026-09-15".to_string(), 108_500_000)]);
    undo(s.conn_mut(), fr.batch, false).unwrap(); assert_eq!(dump_without_batches(s.conn()), before);
}
```
- [ ] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --test transfers cross` fails: the first test reports `linked: 0`. (The two tests on zero amounts and two outflows already pass, because 2.10 refuses two currencies; they guard step 3.)
- [ ] **Step 3: Extend `detect` and `link`.** In part 1 of `detect`, a row's candidates now also include rows in the other currency with the opposite sign and a posted date at most `transfer_days` away, judged like this: compute `implied_rate` from the euro and dollar amounts, and `lookup` the rate for the negative row's date with `rate_max_age_days`. A stored rate exists: the row is a candidate only when `|implied - stored| * 100 <= stored * transfer_rate_tolerance_percent`; otherwise, when `|implied - stored| * 100 <= stored * transfer_review_tolerance_percent`, one `PossibleTransfer` item with reason `transfer.rate_off` is added for the pair (on the negative row, the other as candidate; not while that row has an open `PossibleTransfer` item), and beyond that nothing is recorded. No stored rate: the row is never linked automatically; if `implied` lies inside `transfer_rate_band_e8` and the new row has no other candidate, add one `PossibleTransfer` item with reason `transfer.no_rate` (nearest date, then lowest id). The band is a plausibility check for raising a question; it is never used as a rate. `link` on two currencies skips the opposite-amount check, never the rule of two non-zero amounts of opposite sign, and calls `add_from_transfer(tx, date of the negative row, implied, batch, at)`; a link made by `resolve` passes the item's batch (2.10), so its rate goes with that batch. `undo` step 5 deletes `exchange_rates` rows of the batch.
- [ ] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --test transfers && cargo test --locked -p croesus-core --test batches`
- [ ] **Step 5: Commit.** `git add crates/core docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Link cross-currency transfers and record their rates"`

### Task 2.12: Manual entry
**Files:**
- Create: `crates/core/src/ledger/manual.rs`
- Modify: `crates/core/src/ledger/mod.rs`, `crates/core/src/error.rs`
- Test: `crates/core/tests/ledger.rs`

**Interfaces:**
- Consumes: `clean_description`, `fingerprint` (2.7); `decide`, `Incoming`, `Stored`, `Decision` (2.8); `transactions::insert`, `set_splits`, `NewSplit` (2.2); `review::add` (2.9a); `transfer::detect` (2.10); in the tests `import_file`, `fixture_accounts` (2.9a) and `undo` (2.9b).
- Produces:
```rust
pub struct ManualEntry { pub account: AccountId, pub posted_date: time::Date, pub amount_minor: i64, pub description: String, pub status: Status, pub splits: Vec<NewSplit> }   // empty splits: one Uncategorised split
pub struct Added { pub id: TransactionId, pub review: Option<ReviewId> }
pub fn add(conn: &mut rusqlite::Connection, entry: &ManualEntry, settings: &Settings) -> Result<Added>;
pub struct Edit { pub posted_date: Option<time::Date>, pub amount_minor: Option<i64>, pub status: Option<Status>, pub splits: Option<Vec<NewSplit>> }   // also derives Default
pub fn edit(conn: &mut rusqlite::Connection, id: TransactionId, edit: &Edit) -> Result<()>;
```
Error: `NotEditable` (`ledger.not_editable`).

- [ ] **Step 1: Write the failing tests.**
```rust
fn entry(account: AccountId, d: u8, minor: i64, text: &str) -> ManualEntry { ManualEntry { account, posted_date: ymd(2026, 9, d), amount_minor: minor, description: text.into(), status: Status::Posted, splits: vec![] } }
fn field(s: &VaultSession, t: TransactionId, column: &str) -> String { s.conn().query_row(&format!("SELECT CAST({column} AS TEXT) FROM transactions WHERE id = ?1"), [t.0], |r| r.get(0)).unwrap() }
const ONE_ROW: &[u8] = b"Date,Description,Amount,Balance\n09/03/2026,BRASSFERN COFFEE CO,-4.50,100.00\n";
#[test] fn manual_entry_is_normalised_and_a_later_file_row_finds_it() {
    let (_dir, mut s) = invented_vault(); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd);
    let added = add(s.conn_mut(), &entry(a, 2, -450, " Brassfern  coffee "), &Settings::default()).unwrap(); assert_eq!(added.review, None);
    assert_eq!((field(&s, added.id, "original_description"), field(&s, added.id, "cleaned_description"), field(&s, added.id, "source_kind")), (" Brassfern  coffee ".into(), "BRASSFERN COFFEE".into(), "manual".into()));
    let report = import(s.conn_mut(), a, ONE_ROW); assert_eq!((report.created, report.merged), (0, 1)); assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 1);
    assert_eq!((field(&s, added.id, "source_kind"), field(&s, added.id, "posted_date"), field(&s, added.id, "original_description")), ("file".into(), "2026-09-03".into(), " Brassfern  coffee ".into()));
}
#[test] fn manual_copy_of_a_stored_row_is_added_with_a_question() {
    let (_dir, mut s) = invented_vault(); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd); import(s.conn_mut(), a, ONE_ROW);
    let added = add(s.conn_mut(), &entry(a, 3, -450, "Brassfern Coffee Co"), &Settings::default()).unwrap(); assert!(added.review.is_some());
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 2); assert_eq!(field(&s, added.id, "fingerprint_ordinal"), "1"); assert_eq!(open_items(s.conn()).unwrap()[0].kind, ReviewKind::PossibleDuplicate);
}
#[test] fn edit_changes_date_amount_and_splits_together_and_a_bank_row_only_its_splits() {
    let (_dir, mut s) = invented_vault(); let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd); import(s.conn_mut(), a, ONE_ROW);
    let t = add(s.conn_mut(), &entry(a, 12, -450, "Lunch"), &Settings::default()).unwrap().id; let old = field(&s, t, "fingerprint");
    edit(s.conn_mut(), t, &Edit { posted_date: Some(ymd(2026, 9, 15)), amount_minor: Some(-500), ..Edit::default() }).unwrap();
    assert_eq!((field(&s, t, "posted_date"), field(&s, t, "amount_minor")), ("2026-09-15".into(), "-500".into())); assert_ne!(field(&s, t, "fingerprint"), old); assert_ne!(field(&s, t, "updated_at"), field(&s, t, "created_at"));
    edit(s.conn_mut(), t, &Edit { splits: Some(vec![split(-300), split(-200)]), ..Edit::default() }).unwrap();
    assert_eq!(edit(s.conn_mut(), t, &Edit { amount_minor: Some(-600), ..Edit::default() }).unwrap_err().code(), "ledger.split_sum");   // two splits: say how the new amount divides
    assert_eq!(edit(s.conn_mut(), TransactionId(1), &Edit { amount_minor: Some(-500), ..Edit::default() }).unwrap_err().code(), "ledger.not_editable");
    edit(s.conn_mut(), TransactionId(1), &Edit { splits: Some(vec![split(-400), split(-50)]), ..Edit::default() }).unwrap(); assert!(check_invariants(s.conn()).unwrap().is_clean());
    assert_eq!(undo(s.conn_mut(), BatchId(1), false).unwrap_err().code(), "import.undo_needs_confirmation");   // a splits-only edit of a bank row counts as an edit (2026-12-17, note 0018)
    let b = open_account(s.conn(), "B", AccountType::Savings, Currency::Usd); let out = add(s.conn_mut(), &entry(a, 20, -700, "TO SAVINGS"), &Settings::default()).unwrap().id; add(s.conn_mut(), &entry(b, 20, 700, "FROM CHECKING"), &Settings::default()).unwrap();
    assert_eq!(edit(s.conn_mut(), out, &Edit { splits: Some(vec![split(-700)]), ..Edit::default() }).unwrap_err().code(), "ledger.not_editable");   // linked by the second add: no field may change
}
#[test] fn undo_of_main_after_a_manual_purchase_completed_the_settlement_leaves_no_counter_entry() {
    let (_dir, mut s) = invented_vault(); let acc = fixture_accounts(s.conn()); let main = import(s.conn_mut(), acc["fr-checking"], &fixture("bank/fr-checking-1.csv"));
    let owed: i64 = s.conn().query_row("SELECT amount_minor FROM transactions WHERE cleaned_description LIKE '%DEBIT DIFFERE%'", [], |r| r.get(0)).unwrap();
    add(s.conn_mut(), &entry(acc["fr-ofx-card"], 12, owed, "Achat"), &Settings::default()).unwrap(); assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions WHERE source_id LIKE 'settlement:%' AND transfer_partner_id IS NOT NULL"), 1);
    assert_eq!(undo(s.conn_mut(), main.batch, true).unwrap().edited_since, 1);   // the settlement was linked after its import
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 1); assert!(check_invariants(s.conn()).unwrap().is_clean());   // only the manual purchase is left: no counter-entry turned into income
}
```
- [ ] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --test ledger manual` does not compile: `ledger::manual` does not exist.
- [ ] **Step 3: Implement `add` and `edit` in `ledger/manual.rs`,** each in one database transaction. `add`: clean, fingerprint, lowest free ordinal; run `decide` with this one row against the account's stored rows in the loose window (`stable_ids` false, every stored row counted as not `same_source`; 2026-12-17, note 0016: each with its `source_kind` and `aliases` as task 2.9a loads them); always insert the row; if the decision was a merge or a review, add a `PossibleDuplicate` item naming that stored row; then `transfer::detect(&tx, None, &[id], settings, at)`. `edit`: a row with a transfer partner is `NotEditable` whatever the field; a row whose `source_kind` is not `manual` accepts only `splits`, otherwise `NotEditable`; a manual row may change date, amount and status, after which its fingerprint and ordinal are recomputed; a new amount without new splits moves a single split to the new amount and is `SplitSum` when there are several; `updated_at` is set to now.
- [ ] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --test ledger`
- [ ] **Step 5: Commit.** `git add crates/core docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add manual entry through the import pipeline"`

### Task 2.13: Export
**Files:**
- Create: `crates/core/src/export/mod.rs`, `crates/core/src/export/csv.rs`, `crates/core/src/export/beancount.rs`, `crates/core/src/export/bundle.rs`, `docs/decisions/<next free number>-beancount-layout-checked.md`
- Modify: `crates/core/src/lib.rs`, `crates/core/src/log.rs`, `justfile`, `docs/plan.md` (section 5.2: add the `bean-check` line; section 5.4: add `Passphrase::check_strength`, `VaultSession::reauth_at` and the crate-internal `Passphrase::expose` and `Reauth::check`, which this task consumes and 5.4 does not list)
- Test: inline in `beancount.rs`; `crates/core/tests/export.rs`

**Interfaces:**
- Consumes, from stage 1 as built: `Reauth` (not `Clone`; made only by `VaultSession::reauth_at(&Passphrase, OffsetDateTime) -> Result<Reauth>`) and the crate-internal `Reauth::check(&self, session: &VaultSession, now: OffsetDateTime) -> Result<()>`, which is `vault.reauth_expired` unless the proof is for this session's vault and 0 to `REAUTH_FRESH_SECONDS` (120) seconds old; `Passphrase::new(&str)`, `Passphrase::check_strength(&self) -> Result<()>` (`vault.passphrase_too_weak`), the crate-internal `Passphrase::expose(&self) -> &[u8]`; `VaultSession::conn()`; `Error::Io { op, kind }`. `age` =0.13.0: `age::Encryptor::with_user_passphrase(age::secrecy::SecretString)`, `wrap_output(W) -> io::Result<StreamWriter<W>>`, `StreamWriter::finish() -> io::Result<W>`. From this stage: `decimal_text`, `date_to_text` (2.1); `AccountType`, `Country` (2.2); `tar`.
- Produces:
```rust
// export/mod.rs
pub struct PlainExportAcknowledged(());
impl PlainExportAcknowledged { pub fn i_understand_the_file_is_not_encrypted() -> Self; }
pub fn file_name(date: time::Date, encrypted: bool) -> String;   // "croesus-export-20261211.tar.age" | "croesus-export-20261211.tar"
pub fn export_encrypted<W: std::io::Write>(session: &VaultSession, reauth: &Reauth, export_passphrase: &Passphrase, now: OffsetDateTime, out: W) -> Result<()>;
pub fn export_plain<W: std::io::Write>(session: &VaultSession, reauth: &Reauth, acknowledged: PlainExportAcknowledged, now: OffsetDateTime, out: W) -> Result<()>;   // both: reauth.check(session, now)? before anything else
// export/csv.rs
pub fn tables(conn: &rusqlite::Connection) -> Result<Vec<(&'static str, Vec<u8>)>>;   // seven files, in the order listed below
// export/beancount.rs
pub fn component(text: &str) -> String;
pub fn account_name(kind: AccountType, country: Country, institution: &str, account: &str) -> String;
pub fn journal(conn: &rusqlite::Connection) -> Result<String>;
// export/bundle.rs
pub const README: &str;
pub fn write_tar<W: std::io::Write>(folder: &str, files: &[(&str, Vec<u8>)], out: W) -> Result<W>;
```
Log codes: `LogCode::ExportEncrypted` (`as_str()` `export.encrypted`), `LogCode::ExportPlain` (`export.plain`).

- [ ] **Step 1: Write the failing tests.**
```rust
// beancount.rs
#[test] fn names_use_only_what_beancount_allows() {
    assert_eq!(account_name(AccountType::Checking, Country::Fr, "Crédit du Val-Hérisson", "Compte joint n°2"), "Assets:FR:CreditDuValHerisson:CompteJointN2");
    assert_eq!(account_name(AccountType::Card, Country::Us, "Brindlecross Bank & Trust", "store card"), "Liabilities:US:BrindlecrossBankTrust:StoreCard");
    assert_eq!(component("œuvre d'été"), "OeuvreDEte"); assert_eq!(component("***"), "X"); assert_eq!(component("1st bank"), "1stBank");
}
// tests/export.rs
const NAMES: [&str; 9] = ["README.txt", "institutions.csv", "accounts.csv", "categories.csv", "transactions.csv", "splits.csv", "exchange_rates.csv", "import_batches.csv", "journal.beancount"];
fn t() -> OffsetDateTime { OffsetDateTime::from_unix_timestamp(1_796_979_600).unwrap() }   // 2026-12-11T09:00:00Z
fn full_vault() -> (tempfile::TempDir, VaultSession, Reauth);     // write here: invented_vault, the rate file, every "files"[0] of expected.json in order, then s.reauth_at(&Passphrase::new(P1), t())
fn entries(tar_bytes: &[u8]) -> Vec<(String, Vec<u8>)>;           // write here: tar::Archive over the bytes -> (path, content)
fn minor(decimal: &str) -> i64 { decimal.replace('.', "").parse().unwrap() }
fn ack() -> PlainExportAcknowledged { PlainExportAcknowledged::i_understand_the_file_is_not_encrypted() }
fn plain(s: &VaultSession, reauth: &Reauth) -> Vec<u8> { let mut out = vec![]; export_plain(s, reauth, ack(), t(), &mut out).unwrap(); out }
#[test] fn encrypted_bundle_needs_a_fresh_proof_opens_with_its_own_passphrase_and_holds_nine_files() {
    let (_dir, s, reauth) = full_vault(); let mut out = vec![]; let words = "orbit velvet thimble quartz lantern copper";
    assert_eq!(export_encrypted(&s, &reauth, &Passphrase::new(words), t() + time::Duration::seconds(121), &mut out).unwrap_err().code(), "vault.reauth_expired");
    let (_other_dir, other) = invented_vault(); let foreign = other.reauth_at(&Passphrase::new(P1), t()).unwrap();
    assert_eq!(export_plain(&s, &foreign, ack(), t(), &mut out).unwrap_err().code(), "vault.reauth_expired");   // a proof for another vault
    assert_eq!(export_encrypted(&s, &reauth, &Passphrase::new("password1"), t(), &mut out).unwrap_err().code(), "vault.passphrase_too_weak"); assert!(out.is_empty());   // nothing written before the checks pass
    export_encrypted(&s, &reauth, &Passphrase::new(words), t(), &mut out).unwrap();
    assert!(out.starts_with(b"age-encryption.org/v1")); assert!(!out.windows(7).any(|w| w == b"CANARY-"));
    let identity = age::scrypt::Identity::new(age::secrecy::SecretString::from(words.to_owned()));
    let mut tar_bytes = vec![]; std::io::Read::read_to_end(&mut age::Decryptor::new(&out[..]).unwrap().decrypt(std::iter::once(&identity as &dyn age::Identity)).unwrap(), &mut tar_bytes).unwrap();
    assert_eq!(entries(&tar_bytes).iter().map(|(path, _)| path.clone()).collect::<Vec<_>>(), NAMES.map(|n| format!("croesus-export-20261211/{n}")));
    assert_eq!(file_name(ymd(2026, 12, 11), true), "croesus-export-20261211.tar.age"); assert_eq!(file_name(ymd(2026, 12, 11), false), "croesus-export-20261211.tar");
}
#[test] fn plain_bundle_is_the_same_bytes_twice_and_leaves_out_secrets_raw_records_and_the_log() {
    let (_dir, s, reauth) = full_vault(); let first = plain(&s, &reauth); assert_eq!(first, plain(&s, &reauth));
    let raw: String = s.conn().query_row("SELECT fields FROM raw_records ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap(); assert!(!first.windows(raw.len()).any(|w| w == raw.as_bytes()));
    assert_eq!(entries(&first).iter().map(|(path, _)| path.clone()).collect::<Vec<_>>(), NAMES.map(|n| format!("croesus-export-20261211/{n}"))); assert!(!first.windows(16).any(|w| w == b"import.committed"));
    let secrets: Vec<Vec<u8>> = s.conn().prepare("SELECT value FROM secrets").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert!(!secrets.is_empty()); for secret in &secrets { assert!(!first.windows(secret.len()).any(|w| w == secret.as_slice())); }
    let text = |name: &str| String::from_utf8(entries(&first).into_iter().find(|(p, _)| p.ends_with(name)).unwrap().1).unwrap(); assert!(text("README.txt").contains("age --decrypt"));
    assert!(text("transactions.csv").starts_with("id,account_id,posted_date,transaction_date,amount,currency,original_description,cleaned_description,status,source_kind,source_id,import_batch_id,transfer_partner_id\n"));
    assert_eq!(text("transactions.csv").lines().count() as i64 - 1, count(s.conn(), "SELECT count(*) FROM transactions"));
}
#[test] fn every_journal_entry_balances_per_currency() {
    let (_dir, s, _reauth) = full_vault(); let text = journal(s.conn()).unwrap(); let mut entries_seen = 0;
    for block in text.split("\n\n").filter(|b| b.as_bytes().get(11).is_some_and(|c| *c == b'*' || *c == b'!')) {
        let mut sums = std::collections::BTreeMap::<String, i64>::new();
        for posting in block.lines().skip(1) { let w: Vec<&str> = posting.split_whitespace().collect(); let units = minor(w[1]);
            if w.len() == 6 { assert_eq!(w[3], "@@"); *sums.entry(w[5].into()).or_default() += units.signum() * minor(w[4]); } else { assert_eq!(w.len(), 3); *sums.entry(w[2].into()).or_default() += units; } }
        assert!(sums.values().all(|v| *v == 0), "{block}"); entries_seen += 1;
    }
    let pairs = count(s.conn(), "SELECT count(*) FROM transactions WHERE transfer_partner_id IS NOT NULL") / 2;
    assert_eq!(entries_seen, count(s.conn(), "SELECT count(*) FROM transactions") - pairs); assert_eq!(text.matches(" @@ ").count(), 1);   // a pair is one entry; one pair crosses currencies
}
#[test] #[ignore] fn writes_a_journal_for_bean_check() { let (_dir, s, _reauth) = full_vault(); std::fs::write(std::env::var("CROESUS_JOURNAL_OUT").unwrap(), journal(s.conn()).unwrap()).unwrap(); }
```
- [ ] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --lib -- export:: && cargo test --locked -p croesus-core --test export` does not compile: `export` does not exist.
- [ ] **Step 3: Implement the export.**
  - `tables` (written with `csv::WriterBuilder::new().from_writer`; dates as stored, amounts through `decimal_text`, NULL as an empty cell, rows by id): `institutions.csv` `id,name,country`; `accounts.csv` `id,institution_id,name,type,currency,country,number_last4,deferred_debit,settled_by_account_id,closed`; `categories.csv` `id,parent_id,name,kind,essential`; `transactions.csv` with the heading in the test (`currency` is the account's); `splits.csv` `id,transaction_id,category_id,amount,note`; `exchange_rates.csv` `date,base,quote,rate,source` (rate with eight decimals); `import_batches.csv` `id,account_id,file_sha256,profile_id,rows_read,rows_created,rows_merged,rows_review,created_at,undone_at`. Nothing else is read: no secrets, no raw records, no review items, no log.
  - `component`: replace `àâä` with `a`, `ç` with `c`, `éèêë` with `e`, `îï` with `i`, `ôö` with `o`, `ùûü` with `u`, `ÿ` with `y`, `æ` with `ae`, `œ` with `oe` (and their capitals likewise); cut into words at every character outside `A–Z a–z 0–9`; upper-case each word's first character; join; an empty result is `X`. `account_name`: `Assets` for checking, savings, cash, investment and other, `Liabilities` for card and loan; then `US` or `FR`, the institution and the account through `component`, joined by `:`. Two accounts with the same name get `-<account id>` appended.
  - `journal`, in this order, blank line between blocks: `option "title" "Croesus export"`, `option "operating_currency" "USD"`, `option "operating_currency" "EUR"`; one `open` line per account (with its currency) and per category, dated the earliest posted date in the ledger (`1970-01-01` if empty); then one entry per transaction in posted-date then id order. A category is `Income:`, `Expenses:`, `Equity:`, `Assets:Categories:` or `Liabilities:Categories:` (for income, expense, transfer, saving, debt) plus its parent's and its own `component`. An entry is `YYYY-MM-DD * "<cleaned description, with \ and " each preceded by \>"` (`!` when pending), one posting `  <account>  <amount> <CUR>` with the transaction amount, and one posting per split on its category with the split amount negated. A linked pair is one entry, written at the row with the lower id: the two account postings and no category posting; when the currencies differ, the dollar posting carries ` @@ <absolute euro amount> EUR`.
  - `write_tar`: `tar::Builder` over `out`; for each file a `tar::Header::new_gnu()` with `set_size`, `set_mode(0o600)`, `set_mtime(0)`, `set_uid(0)`, `set_gid(0)`, `set_entry_type(tar::EntryType::Regular)`, appended with `append_data(&mut header, "<folder>/<name>", bytes)`; return `into_inner()`.
  - `export_plain`: `reauth.check(session, now)` first; folder `croesus-export-<YYYYMMDD>` from `now`'s date, `README` then `tables` then the journal, through `write_tar` into `out`; log `ExportPlain`. `export_encrypted`: `reauth.check(session, now)`, then `export_passphrase.check_strength()`, each error returned untouched before a byte is written; then `age::Encryptor::with_user_passphrase(SecretString::from(<the passphrase's text from expose()>))`, `wrap_output(out)`, `write_tar` into that writer, `finish()`; log `ExportEncrypted`. An I/O error is `Error::Io { op: "export.write", kind }`. The `SecretString` is one more heap copy of a passphrase, wiped on drop, like those stage 1's note 0010 lists (task 3.4 carries them); `age` panics if the operating system's randomness fails while it seals (note 0013, F12; task 3.2 carries it). `README` says in plain words what the bundle is, that the plain form is not protected, and how to open the encrypted form: `age --decrypt --output croesus-export.tar croesus-export-<date>.tar.age`, then `tar -xf croesus-export.tar` (confirm both command lines against the `age` project's own README on github.com before writing them).
- [ ] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --lib -- export:: && cargo test --locked -p croesus-core --test export`
- [ ] **Step 5: Validate one journal with the real checker.** The Beancount layout above is from general knowledge; a hand-written sample in exactly this layout passed `bean-check` from `beancount` 3.2.3 in a throwaway check on 2026-12-11. Add this target to the `justfile` and its line to `docs/plan.md` section 5.2 (`just bean-check`: validates an exported invented journal with the real Beancount checker; not part of `ci`), run `just bean-check`, and record the version (chosen under the 14-day rule) and the result in the decision note. Success is no output and exit 0. If `beancount` cannot be installed from the package registry, record that instead and leave the target in place.
```just
# Validate an exported invented journal with the real Beancount checker. Not part of ci.
bean-check:
    #!/usr/bin/env bash
    set -euo pipefail
    tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
    CROESUS_JOURNAL_OUT="$tmp/journal.beancount" cargo test --locked -p croesus-core --test export -- --ignored writes_a_journal_for_bean_check
    python3 -m venv "$tmp/venv"
    "$tmp/venv/bin/pip" install --quiet "beancount==<version in the decision note>"
    "$tmp/venv/bin/bean-check" "$tmp/journal.beancount"
```
- [ ] **Step 6: Commit.** `git add crates/core justfile docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add open-format export, encrypted by default"`

### Task 2.14: Layout sample and safe diagnostic
**Files:**
- Create: `crates/core/src/import/layout_sample.rs`, `crates/core/src/import/diagnostic.rs`
- Modify: `crates/core/src/import/mod.rs`, `crates/core/src/error.rs`, `crates/core/src/vault/mod.rs` (`pub(crate) use secret::random_array;`, and a dated line in the stage 2 library note, because this is the vault module), `crates/core/tests/support/mod.rs`, the layouts-and-wording note from 2.4 (the QIF `!` lines kept)
- Test: `crates/core/tests/samples.rs`

**Interfaces:**
- Consumes: `decode`, `TextEncoding`, `detect_separator`, `heading_role`, `heading_fingerprint`, `char_class`, `CharClass`, `shape`, `field_kind`, `FieldKind`, `FieldShape`, `ImportFailure`, `Error::import_failure()`, `read_csv`, `built_in` (2.4); `import_file` (2.9a); `today_utc` (2.1); stage 1's `random_array::<N>() -> Result<[u8; N]>` (the operating system's randomness, `system.random_unavailable` on failure); `sha2`; `encoding_rs::WINDOWS_1252.encode`.
- Produces:
```rust
// import/layout_sample.rs
pub enum SampleKind { Csv, Ofx, Qif }
pub enum CellPlace { Csv, OfxHeader(String), OfxLeaf(String), OfxOther, Qif(char) }     // the header key, tag or field code the text sits under; OfxOther: any other OFX text
pub struct SampleCell { pub place: CellPlace, pub text: String }
pub struct PreviewRow { pub original: Vec<String>, pub regenerated: Vec<String> }      // for the owner's eyes only; hand-written Debug prints the cell count, never a cell
pub struct SampleRecord { pub tool_version: &'static str, pub kind: SampleKind, pub date: time::Date, pub note: &'static str, pub left_out: u32, pub sha256: String, pub heading_fingerprint: Option<String> }
pub struct LayoutSample { pub bytes: Vec<u8>, pub preview: Vec<PreviewRow>, pub record: SampleRecord }   // hand-written Debug prints byte and row counts only
pub const SAMPLE_HEAD: usize = 220; pub const SAMPLE_TAIL: usize = 10; pub const SAMPLE_RECORDS: usize = 200;
pub fn layout_sample(input: &[u8], kind: SampleKind) -> Result<LayoutSample>;
pub fn cells(input: &[u8], kind: SampleKind) -> Result<Vec<SampleCell>>;               // every cell of the lines or records a sample of this input keeps, in order
pub fn is_kept(cell: &SampleCell) -> bool;                                             // copied unchanged into the sample
// import/diagnostic.rs
pub struct Diagnostic { pub tool_version: &'static str, pub stage: &'static str, pub code: &'static str, pub profile_id: Option<String>, pub row: Option<u32>, pub fields: Vec<FieldShape> }
impl Diagnostic { pub fn from_error(err: &Error) -> Option<Diagnostic>; pub fn to_text(&self) -> String; }
// tests/support/mod.rs — add
pub fn windows_of_four(value: &str) -> Vec<String>;                                     // upper-cased; every 4-character window inside each run of Digit, Upper or Lower characters
pub fn leaks(input: &[u8], sample: &[u8], kind: SampleKind) -> Vec<String>;            // windows_of_four of the input's regenerated cells (OfxOther included) found in the sample's; every character is structure or a cell, so this is all regenerated text
```
Error: `SampleFailed` (`sample.cannot_regenerate`).

- [ ] **Step 1: Write the failing tests for the layout sample.**
```rust
const FILES: [(&str, SampleKind); 10] = [("bank/us-checking-1.csv", SampleKind::Csv), ("bank/us-card-1.csv", SampleKind::Csv), ("bank/fr-checking-1.csv", SampleKind::Csv), ("bank/fr-savings-1.csv", SampleKind::Csv), ("bank/broken/csv-unknown.csv", SampleKind::Csv),
    ("bank/fr-ofx-bank-1.ofx", SampleKind::Ofx), ("bank/fr-ofx-card-1.ofx", SampleKind::Ofx), ("bank/us-ofx2-bank-1.ofx", SampleKind::Ofx), ("bank/us-qfx-card-1.qfx", SampleKind::Ofx), ("bank/us-qif-1.qif", SampleKind::Qif)];
#[test] fn no_run_of_four_from_any_input_value_survives() {
    for (file, kind) in FILES { let input = fixture(file); let sample = layout_sample(&input, kind).unwrap(); assert!(!sample.bytes.windows(7).any(|w| w == b"CANARY-"), "{file}"); assert_eq!(leaks(&input, &sample.bytes, kind), Vec::<String>::new(), "{file}"); }
}
#[test] fn other_scripts_digits_and_ofx_identifiers_never_survive() {
    let csv = String::from_utf8(layout_sample("Date,Description,Amount\n09/24/2026,東京メトロ שלום,١٢٣٤٥\n".as_bytes(), SampleKind::Csv).unwrap().bytes).unwrap();
    assert!(csv.starts_with("Date,Description,Amount\n")); for c in "東京メトロשלום١٢٣٤٥".chars() { assert!(!csv.contains(c), "{c}"); }
    let out = String::from_utf8(layout_sample(b"OFXHEADER:100\nDATA:OFXSGML\nNEWFILEUID:CANARY-7QX2M9KA\n\n<OFX><STMTTRN><TRNTYPE>CHECK<CHECKNUM>123<TRNAMT>500<CURDEF>USD</STMTTRN></OFX>\n", SampleKind::Ofx).unwrap().bytes).unwrap();
    for kept in ["OFXHEADER:100\n", "DATA:OFXSGML\n", "NEWFILEUID:", "<TRNTYPE>CHECK<", "<CURDEF>USD<"] { assert!(out.contains(kept), "{kept}"); }
    for gone in ["CANARY", "<CHECKNUM>123<", "<TRNAMT>500<"] { assert!(!out.contains(gone), "{gone}"); }   // short values are redrawn when they come out equal
}
#[test] fn text_outside_cells_is_regenerated() {   // a CANARY on a line before <OFX> with no colon, under an unknown header key, after a close tag, after </OFX>, in an unlisted attribute, another <?…?>, a comment, a tag's attributes, a ! line and after ^
    for (input, kind, kept) in [
        ("OFXHEADER:100\nCANARY-7QX2M9KA\nCANARYKEY:1\n\n<OFX><STMTTRN><TRNTYPE>DEBIT</STMTTRN>CANARY-8RY3N0LB</OFX>CANARY-9SZ4P1MC\n", SampleKind::Ofx, "<STMTTRN><TRNTYPE>DEBIT</STMTTRN>"),
        ("<?xml version=\"1.0\" note=\"CANARY-7QX2M9KA\"?><?CANARY-8RY3N0LB?><!-- CANARY-9SZ4P1MC --><OFX><STMTTRN id=\"CANARY-1TU5Q2ND\"><TRNTYPE>DEBIT</TRNTYPE></STMTTRN></OFX>\n", SampleKind::Ofx, "<TRNTYPE>DEBIT</TRNTYPE></STMTTRN>"),
        ("!Type:Bank CANARY-7QX2M9KA\n!CANARY-8RY3N0LB\n!Type:Bank\nD09/24/2026\nT-4.50\n^CANARY-9SZ4P1MC\n", SampleKind::Qif, "!Type:Bank\nD"),
    ] { let out = String::from_utf8(layout_sample(input.as_bytes(), kind).unwrap().bytes).unwrap(); assert!(!out.contains("CANARY") && out.contains(kept), "{out}"); assert_eq!(leaks(input.as_bytes(), out.as_bytes(), kind), Vec::<String>::new()); }
}
#[test] fn real_size_file_is_sampled_in_part() {
    let mut text = String::from("Date,Description,Card,Reference,Amount\n");
    for i in 0..2000u64 { let n = i.wrapping_mul(0x9E37_79B9_7F4A_7C15); text += &format!("09/{:02}/2026,SHOP {i},{:016},{:010},-{}.{:02}\n", i % 28 + 1, n % 10u64.pow(16), (n >> 7) % 10u64.pow(10), n % 997, n % 100); }
    let sample = layout_sample(text.as_bytes(), SampleKind::Csv).unwrap(); assert_eq!((sample.record.left_out, sample.bytes.iter().filter(|b| **b == b'\n').count()), (1771, 230)); assert_eq!(leaks(text.as_bytes(), &sample.bytes, SampleKind::Csv), Vec::<String>::new());   // 2,001 lines: the first 220 and the last 10 kept
}
#[test] fn layout_is_kept_cell_by_cell() {
    for (file, kind) in FILES {
        let input = fixture(file); let sample = layout_sample(&input, kind).unwrap();
        assert_eq!(sample.bytes.starts_with(&[0xEF, 0xBB, 0xBF]), input.starts_with(&[0xEF, 0xBB, 0xBF])); assert_eq!(std::str::from_utf8(&sample.bytes).is_ok(), std::str::from_utf8(&input).is_ok());
        assert_eq!(sample.bytes.iter().filter(|b| **b == b'\n').count(), input.iter().filter(|b| **b == b'\n').count()); assert_eq!(sample.bytes.windows(2).filter(|w| w == b"\r\n").count(), input.windows(2).filter(|w| w == b"\r\n").count());
        let (before, after) = (cells(&input, kind).unwrap(), cells(&sample.bytes, kind).unwrap()); assert_eq!((before.len(), sample.record.left_out), (after.len(), 0));
        for (a, b) in before.iter().zip(&after) { assert_eq!(shape(&a.text), shape(&b.text), "{file}"); }
    }
}
#[test] fn a_sample_still_matches_its_profile_keeps_its_date_order_and_hides_values_from_debug() {
    for (file, profile, currency) in [("bank/us-checking-1.csv", "inv-us-checking", Currency::Usd), ("bank/fr-checking-1.csv", "inv-fr-checking", Currency::Eur), ("bank/fr-savings-1.csv", "inv-fr-savings", Currency::Eur)] {
        let sample = layout_sample(&fixture(file), SampleKind::Csv).unwrap();
        let CsvOutcome::Read(r) = read_csv(&sample.bytes, &built_in(), currency).unwrap() else { panic!("{file}") };   // headings kept, every date still valid in the profile's order
        assert_eq!(r.profile_id, profile); assert_eq!(r.rows.len(), expected_rows(file.trim_start_matches("bank/")));
        assert_eq!((sample.record.note, sample.record.tool_version), ("every value regenerated", env!("CARGO_PKG_VERSION"))); assert!(!format!("{sample:?} {:?}", sample.preview[0]).contains("CANARY"));
        assert_eq!(sample.record.heading_fingerprint, Some(built_in().into_iter().find(|p| p.id == profile).unwrap().heading_fingerprint()));
    }
    let odd = layout_sample(b"Name,Wrenfield Ardouval\nDate,Libelle bancaire,Amount\n09/24/2026,X,-1.00\n", SampleKind::Csv).unwrap().record.heading_fingerprint;
    assert_eq!(odd, Some(heading_fingerprint(&["Date", "Libelle bancaire", "Amount"])));   // a heading word the list lacks is regenerated, its row's fingerprint is kept; "Name,<a name>" is not a heading row
    let one = String::from_utf8(layout_sample(b"Date,Description,Amount,Balance\n9/24/2026,X,-1.00,2.00\n", SampleKind::Csv).unwrap().bytes).unwrap();
    let parts: Vec<&str> = one.lines().nth(1).unwrap().split(',').next().unwrap().split('/').collect(); let (m, d): (u32, u32) = (parts[0].parse().unwrap(), parts[1].parse().unwrap());
    assert!(parts[0].len() == 1 && (1..=9).contains(&m) && (13..=28).contains(&d));   // a one-digit part stays one digit; a day above 12 stays above 12, so the order can still be read off the sample
}
```
- [ ] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-core --test samples` does not compile: `cannot find function` `layout_sample`, `cells`, `is_kept`.
- [ ] **Step 3: Implement `layout_sample`, `cells` and `is_kept` in `import/layout_sample.rs`.**
  - What is kept. Work on the decoded text and write back in the same encoding, with the same byte-order mark; never re-serialise through the `csv` crate, so separators, quotes, line endings and line count stay byte for byte. Every character is either structure, copied as it is, or part of a cell; there is no third kind, so text this rule does not name is regenerated. CSV: find the separator with `detect_separator`; walk every line, preamble and footer included, cell by cell; separators, line endings and a quoted cell's quotes are structure, the rest of each cell is a `Csv` cell. OFX, with a scan of its own that never refuses a file (2.5's tokenizer refuses `<!` and replaces entities): structure is white space; a tag (`<`, an optional `/`, ASCII letters, digits and dots, `>`); a key from the list `OFXHEADER, DATA, VERSION, SECURITY, ENCODING, CHARSET, COMPRESSION, OLDFILEUID, NEWFILEUID` (case ignored) at the start of a `KEY:VALUE` line before the first `<`, with its `:`, or as an attribute of `<?xml …?>` or `<?OFX …?>`, with its `="` and `"`; and those two declarations' `<?xml`, `<?OFX` and `?>`. Such a key's value is an `OfxHeader(key)` cell; the text after an open tag up to the next `<` is an `OfxLeaf(tag)` cell. Every other run of characters that is not white space is an `OfxOther` cell: a line before the first `<` with no colon or another key (the whole line), another attribute, another `<?…?>` or a `<!…>`, anything from a `<` that does not begin a tag up to the next `>`, and text after a close tag or after `</OFX>`. QIF: on every line the first character is structure and the rest is a `Qif(<that character>)` cell. A file of more than `SAMPLE_HEAD + SAMPLE_TAIL` lines (CSV) keeps its first `SAMPLE_HEAD` and last `SAMPLE_TAIL` lines; an OFX or QIF file keeps its first `SAMPLE_RECORDS` `STMTTRN` aggregates or records and everything outside them. `left_out` counts the lines or records dropped; `cells` and `preview` cover only what is kept.
  - `is_kept`, a closed list: a `Csv` cell whose text, trimmed and lower-cased, has a `heading_role`; an `OfxHeader` cell under `OFXHEADER`, `DATA`, `VERSION`, `SECURITY`, `ENCODING`, `CHARSET` or `COMPRESSION` (case ignored, so the XML declaration's `version` and `encoding` count); an `OfxLeaf` cell under `TRNTYPE`, `SEVERITY`, `ACCTTYPE`, `CURDEF` or `LANGUAGE` whose text is one of `DEBIT, CREDIT, CHECK, POS, ATM, XFER, PAYMENT, DEP, INT, DIV, FEE, SRVCHG, DIRECTDEP, DIRECTDEBIT, REPEATPMT, CASH, OTHER, INFO, WARN, ERROR, CHECKING, SAVINGS, MONEYMRKT, CREDITLINE, USD, EUR, ENG, FRA, NONE`; an `OfxLeaf` cell under `CODE` of one to three ASCII digits; a `Qif('!')` cell whose text is exactly one of `Type:Bank`, `Type:CCard`, `Type:Cash`, `Type:Invst`, `Type:Oth A`, `Type:Oth L`, `Account`, `Option:AutoSwitch`, `Clear:AutoSwitch` (general knowledge of QIF, listed in the layouts-and-wording note). Every other cell, an identifier in the header, a preamble line, an unknown heading word and every `OfxOther` cell included, is regenerated.
  - Regenerating, character by character by `char_class`: `Digit` becomes a random ASCII digit; `Upper` a random ASCII capital, or one of `ÀÂÇÉÈÊËÎÏÔÙÛÜ` if it was not ASCII; `Lower` a random ASCII small letter, or one of `àâçéèêëîïôùûü` if it was not ASCII (caseless scripts included); `Kept` stays; `Other` becomes `?`. Every character this can write exists in Windows-1252, so `encode` never writes `&#…;`. A `Csv` cell whose `field_kind` is `Date`, an `OfxLeaf` under a tag starting `DT`, and a `Qif` cell under `D` are regenerated as a date instead: a four-digit part becomes a year from 1990 to 2089; a one-digit part a number from 1 to 9; a two-digit part a number from 13 to 28 if it was above 12, from 01 to 12 otherwise; in `YYYYMMDD` text the month is 01 to 12 and the day 01 to 28; characters after the date are regenerated as above.
  - No run of four survives, built in, not retried. First collect the forbidden set: every 4-character window, upper-cased, inside each run of `Digit`, `Upper` or `Lower` characters of every cell to be regenerated among those kept. Build each cell left to right: at each letter or digit position draw a character; when it closes a run of four whose upper-cased text is in the set, draw another among those not yet tried at that position; when none is left, step back one position and take its next choice. A date is drawn whole, again up to 1,000 times while it holds a forbidden window; if the 1,000th draw still holds one, `SampleFailed`, never the last draw. A cell that comes out equal to its input while holding a letter or digit is built again. More than 100,000 draws for one cell: `SampleFailed`. The set is bounded by the kept lines, so a file of any size costs the same.
  - Randomness: a private `Draw` holding `random_array::<256>()` bytes, refilled when used up, choosing among `n` by rejection (a byte of `256 - 256 % n` or more is discarded), as `passphrase.rs` does with `DRAW_LIMIT`. Nothing else draws a random number in this module.
  - `preview` has one `PreviewRow` per kept line (CSV) or record (OFX, QIF) and is returned to the caller only; nothing in this module writes a file or a log. `record` is `env!("CARGO_PKG_VERSION")`, the kind, `today_utc()`, the fixed text `every value regenerated`, `left_out`, the lower-case hex SHA-256 of `bytes`, and `heading_fingerprint`: for CSV, `heading_fingerprint` (2.4) of the original cells of the first of lines 1 to 20 that has no digit and in which more than half of the non-blank cells, and at least two, have a `heading_role`; otherwise `None`. A builder writes a profile for a heading whose unknown words were regenerated from it; the conditions are strict because a hash of a line holding a name or a number could be reversed by trying guesses.
- [ ] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-core --test samples`
- [ ] **Step 5: Write the failing tests for the diagnostic.**
```rust
#[test] fn diagnostic_names_stage_profile_row_and_shapes() {
    let err = read_csv(&fixture("bank/broken/csv-day-first.csv"), &built_in(), Currency::Usd).err().unwrap(); let d = Diagnostic::from_error(&err).unwrap();
    assert_eq!((d.stage, d.code, d.profile_id.as_deref(), d.fields.len()), ("csv.rows", "import.csv.date", Some("inv-us-checking"), 4));
    let text = d.to_text(); let lines: Vec<&str> = text.lines().collect(); assert_eq!(lines.len(), 10); assert!(lines[5].starts_with("row: ")); assert_eq!(lines[6], "field 0: date dd/dd/dddd");
    assert_eq!(&lines[..5], ["croesus safe diagnostic", &format!("tool: {}", env!("CARGO_PKG_VERSION")), "stage: csv.rows", "code: import.csv.date", "profile: inv-us-checking"]);
    assert!(Diagnostic::from_error(&Currency::from_code("GBP").unwrap_err()).is_none());
}
#[test] fn markers_never_reach_an_error_or_a_diagnostic() {
    let (_dir, mut s) = invented_vault(); let acc = fixture_accounts(s.conn()); let mut texts = vec![];
    let mut keep = |err: Error| { texts.push(format!("{err} {err:?}")); if let Some(d) = Diagnostic::from_error(&err) { texts.push(d.to_text()); } };
    for (key, name) in [("fr-checking", "csv-extra-footer.csv"), ("us-checking", "csv-day-first.csv"), ("fr-ofx-bank", "ofx-truncated.ofx"), ("fr-ofx-bank", "ofx-too-deep.ofx"), ("fr-ofx-bank", "ofx-oversized-field.ofx"), ("us-qif", "qif-mixed-dates.qif"), ("us-qif", "qif-investment.qif")] {
        let bytes = fixture(&format!("bank/broken/{name}")); keep(import_file(s.conn_mut(), &ImportRequest { account: acc[key], bytes: &bytes, qif_date_order: None }, &Settings::default()).err().unwrap());
    }
    keep(read_csv(b"Date,Description,Amount,Balance\nCANARY-7QX2M9KA,CANARY-8RY3N0LB,CANARY-9SZ4P1MC,x\n", &built_in(), Currency::Usd).err().unwrap());
    keep(read_ofx(b"OFXHEADER:100\nCHARSET:CANARY-7QX2M9KA\n\n<OFX>", Currency::Usd).err().unwrap());
    keep(Profile::from_toml("id = \"CANARY-7QX2M9KA\"").err().unwrap()); keep(Currency::from_code("CANARY-7QX2M9KA").unwrap_err()); keep(croesus_core::fx::parse_rate("CANARY-7QX2M9KA").unwrap_err());
    assert!(texts.len() >= 19); for text in &texts { assert!(!text.contains("CANARY"), "{text}"); }
}
```
- [ ] **Step 6: Run and see them fail.** `cargo test --locked -p croesus-core --test samples -- diagnostic markers` does not compile: `Diagnostic` is not defined.
- [ ] **Step 7: Implement `Diagnostic` in `import/diagnostic.rs`.** `from_error` copies the `ImportFailure` and adds `env!("CARGO_PKG_VERSION")`. `to_text` writes exactly these lines, leaving out `profile:` or `row:` when absent: `croesus safe diagnostic`, `tool: <version>`, `stage: <stage>`, `code: <code>`, `profile: <id>`, `row: <n>`, then `field <index>: <empty|number|date|text> <shape>` per field. If the second test finds a marker in an error's `Debug` text, the fix is in that `Error` variant: it must not hold text from a file.
- [ ] **Step 8: Run and see them pass.** `cargo test --locked -p croesus-core --test samples`
- [ ] **Step 9: Commit.** `git add crates/core docs/decisions docs/plan.md docs/plans/stage-2-ledger-import.md && git commit -m "Add layout sample and safe diagnostic"`

### Task 2.15: Command-line tool and close
**Files:**
- Create: `crates/cli/src/ledger_cmd.rs`, `crates/cli/src/sample_cmd.rs`, `crates/cli/tests/stage2_cli.rs`, `crates/cli/tests/closing.rs`
- Modify: `crates/cli/src/main.rs`, `crates/cli/src/vault_cmd.rs`, `crates/cli/Cargo.toml` (dev-dependency `serde_json = { workspace = true }`), `Cargo.lock` (the cli's entry gains it; no new package), the stage 2 library note (a dated line for that change), `crates/cli/tests/common/mod.rs`, `crates/cli/tests/vault_cli.rs`, `docs/progress.md`, `docs/plan.md`, `README.md` (status line)
- Test: inline in `vault_cmd.rs`; `crates/cli/tests/stage2_cli.rs`; `crates/cli/tests/vault_cli.rs`; `crates/cli/tests/closing.rs`

**Interfaces:**
- Consumes, from stage 1's `crates/cli/src/vault_cmd.rs` as built: `Common { dir, passphrase_stdin }` (flattened into every new command, so a vault is named with `--dir <folder>`, and `--passphrase-stdin`, invented vaults only, reads each secret from a line of standard input); `Input::new(passphrase_stdin)` with `passphrase()` and `new_passphrase(false)`; `checked_paths(&Common, Action) -> Result<VaultPaths, CliError>` (`vault::peek`, then `rules` for the kind the header states, before any secret is read); `unlock(&VaultPaths, &mut Input) -> Result<(VaultSession, Passphrase), CliError>`; `Action`, `rules`, `CliError`, `say`. The private ones among them become `pub(crate)`; write no second way to read a passphrase. From `crates/cli/tests/common/mod.rs`: `P1`, `run(args, stdin_lines) -> Run { code, out, err }`, `run_with`. From this stage: `import_file`, `undo`, `open_items`, `add_institution`, `add_account`, `account_by_name`, `set_manual`, `import_ecb_history`, `parse_rate`, `export_encrypted`, `export_plain`, `file_name`, `layout_sample`, `ledger::verify`, `Diagnostic`.
- Produces: `Action::InventedOnly` in stage 1's rules (rule 3 refuses it on a real vault with `cli.not_available_for_real_vault`, exit 1, before any secret is read, as it does `change-passphrase`); `CliError::NeedsChoice` (`cli.needs_choice`), which `main` turns into exit code 3; `CliError::OutInsideVault` (`cli.out_inside_vault`); and these commands, each taking stage 1's `--dir <folder> [--passphrase-stdin]` except `layout-sample`:
```text
croesus account add --name <text> --institution <text> --country US|FR --type checking|savings|card|cash|loan|investment|other --currency USD|EUR [--last4 <text>] [--settled-by <account name>]
croesus import <file> --account <name> [--date-order dmy|mdy]        (Action::Open: design 9.7 allows import on a real vault)
croesus import undo <batch> [--confirm-edited]                         (every other command: Action::InventedOnly)
croesus review [--show-values]
croesus rates add <YYYY-MM-DD> <rate>   |   croesus rates import <file>
croesus export --out <file> [--plain --i-understand-plain]
croesus layout-sample <file> --out <file> [--kind csv|ofx|qif] [--show-original]   (opens no vault)
```

- [ ] **Step 1: Write the failing tests for the commands.** Move `new_vault` and `make_real` from `vault_cli.rs` into `common/mod.rs` unchanged, and add there `files_under(folder) -> BTreeMap<PathBuf, Vec<u8>>` (every file below it, with its bytes), `fx(name) -> String` (the path of `fixtures/<name>`), `expected() -> serde_json::Value` and `expected_rows(file) -> usize` (the core's test support cannot be reached from this crate). At the top of `stage2_cli.rs` write `vault() -> (tempfile::TempDir, String)` (a `new_vault` with `Everyday`, USD checking, and `Livret`, EUR savings, added through `account add`) and `cli(dir, args, stdin) -> Run` (`run` with `--dir <dir> --passphrase-stdin` appended and `P1` as the first line of standard input).
```rust
// vault_cmd.rs: one more row in each_rule_for_a_real_vault_holds_whatever_the_terminals
(Action::InventedOnly, [NOT, NOT, NOT, NOT]),
// tests/vault_cli.rs: in create_verify_round_trip and backup_then_restore_round_trip
assert_eq!(v.out, "vault ok\ndocuments: 0\nkey generation: 1\nledger rules: clean\n");
// tests/stage2_cli.rs
#[test] fn import_prints_counts_only_and_says_when_nothing_changed() {
    let (_tmp, d) = vault(); let n = expected_rows("us-checking-1.csv"); let file = fx("bank/us-checking-1.csv"); let args = ["import", file.as_str(), "--account", "Everyday"];
    let r = cli(&d, &args, &[]); assert_eq!((r.code, r.out), (0, format!("batch 1: {n} read, {n} created, 0 merged, 0 for review, 0 transfers linked\n")));
    assert_eq!(cli(&d, &args, &[]).out, "already imported as batch 1; nothing changed\n"); assert!(cli(&d, &["import", "undo", "1"], &[]).out.starts_with("batch 1 undone: "));
    assert_eq!(cli(&d, &["import", &file, "--account", "Nobody"], &[]).code, 1); assert!(cli(&d, &["vault", "verify"], &[]).out.ends_with("ledger rules: clean\n"));
}
#[test] fn unknown_layout_failure_and_review_show_shapes_and_codes_but_no_values() {
    let (_tmp, d) = vault(); let r = cli(&d, &["import", &fx("bank/broken/csv-columns-reordered.csv"), "--account", "Everyday"], &[]); assert_eq!(r.code, 3);
    assert!(r.out.contains("no known layout matches this file; nothing was imported")); assert!(r.out.contains("column 1: amount (from its heading), shape -"));
    let r = cli(&d, &["import", &fx("bank/broken/csv-day-first.csv"), "--account", "Everyday"], &[]); assert_eq!(r.code, 1); assert!(r.err.contains("croesus safe diagnostic")); assert!(r.err.contains("code: import.csv.date"));
    cli(&d, &["import", &fx("bank/broken/csv-other-currency.csv"), "--account", "Livret"], &[]);
    let hidden = cli(&d, &["review"], &[]).out; assert!(hidden.contains("unreadable_row amount.other_currency")); assert!(!hidden.contains("USD")); assert!(!hidden.contains("CANARY")); assert!(cli(&d, &["review", "--show-values"], &[]).out.contains("USD"));
}
#[test] fn qif_date_order_is_asked_for_then_taken() {
    let (_tmp, d) = vault(); let file = fx("bank/broken/qif-ambiguous-dates.qif"); let r = cli(&d, &["import", &file, "--account", "Everyday"], &[]); assert_eq!(r.code, 3); assert!(r.out.contains("this QIF file fits both date orders; run again with --date-order dmy or --date-order mdy"));
    let r = cli(&d, &["import", &file, "--account", "Everyday", "--date-order", "dmy"], &[]); assert_eq!(r.code, 0); assert!(r.out.starts_with("batch 1: 5 read, 5 created"));
}
#[test] fn rates_and_export_confirm_without_amounts() {
    let (tmp, d) = vault(); assert_eq!(cli(&d, &["rates", "add", "2026-09-15", "1.0850"], &[]).out, "rate stored for 2026-09-15\n");
    let plain = tmp.path().join("p.tar"); let r = cli(&d, &["export", "--out", plain.to_str().unwrap(), "--plain"], &[]); assert_eq!(r.code, 2); assert!(r.err.starts_with("error: cli.usage kind=MissingRequiredArgument")); assert!(!plain.exists());
    let inside = format!("{d}/e.tar.age"); assert_eq!(cli(&d, &["export", "--out", &inside], &[]).err.trim(), "error: cli.out_inside_vault");
    let sealed = tmp.path().join("e.tar.age"); let r = cli(&d, &["export", "--out", sealed.to_str().unwrap()], &["orbit velvet thimble quartz lantern copper"]);
    assert_eq!((r.code, r.out.as_str()), (0, "export written\n")); assert!(std::fs::read(&sealed).unwrap().starts_with(b"age-encryption.org/v1"));
}
#[test] fn stage_2_commands_refuse_a_real_vault_and_change_nothing() {
    let tmp = tempfile::tempdir().unwrap(); let dir = tmp.path().join("v"); let d = dir.to_str().unwrap(); new_vault(&dir); make_real(&dir); let before = files_under(&dir); let out = tmp.path().join("x.tar.age"); let file = fx("bank/us-checking-1.csv");
    for args in [&["account", "add", "--name", "A", "--institution", "B", "--country", "US", "--type", "checking", "--currency", "USD"][..], &["import", "undo", "1"], &["review"], &["rates", "add", "2026-09-15", "1.0850"], &["export", "--out", out.to_str().unwrap()]] {
        let r = run(&[args, &["--dir", d]].concat(), &[]); assert_eq!((r.code, r.err.trim()), (1, "error: cli.not_available_for_real_vault"), "{args:?}");
    }
    assert_eq!(run(&["import", &file, "--account", "A", "--dir", d, "--passphrase-stdin"], &[P1]).err.trim(), "error: cli.passphrase_stdin_real_vault"); assert_eq!(files_under(&dir), before); assert!(!out.exists());
}
#[test] fn layout_sample_shows_the_preview_then_asks_before_saving() {
    let out_dir = tempfile::tempdir().unwrap(); let target = out_dir.path().join("sample.csv"); let file = fx("bank/fr-checking-1.csv"); let args = ["layout-sample", file.as_str(), "--out", target.to_str().unwrap()];
    let r = run(&args, &["n"]); assert_eq!(r.code, 0); assert!(r.out.contains("Save this sample? [y/N]")); assert!(!r.out.contains("CANARY") && !r.out.contains(" | ")); assert!(!target.exists());   // by default the screen holds no original value
    assert!(run(&[&args[..], &["--show-original"]].concat(), &["n"]).out.lines().any(|l| l.contains(" | ") && l.contains("CANARY-")));   // side by side only when asked
    let r = run(&args, &["y"]); assert!(r.out.contains("\"note\": \"every value regenerated\"")); assert!(r.out.ends_with("send the saved file and the line above it; never copy anything else from this screen\n")); assert!(!std::fs::read(&target).unwrap().windows(7).any(|w| w == b"CANARY-"));
}
```
- [ ] **Step 2: Run and see them fail.** `cargo test --locked -p croesus-cli` does not compile (`no variant named InventedOnly`); with the variant added, the command tests fail with `error: cli.usage kind=InvalidSubcommand` and the two `vault verify` tests on the missing last line.
- [ ] **Step 3: Implement the commands.** `import` with an optional `undo` subcommand uses `clap`'s `args_conflicts_with_subcommands` and `subcommand_negates_reqs` (checked with `clap` 4.6.10 on 2026-12-11; check again before relying on it); `--plain` `requires` `--i-understand-plain`, so `clap` refuses it alone with exit 2. Each vault command first calls `checked_paths` with its `Action`, so a real vault is judged before any secret is read, then `unlock`. Exit codes: 0 done; 1 an error, printed by `main` in stage 1's form `error: <Display>` (refusals of a real vault included), followed on standard error by the safe diagnostic text when there is one; 2 usage, from `clap` through stage 1's `print_parse_error`; 3 the file needs a mapping or a QIF date order (`CliError::NeedsChoice`, after printing the proposal as `no known layout matches this file; nothing was imported` and one `column <n>: <role> (from its heading|from its shape), shape <shape>` line per column, or `this QIF file fits both date orders; run again with --date-order dmy or --date-order mdy`). Output lines are exactly those in the tests; `review` prints `<id> <kind> <reason> transaction <id|-> candidate <id|->` per open item and, only with `--show-values`, the raw record's fields or the two rows' date, amount and original description. `rates add` prints `rate stored for <date>`, `rates import` `<n> rates stored`, `export` `export written`, none with an amount. `export` refuses an `--out` inside `--dir` (`OutInsideVault`) before anything is read, reauthenticates with the passphrase just typed to unlock (`session.reauth`, as stage 1's `change-passphrase` does), reads the export passphrase with `Input::new_passphrase(false)`, writes a new file (never over an existing one, mode 0600) and removes it if the export fails. `layout-sample` opens no vault: it prints the first 20 preview rows, by default as their regenerated cells only and with `--show-original` as `original | regenerated` (terminal text is easily copied into a conversation, so originals appear only when asked, as `review --show-values` does), asks `Save this sample? [y/N]`, and on `y` writes the file, prints the record as one JSON line `{"tool": "croesus <version>", "kind": "csv", "date": "2026-12-11", "note": "every value regenerated", "left_out": 0, "sha256": "<record.sha256>", "heading_fingerprint": "<hex>"}` (`null` when there is none), built with `format!` from those fixed fields, and last the line `send the saved file and the line above it; never copy anything else from this screen`. `import undo`'s help for `--confirm-edited` says it is needed once a row of the batch was changed since its import, a question answered by linking or merging included. `vault verify` calls `ledger::verify` instead of `VaultSession::verify`, prints stage 1's lines, then last `ledger rules: clean`, or `ledger rules: <n> transactions break a rule (ids …)` and exit 1 with `ledger.invariant`.
- [ ] **Step 4: Run and see them pass.** `cargo test --locked -p croesus-cli`
- [ ] **Step 5: Write the closing test in `closing.rs`.** Helpers to write in the file: `cli(dir, tmp, args)` is `run_with` setting `TMPDIR` to `tmp`, with `--dir <dir> --passphrase-stdin` appended and `P1` on standard input, returning standard output and panicking on a non-zero exit; `account_add_args` turns one `expected.json` account into `account add` arguments, naming the account by its key; `unlock_for_test(dir)` is `vault::unlock` with `P1`. `new_vault`, `fx`, `expected` and `files_under` come from `common`.
```rust
#[test] fn every_invented_file_imports_once_and_leaves_no_trace_outside_the_vault() {
    let vault = tempfile::tempdir().unwrap(); let tmp = tempfile::tempdir().unwrap(); let expected = expected(); let accounts = expected["accounts"].as_array().unwrap();
    let dir = vault.path().join("v"); new_vault(&dir);                                         // an invented vault made through the core, as stage 1's tests do
    cli(&dir, &tmp, &["rates", "import", &fx("rates/ecb-history-invented.csv")]);
    for a in accounts { cli(&dir, &tmp, &account_add_args(a)); }                                // main accounts before the card they settle
    let import = |a: &serde_json::Value, i: usize| cli(&dir, &tmp, &["import", &fx(&format!("bank/{}", a["files"][i].as_str().unwrap())), "--account", a["key"].as_str().unwrap()]);
    for a in accounts { assert!(import(a, 0).starts_with("batch ")); }
    for a in accounts { assert!(import(a, 0).starts_with("already imported")); }
    for a in accounts { assert!(import(a, 1).starts_with("batch ")); }
    assert!(cli(&dir, &tmp, &["vault", "verify"]).ends_with("ledger rules: clean\n"));
    let session = unlock_for_test(&dir); let conn = session.conn(); let n = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    for a in accounts {
        let key = a["key"].as_str().unwrap(); let entry = i64::from(key == expected["settlement"]["card"].as_str().unwrap());      // the card also holds the settlement entry
        assert_eq!(n(&format!("SELECT count(*) FROM transactions t JOIN accounts a ON a.id = t.account_id WHERE a.name = '{key}'")), a["distinct"].as_i64().unwrap() + entry, "{key}");   // no duplicate, nothing lost
        assert_eq!(n(&format!("SELECT count(*) FROM transactions t JOIN accounts a ON a.id = t.account_id WHERE a.name = '{key}' AND t.posted_date = '{}' AND t.fingerprint_ordinal = 1", a["twin_date"].as_str().unwrap())), 1, "{key}");   // both twins
    }
    assert_eq!(n("SELECT count(*) FROM transactions WHERE transfer_partner_id IS NOT NULL"), 6);                                   // two transfers and the card settlement, both sides each
    assert_eq!(n("SELECT count(*) FROM exchange_rates WHERE source = 'transfer'"), 1); assert_eq!(n("SELECT count(*) FROM review_items WHERE resolved_at IS NULL"), 0);
    assert!(croesus_core::ledger::check_invariants(conn).unwrap().is_clean()); session.lock();
    for folder in [vault.path(), tmp.path()] { for (file, bytes) in files_under(folder) { assert!(!bytes.windows(7).any(|w| w == b"CANARY-"), "{}", file.display()); } }
}
```
- [ ] **Step 6: Run it.** `cargo test --locked -p croesus-cli --test closing`. Every piece exists, so this test may pass on its first run; if it does, prove it can fail by temporarily changing the expected `6` to `8`, seeing the failure, and changing it back. If it fails for a real reason, fix the task that owns the code, not this test. Then `just ci` passes.
- [ ] **Step 7: Write the owner's report into `docs/progress.md`** as a new entry, in plain words, under these headings: what now works (bank files in four formats import once, both currencies, transfers linked, undo, export, layout sample); what was checked and how (the closing test, in one sentence); what is not confirmed (the OFX, QFX and QIF layouts and the central bank's file come from invented samples; real bank layouts arrive in stage 3 from layout samples); what the owner can do now (nothing is needed; optional: answer questions 1 to 3 in the conversation, not in the file, while the repository is public); how long the stage took; every dependency added (none is used by the vault or network code), and what the vault module gained (three migrations registered, `random_array` re-exported to the crate); and, if task 2.1's line "Step 1, still open" is not yet ticked, that the archived check is still open and the owner's two ways to close it. No amounts, bank names or file contents.
- [ ] **Step 8: Commit and push.** `git add Cargo.lock crates/cli docs/decisions docs/progress.md docs/plan.md README.md docs/plans/stage-2-ledger-import.md && git commit -m "Add stage 2 commands and close the stage"` then `git push`.

## Decisions made in this plan

Each line can be copied into `docs/decisions/` as a dated note (stage 2, task shown). Lines marked 2026-12-17 were changed or added when this plan was revised against its review and against stage 1 as built, and then against the review of that revision (decisions 30 to 35 and the dated additions to 5, 13, 18, 19 and 23).

1. (2.1) Date formats are the nine listed; a two-digit year means 2000 to 2099. Reason: bank exports older than 2000 are not expected, and a pivot year would be a guess.
2. (2.1) Amount reading accepts no leading `+`, and cells in debit and credit columns must be unsigned. Reason: neither is in the list of stated styles; a profile field can add them when a layout sample shows the need.
3. (2.1) Instants in the ledger tables are written with six fraction digits. Reason: fixed width sorts as text, and undo tells "edited since import" by comparing two instants, which whole seconds could not tell apart. 2026-12-17: stage 1's `log` and `settings` keep whole seconds (`settings::time_text`); no column of one form is compared with the other.
4. (2.2) `categories` has a `system_key` column and Uncategorised is of kind `expense`. Reason: the owner may rename system rows; reports in stage 3 treat Uncategorised by sign.
5. (2.2) `import_batches` is created in migration `0002`, with `account_id` and two closing-balance columns added to the brief's list. Reason: `transactions` refers to it; "same file" is judged per account; the balance check needs an anchor. 2026-12-17: "same file" is judged across all accounts: a statement belongs to one account, and the same bytes picked for a second account would count a month twice.
6. (2.4) A CSV row with the wrong number of cells or an unreadable date fails the whole file; an unreadable amount or another currency is a review item for that row. Reason: a wrong date order parses for days 1 to 12 and would import half a file with wrong dates.
7. (2.4) `skip_above` is where the heading is looked for first; lines 1 to 20 are searched after that. `skip_below` drops that many last non-blank lines. Reason: preambles change length; the heading fingerprint is the real test. 2026-12-17: a footer line is looked at before it is dropped, and one with the heading's cell count and a date the profile reads fails the whole file (`import.csv.footer`). Reason: a footer that is missing or shorter than the profile says would otherwise drop the last transaction with no error and no review item (review focus 1).
8. (2.4) Encodings are UTF-8 and Windows-1252 only; a UTF-16 mark is a failure. A profile's balance column is kept in raw records and not cross-checked. Reason: neither can be done safely before real layout samples exist. 2026-12-17: a profile pinned to Windows-1252 does not match bytes that are valid UTF-8 and not plain ASCII (with no byte-order mark), so such a file gets a proposal. Reason: Windows-1252 decodes any bytes without failing, so under a heading of plain ASCII letters UTF-8 text would be read with every accented letter garbled into an original description that never changes (review focus 1).
9. (2.5) An OFX file must hold exactly one statement in the account's currency; a last-four mismatch with the account refuses the file; a comma is accepted as the decimal mark because OFX amounts carry no grouping; identifiers count as stable only when every row has one and none repeats, and an identifier match also needs the same amount.
10. (2.6) A QIF file whose dates fit both orders imports nothing until the caller states the order. Reason: a guessed order would be written into dates and fingerprints.
11. (2.7) The cleaning list is the closed version 1 in task 2.7. Reason: it covers the invented files; real noise words are added from layout samples, with every stored fingerprint recomputed.
12. (2.8) Thresholds are a `Settings` struct with defaults, passed by the caller; nothing stores owner changes until stage 3's settings screen. Shared words are compared in thousandths (600), with no floating point. 2026-12-17: the struct lives in stage 1's `settings.rs` and stores nothing in its table.
13. (2.8) The loose layer merges only into a row that could not have matched exactly (pending, manual, another source). A posted look-alike from the same source inside the file's days becomes a review item; outside them it is ignored. Reason: review focus 4. 2026-12-17: "same source" is read from raw records (decision 30), and two near misses become questions (decision 31). 2026-12-17 (review of 2.8 to 2.9b, note 0016): the one open row is not merged into when it is posted, not same source and not manual, and dated another day than the incoming row: that is a question, `match.other_source_other_day`. Reason: a merge into such a row keeps its date and drops the incoming row's, so last week's coffee read in another format that the new file never reached would swallow this week's without a trace (review focus 4); a manual or pending row takes the incoming row's date and loses nothing, and on the same day the two are one purchase read twice.
14. (2.9a) A merge keeps the stored row, its id and its original description; a pending or manual row takes the incoming row's other fields. A new row's stored ordinal is the lowest free one. 2026-12-17 (note 0017): a merge that changes no field leaves `updated_at` as it was, so a row merged by an overlapping file does not count as edited since its own import. 2026-12-17 (review of 2.9a and 2.9b, notes 0017 and 0018): the lowest free ordinal also counts the ordinals raw records of the account's rows were read as (decision 36); an undo puts a fingerprint back with its old ordinal unless another row holds that pair since, and then with the lowest one free. 2026-12-17 (re-check of 2.9b, note 0018): a raw record of another row read as that pair holds it too; and when a later batch that is not undone made the hold (it created the row, moved it there or owns the raw record), the undo is refused naming that batch instead, so that undoing it first lets the pair go back exactly. Reason: put back beside an alias, the pair named two rows and the next file stood one bank row on two transactions; given another ordinal while a later file's row held it, the row kept that ordinal after every batch was undone.
15. (2.9b) Every merge leaves a `matched` change row, and undo is refused while a later batch that is not undone touched a row this batch created or changed. Reason: otherwise undo could not restore the earlier state exactly. Undo deletes the batch's raw records, review items, change rows and rate rows; the batch row stays with its undone time. 2026-12-17 (note 0018): when an earlier batch's answer changed a field of a row after this batch did, undoing this batch leaves the row's value and gives the answer's change row this batch's old value; and `check_invariants` runs after an undo as after an import. Reason: the answer's change rows come after this batch's, so putting this batch's old value back would leave the earlier batch's undo to put back a value that existed only between the two; ordering by change rows instead of batches could leave two batches each waiting for the other. 2026-12-17 (review of 2.9b, note 0018): undo asks for `confirm_edited` also for each of the batch's questions answered `Merged`, and for a row whose splits changed since (`set_splits` sets `updated_at`). Reason: the undo throws those away, and neither showed on a row the batch created. 2026-12-17 (re-check of 2.9b, note 0018): an undo puts back a row's `updated_at`, in the row or in a later change row, only over an instant at which the batch wrote it (its import's, or one of its `Merged` answers' into the row); any other value was written since by the owner or a link, and stays. Reason: putting the old instant over the owner's new splits hid them, and undoing the row's own batch then deleted them without asking.
16. (2.9a) The OFX closing balance is checked against the previous batch's closing balance of the same account plus the transactions between the two dates; the first import has nothing to check against. 2026-12-17: the previous batch is the one with the latest earlier closing-balance date.
17. (2.9a) An owner-made mapping is a profile in the same TOML form, stored in the database, with the id `mapping-<first 12 hex of its heading fingerprint>`. Reason: the id appears in diagnostics and must not be owner-typed text.
18. (2.10) A pair links only when each row is the other's only candidate; linked rows' splits are replaced by one Transfer split. 2026-12-17: when a row's one candidate has others, the question is raised on that candidate, so the order of arrival does not matter; a link made by answering a question belongs to the question's batch, so undoing that batch restores the other row exactly and removes the rate the link added. 2026-12-17: `link` sets `updated_at` on both rows, so a row of a batch linked later, by an answer or a manual entry, counts as edited and undoing that batch needs `confirm_edited`. Reason: the undo throws the owner's answer away, so it should ask, and `updated_at` stays true. A pair needs two non-zero amounts of opposite sign, in one currency or two; a zero row is never looked at.
19. (2.10) A deferred-debit settlement is recognised by a phrase list, matched to the card's oldest unsettled purchases by running total, and linked to a counter-entry the app creates on the card account (source `manual`, description `Card settlement`). Reason: the data model links transactions, not accounts, and no bank file holds the card-side entry. 2026-12-17: rows that already have a partner, earlier counter-entries included, are not purchases; a settlement nothing adds up to can be linked by hand, which creates the counter-entry dated on the settlement. See also decisions 33 and 34.
20. (2.11a) Rate precedence on one date is manual, central-bank file, transfer; several transfer rows may share a date.
21. (2.11b) A cross-currency pair is judged at the negative row's date. With a stored rate, a pair within 3 percent is a candidate; 2026-12-17: from 3 to 10 percent it raises a `transfer.rate_off` question (`transfer_review_tolerance_percent`), and beyond 10 percent nothing. With no stored rate, a question is raised only when the implied rate is between 0.5 and 2.0 dollars per euro (a setting). Reason: without the band every purchase near a deposit in the other currency would raise a question; without the middle band a transfer with a large fee would vanish silently.
22. (2.13) The plain export is the same tar, not encrypted; entries have time 0 and mode 0600; Beancount names are reduced to ASCII as in task 2.13. 2026-12-17: both exports take the session and the time and check the `Reauth` themselves before anything else; a proof older than 120 seconds or for another vault is `vault.reauth_expired`.
23. (2.14) 2026-12-17: a regenerated cell is built left to right so that it shares no 4-character run with a regenerated input value among the kept lines; every character keeps only its class, other scripts and digits included; OFX header values and leaf texts are kept only from closed lists of keys, tags and words; a sample keeps the first 220 and last 10 lines (200 records) and says how many it left out, so its cost does not grow with the file; a date part above 12 stays above 12 and a one-digit part stays one digit; randomness is the operating system's, through stage 1's `random_array`. See also decision 35.
24. (2.15) The undo command is `croesus import undo <batch>`; a QIF order is given with `--date-order`. 2026-12-17: every command names its vault with stage 1's `--dir` and `--passphrase-stdin`; on a real vault only `import` runs, and stage 1's rules refuse the others (`Action::InventedOnly`) before any secret is read; exit code 3 means a mapping or a date order is needed.
25. (2.1) Libraries adopted: `csv`, `encoding_rs`, `toml`, `tar`. `quick-xml` is not adopted in this stage. 2026-12-17: `time`, `serde` and `serde_json` came with stage 1; `toml` is 1.2.3, the version `Cargo.lock` already holds, not 0.9.8.
26. (2.14, 2.15) Roadmap tasks 2.9 and 2.11 are each split in two; 2.14 and 2.15 are kept whole with two test rounds each. Reason: undo and cross-currency linking can each be rejected on their own.
27. (2.2) 2026-12-17: `ledger::verify` is the core's full check, stage 1's `VaultSession::verify` then the ledger rules; it sits outside the vault module so that the vault does not depend on the ledger, and both `vault verify` and stage 3's app call it.
28. (2.4) 2026-12-17: `ImportFailure::stage` takes one of ten fixed values, listed in task 2.4; a decoding failure is `import.encoding` whatever the format.
29. (2.4 to 2.10) 2026-12-17: the heading words, card-payment prefixes, settlement phrases and the OFX, QFX and QIF layouts come from general knowledge; each list carries a comment saying so and one note lists them all until layout samples confirm them.
30. (2.8, 2.9a) 2026-12-17: a stored row is "same source" for a file when it is posted and a raw record of a batch read with that file's profile points at it (created or merged). Reason: a row once manual or pending, and a row two formats reached, carry no batch of that profile, and without this they would stay open to the loose layer and swallow next week's identical purchase (review focus 4).
31. (2.8) 2026-12-17: two near misses are questions, never merges: a row from another source with the same amount in the loose window but too few shared words (`match.different_wording`), and a pending row with enough shared words but another amount of the same sign (`match.pending_amount_changed`). Shared words stay measured over the union of the two sets. Reason: the plan's own CSV and OFX wordings of one purchase share 2 words of 4, so a bank's two formats would double every overlapping day silently, and a hold or tip would leave the pending row counted beside the posted one (design 11.1); a measure loosened to fit invented wordings would weaken review focus 4 and still miss other wordings. 2026-12-17: a question claims nothing, so its candidate stays open to the file's later rows (note 0016). Reason: a claimed candidate would leave a pending or manual row beside its later posted version with nothing in the queue. 2026-12-17 (review of 2.8, note 0016): a question names the nearest row that no earlier question of the same file named, and the nearest of all only when every one was named. Reason: twins read in two formats raised two questions naming the same stored twin; one file's raw records then pointed at it, so the second `Merged` was refused and the purchase stayed counted three times. 2026-12-17 (re-check of 2.8, note 0016): a row not yet named is preferred only among the rows the fewest days away. Reason: an earlier question about another purchase of the same amount (a newspaper asked about the 13th's coffee) sent the 13th's real duplicate to the 16th's coffee; answered truthfully, both questions kept the purchase counted twice and nothing asked again. Twins lie on one day, so they still spread.
32. (2.9a) 2026-12-17: answering `Merged` needs a candidate that still exists, in the same account, with no partner; the candidate then takes the deleted row's fields as an import merge does (and its amount, for a changed pending amount), and the `matched` and field change rows go under the item's batch. Reason: otherwise undoing the candidate's batch could delete the only copy of the purchase, and the next overlapping file would ask the same question and add a duplicate. 2026-12-17 (note 0017): `Merged` is also refused when one batch has raw records pointing at both rows, when the amounts differ for any reason but a changed pending amount, and for that reason when the candidate is no longer pending; the deleted row's change rows of other batches move to the candidate with its raw records. Reason: a question claims nothing (decision 31), so a later row of the same file may already be the candidate, and two rows of one file never merge (design 11.1); and a later batch's hold on the row must survive the row's deletion, or undo could restore an earlier state under it. 2026-12-17 (note 0018): only the `matched` and `review` change rows move; a field's change row holds the deleted row's own old value and goes with the row. Reason: undoing its batch would otherwise write that value over the candidate's own. 2026-12-17 (review of 2.9a, note 0017): the moved raw records keep the fingerprint they were read as (decision 36), and every other open question that named the deleted row names the candidate instead, unless it is about the candidate or one file reached both rows. Reason: otherwise the next file holding the deleted row found nothing by fingerprint and added it again, and a question left with no candidate could never be merged.
33. (2.9b, 2.10) 2026-12-17: a settlement linked by a total writes a `matched` row for every card row it summed, so the card's batch cannot be undone while the settlement's batch stands; a counter-entry carries `source_id` `settlement:<settlement id>`, is deleted with its settlement when an undo removes it, and the invariant check names one left without a partner. Reason: otherwise an undo leaves either a settlement counted as a transfer with no card spending behind it, or a lone positive counter-entry that reports would read as income.
34. (2.10) 2026-12-17: a negative row of a settling account that carries none of the phrases but equals the card's running total at the end of a day raises a `settlement.unrecognised_wording` question and is never linked by itself; the invented files are drawn so that this fires only where meant. Reason: the phrases are unconfirmed (decision 29), and a settlement they miss would count a month of card spending twice with nothing in the queue.
35. (2.14, 2.15) 2026-12-17: in a layout sample every character is structure or a cell, and OFX and QIF text that is not on a closed list (tags, listed header keys, listed `!` lines) is regenerated; a date that cannot be drawn clear in 1,000 tries fails the sample; the record carries the heading row's fingerprint under strict conditions, so a profile can be built when a heading word is unknown; the command shows original values only with `--show-original`. Reason: review focus 5, and an owner who is not a programmer may copy a whole terminal screen into a conversation.
36. (2.8, 2.9a) 2026-12-17 (review of tasks 2.8 to 2.9b, notes 0016 and 0017): every raw record of a row that was read keeps the fingerprint and the ordinal among its file's rows it was read as; the fingerprint layer finds a stored row by those as well as by its own, and the lowest free ordinal counts them as used. Reason: a merge into a posted row keeps that row's fingerprint, and a `Merged` answer deletes the row that held the other; the row is then same source for the merging file's profile (decision 30), so its next file found nothing by fingerprint, could not merge loosely, and created the purchase again, asking only when the row lay inside its days (review focus 2). Raw records already go with their batch's undo and move with an answer, so the aliases need no table of their own.

## Problems found in the design or roadmap

1. **Order of 2.10 and 2.11.** `docs/plan.md` lists "2.10 Transfers and deferred-debit cards" before "2.11 Exchange rates", but a cross-currency transfer cannot be judged without the rate lookup. This plan keeps both numbers and moves only the cross-currency part into 2.11b, which fits 2.11's own words "From the owner's own transfers".
2. **Section 5.4 leaves out things stage 2 must call.** 2026-12-17: stages 0 and 1 are built, and each task now names what it uses as it stands: `Passphrase::check_strength` and the crate-internal `expose`, `VaultSession::reauth_at` and the crate-internal `Reauth::check` (task 2.13 adds these four to 5.4); `KdfParams::FLOOR` and `create_at` (test vaults); `db::MIGRATIONS` and `map_sqlite`; `LogCode::as_str`; the CLI's `Common`, `checked_paths`, `unlock` and `Action`; the generator's `rng`, `names`, `accounts` and `tree` modules (section 5.7 still gives no signatures).
3. **"Replaced" against "never altered".** Design 11.1: "A pending item is replaced when its posted version arrives." Design 12: "Original descriptions are never altered." Both cannot hold for one row if the bank words the posted version differently. This plan keeps the row and its first description, updates the cleaned description, and keeps the posted wording in the raw record.
4. **Loose matching as written loses repeat purchases.** Design 11.1: "a loose match: same account, same amount, dates within 7 days, and descriptions sharing most of their words. Only when exactly one candidate remains does it merge automatically." A weekly identical purchase in an overlapping file has exactly one such candidate (last week's) and would be merged away. Decision 13 narrows the layer. 2026-12-17: also when last week's row was read in another format; decision 13's dated line.
5. **"byte-for-byte equal".** Roadmap 2.9: "import then undo leaves the database byte-for-byte equal in content to before." The batch row must remain to carry "undone-at" (design 12), and the log gains entries. The test compares every table except those two.
6. **Deferred-debit link has no second row.** Design 12 gives a transaction a "transfer partner", and 11.1 says the card's "purchases and the monthly settlement are not counted twice", but no bank file contains a card-side settlement entry to be the partner. Decision 19 creates one; whether real French card exports carry such a line is unknown until stage 3's layout samples (check 2).
7. **Cross-currency review items.** The rule as given to this plan ("needs a stored rate within 7 days and an implied rate within 3 percent of it, otherwise it is a review item") would, read literally, raise a question for every pair of opposite-sign rows in the two currencies within five days. Decision 21 limits it.
8. **Command names.** Roadmap 2.15 lists "`croesus import | undo | export | layout-sample | rates`"; this plan was told to build `croesus import undo`, and also needs `account add` and `review`, which the roadmap line omits. Design 9.7 allows only "import, backup, restore, recover, rotate and verify" on a real vault, so on a real vault `import` can work only once stage 3's app has created an account.
9. **`just` only.** Section 1 says "`just` targets are the only way anything is run", while each step here needs to run one test file; the steps use `cargo test --locked` filters for that and `just` for everything else. If that is not acceptable, add a `just test-one <args>` target in task 2.1.
10. **Section 4's library table.** 2026-12-17: `serde_json` came with stage 1 and is in the table; `quick-xml` is in the table but this stage does not use it; the table names `toml` 0.9.8 while `Cargo.lock` already holds 1.2.3, which this plan takes, so task 2.1 corrects the row.
11. **Stage 1's pinned database version.** 2026-12-17: the pin is `number_of_upgrade_files_is_pinned` in `crates/core/tests/vault_versions.rs` (`database_versions_are_pinned` beside it pins SQLCipher and SQLite); tasks 2.2, 2.9a and 2.11a raise it to 2, 3 and 4. Stage 1's migration tests count `MIGRATIONS.len()` and number their test file past the last, so they need no change; `fixtures/vault-v1` is the only database on which the real upgrade files run over data, and task 2.2 tests it, snapshot included.
12. **Module name `time`.** Roadmap 2.1 names the file `time.rs`, which gives the crate a module with the same name as the `time` library; inside the crate the library must then be written `::time` wherever the module is in scope (stage 1's `settings.rs` and `vault/` write `use time::…` in their own modules, where the local module is not in scope, and are unaffected).
13. **A real-size file and the layout sample.** 2026-12-17: design 9.9 asks for "the same layout, every value regenerated". Regenerating a whole 2,000-line export against every 4-character window of every line cannot be done reliably, and the builder needs the layout, not the bulk; a sample keeps the first 220 and last 10 lines (200 records) and its record says how many it left out (decision 23).
14. **"Replaced when its posted version arrives" and the same amount.** 2026-12-17: design 11.1 replaces a pending item by its posted version, but every match layer needs the same amount, and a hold, a tip or a fuel pre-authorisation changes it. Such a pair becomes a question (decision 31), and answering `Merged` gives the pending row the posted amount.
15. **A side-by-side preview on a terminal.** 2026-12-17: design 9.9 asks the layout-sample tool to show "a side-by-side preview before saving", and design 17 asks the owner to "send the result". On a terminal the original column is one copy away from the conversation, so the command shows it only with `--show-original` and ends by saying what to send (decision 35); stage 3's app (task 3.6) shows the two columns on screen, where nothing is copied as text.

## Self-review

| Requirement (design section) | Task |
|---|---|
| 9.6 export on demand: one CSV per kind of record and a Beancount journal; secrets, raw service responses and logs never exported | 2.13 |
| 9.6 bundle encrypted by default in a standard open container; plain needs an explicit choice and the passphrase | 2.13 (age; `PlainExportAcknowledged`; a `&Reauth` the export checks itself) |
| 9.6 warning text, save dialog opened by the core, synced-folder warning; backups | not covered here: stage 3, task 3.12 (backup core: stage 1, task 1.8) |
| 9.7 real vault: only import (of this stage's commands); nothing printed unless asked | 2.15 (`Action::InventedOnly` in stage 1's rules, `stage_2_commands_refuse_a_real_vault_and_change_nothing`; `--show-values`) |
| 9.7 passphrase from a prompt only; cannot run while the app has the vault open | not covered here: stage 1, tasks 1.6 and 1.10 (reused unchanged) |
| 9.7 networking off unless enabled | nothing in this stage opens a connection; the network module is stage 3, task 3.10 |
| 9.9 layout sample: same layout, every value regenerated, side-by-side preview before saving | 2.14 (other scripts, OFX identifiers, real-size files), 2.15 |
| 9.9 safe diagnostic: stage, profile, type and shape of each field, no values | 2.14; the "copy" button is stage 3, task 3.6 |
| 9.9 credit-report layout description | not covered here: stage 8, task 8.2 |
| 9.9 every fixture reproducible by the generator or listed by the layout-sample tool | 2.3; 2.15 (the record line) |
| 11.1 read into raw records keeping every original field | 2.4, 2.5, 2.6, 2.9a (`raw_records`) |
| 11.1 normalise into amount, currency, dates, description | 2.1, 2.7 |
| 11.1 match in three layers; merge on exactly one candidate; same file never merges; pending replaced by posted | 2.8, 2.9a |
| 11.1 enrich with payee and category | not covered here: stage 3, task 3.5 (rows get the Uncategorised split) |
| 11.1 review queue for anything uncertain | 2.9a, 2.10, 2.11b |
| 11.1 transfers between own accounts linked; deferred-debit card is its own account and its settlement is not counted twice | 2.2 (account fields), 2.10, 2.11b |
| 11.1 thresholds are defaults the owner can adjust | 2.8 (`Settings`); the screen is stage 3 |
| 11.1 manual entry feeds the same steps | 2.12 |
| 11.2 CSV by profiles; unknown layout gets a mapping, never a guess | 2.4, 2.9a (saved mappings); the mapping screen is stage 3, task 3.6 |
| 11.2 OFX and QFX, both forms, bank and card, closing balance as a cross-check; QIF best effort | 2.5, 2.9a; 2.6 |
| 11.2 PDF statements stored as documents; profiles for the owner's banks | not covered here: stage 7, task 7.2; stage 3, tasks 3.13 and 3.14 |
| 11.5 stored amounts never converted; conversion at display time from a local table | 2.11a, 2.11b (`cross_currency_pair_links_and_adds_a_transfer_rate`) |
| 11.5 table filled from own transfers, manual entry, the central bank's file dropped in | 2.11b, 2.11a |
| 11.5 no rate within seven days: none returned, never guessed | 2.11a (`lookup_…`); showing both currencies is stage 3, task 3.7; the download is stage 4, task 4.8 |
| 12 whole numbers of the smallest unit with a currency code; no floating point | 2.1, 2.11a |
| 12 institutions, accounts, transactions, splits, minimal categories, exchange rates, import batches, raw records, import profiles | 2.2, 2.9a, 2.11a, 2.4; connections are stage 4, task 4.2; payees, aliases, rules and the full category list are stage 3, task 3.5; items are stage 7 |
| 12 one currency per account; every transaction has a split; original never altered; every import undoable | 2.2, 2.9b, 2.11b |
| roadmap 2.2: the invariant check after every import and inside `vault verify` | 2.2 (`ledger::verify`), 2.9a, 2.15 |
| 14 unit tests for parsers and matching; one sample file per layout and format; malformed input for file readers | 2.1, 2.3 to 2.8 |
| 14 no plaintext on disk: marker search | 2.15 (import cycle); the full cycle with viewing is stage 3, task 3.11 |
| 14 storage, network, connector, interface, Mac and hands-on tests | not covered here: stages 1, 3 and 4, as `docs/plan.md` section 9 lists |

- Forbidden phrases found: none.
- Names checked against `docs/plan.md` section 5: `Currency { Usd, Eur }` with `code()`, `Money { minor, currency }`, `time::Date` stored as `YYYY-MM-DD`, UTC instants as RFC 3339 text, `AccountId(i64)`-style ids, `VaultSession::conn()`, `conn_mut()`, `reauth()`, `Reauth`, `Passphrase::new`, `vault::create` and `vault::unlock`, `Error::code()`, `log::record(conn, LogCode, &[i64])`, migrations `0002` to `0004` after stage 1's `0001`, `CANARY-` markers, `just fixtures`, `just fixtures-check`, `just ci`. 2026-12-17: every name, signature, error code and test name this plan takes from stages 0 and 1 was checked again against their code (`crates/core/src/{error,log,settings}.rs`, `crates/core/src/vault/`, `crates/core/tests/`, `crates/cli/src/`, `crates/cli/tests/`, `crates/fixturegen/src/`), and the library versions against `Cargo.lock` and crates.io. One addition to section 5.2 (`just bean-check`) and four to 5.4 (task 2.13) are made in their tasks.
- Each Review Focus test is present in its task: item 1 in 2.4 (six tests), item 2 in 2.8 (four), 2.9a (three) and 2.9b (one), item 3 in 2.1 (six) and 2.6 (one), item 4 in 2.8 (one) and 2.9a (two), item 5 in 2.14 (five) and 2.15 (one), item 6 in 2.15 (one). 2026-12-17 (review of tasks 2.8 to 2.9b): item 2 gains six tests and item 4 two, listed under the items.
- Line count: 1,557 when written; about 1,670 after the 2026-12-17 revision, and about 1,760 after the review of that revision, the difference being the tests both reviews asked for. That is over the 600 to 1,100 aimed for. About 580 lines are test code, 185 are signatures and 160 are exact file contents (three table files, the profile form, the fixture layouts, one `just` target); no step holds a function body. If the plan must shrink, the tests that the Review Focus does not name are the part to cut.
