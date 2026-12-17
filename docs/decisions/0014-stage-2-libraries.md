# 0014 — Stage 2 libraries, and stage 2's changes to the vault module

- **Date:** 2026-12-17
- **Stage and task:** 2.1; tasks 2.2, 2.9a, 2.11a and 2.14 add a dated line
  when they change the vault module
- **Status:** decided

## What was decided

- **2026-12-17, task 2.1. Four libraries are adopted for the import and
  export code, in `croesus-core` only**: `csv` 1.4.0, `encoding_rs` 0.8.44,
  `toml` 1.2.3 (no default features; features `parse` and `serde`) and `tar`
  0.4.46 (no default features). Versions live in `[workspace.dependencies]`,
  as in stage 1 (note 0011). `quick-xml` is not adopted in this stage: the
  OFX reader is written in the core (stage 2 plan, decision 25).
- **2026-12-17, task 2.1. `toml` is 1.2.3, not 0.9.8** as `docs/plan.md`
  section 4 had it: 1.2.3 is the version `Cargo.lock` already held (under
  `tauri`'s build tools), so the core adds no second copy. Section 4's row is
  corrected.
- **2026-12-17, task 2.1. `tar` stays at 0.4.46**, not 0.4.47
  (2026-12-14T18:30:50Z, too young before 2026-12-28): the advisory database
  holds no advisory that 0.4.47 fixes, so there is no security exception.
- **2026-12-17, task 2.1. The stage plan's expected failure text is
  corrected** (task 2.1, step 3): Rust 1.97 reports a test that builds
  `Money { … }` or `NumberFormat { … }` with braces as `cannot find struct,
  variant or union type`, not `cannot find type`; the other names fail as the
  plan said (`cannot find function`, `cannot find type`).
- **2026-12-17, task 2.1. `Money` also derives `Copy`, `PartialEq` and
  `Eq`**: its methods take `self` by value and both fields are `Copy`; later
  tasks compare amounts. Two tests were added beside the plan's
  (`currency_codes_round_trip`, `text_forms_names_and_day_counts`: the text
  forms, the nine format names in order, and six fraction digits for an
  instant).
- **2026-12-17, task 2.1. A minus in front of a currency mark (`-$12.34`)
  goes to review** as `amount.malformed`: the plan's rule 2 looks for a mark
  only at the two ends of the cell, and rule 3 then leaves `$12.34`. It is
  read as the rules say, not guessed; if a layout sample shows such cells, a
  profile field adds the reading (as the plan's decision 2 says for a leading
  `+`).
- **2026-12-17, task 2.2. The vault module changes in one place**:
  `crates/core/src/vault/db.rs` lists `Migration { number: 2, name:
  "ledger" }` after `0001` in `MIGRATIONS`, and nothing else in `vault/`
  changes. `crates/core/migrations/0002_ledger.sql` is the stage plan's text,
  byte for byte. The vault does not depend on the ledger: `ledger::verify`
  calls `VaultSession::verify`, then `check_invariants` (stage 2 plan,
  decision 27). The database version pinned in
  `crates/core/tests/vault_versions.rs` is now 2. Checked on 2026-12-17 with
  `rusqlite` 0.43.0 (SQLCipher 4.20.0, SQLite 3.54.1): each trigger's refusal
  arrives as `SqliteFailure` with the code `ConstraintViolation` and the
  message the trigger raised; deleting a transaction still removes its last
  split through the cascade; `fixtures/vault-v1` (database version 1)
  upgrades to version 2 after stage 1's snapshot, and the vault checks and
  the ledger rules then pass. Stage 1's migration, backup and rotation tests
  run the new file unchanged.
- **2026-12-17, task 2.2. Builder choices in the ledger code**:
  `from_sqlite` turns a trigger's text into its variant only when SQLite's
  code is `ConstraintViolation`, so the same text under another code stays
  `database.failed`; `insert` and `set_splits` write inside a savepoint of
  the caller's transaction, so a write that fails after its checks (a
  category that does not exist, a fingerprint already used) leaves nothing
  of itself; `check_invariants` adds the split amounts in Rust with
  `checked_sum`, because SQLite's `sum` fails the whole query on overflow,
  and a sum that does not fit is listed under `split_sum`; an empty
  `number_last4` is `ledger.account_number` like one of five characters (the
  table's check refuses both); a settling account that does not exist is
  `ledger.account_not_found`; `ledger.invariant` prints the code alone, the
  ids staying in the report it carries; the id types, the stored enums and
  `Currency` are bound and read by `rusqlite` as their whole number or their
  stored text (other text reads as `database.failed code=-1`).
- **2026-12-17, task 2.2. The stage plan's expected failure text is
  corrected** (task 2.2, step 2): with `tests/support/mod.rs` written beside
  the tests, Rust 1.97 reports `unresolved import croesus_core::ledger` and,
  for the longer paths, `cannot find ledger in croesus_core`. Tests added
  beside the plan's: the stored texts of the enums; an account read back
  whole, closed, found by name; a number of four characters that are not
  four bytes; a settling account that does not exist; a failed write that
  leaves nothing; the error codes that are not the triggers'; an overflowing
  split sum, a pair across two accounts and an upper-case `SETTLEMENT:`
  prefix in the invariant check.
- **2026-12-17, task 2.3. The stage plan's expected failure text is
  corrected** (task 2.3, step 2): with `mod bank;` declared and
  `bank/mod.rs` holding only the tests under `use super::*;` and
  `use crate::rates::rate_file;`, Rust 1.97 reports `cannot find function
  bank_files in this scope` and `unresolved import crate::rates`, not only
  that `bank_files` is not defined. Step 5's `git add` gains
  `docs/decisions`, which holds this line and the generator's. The vault
  module does not change and no dependency changed; the generator's own
  choices for the bank files and the rate file are in note 0007. Tests added
  beside the plan's: the Windows-1252 encoder and the amount forms; every
  family keeps the scenario rules (unique ids, amounts shared only by the
  twins and the weekly pair, the markers' days, the épicerie, income, the
  settlement and the running totals it avoids); each file holds the rows the
  scenario gives its period, as `expected.json` counts them; the rate file's
  weekdays, its fixed day and its gap.
- **2026-12-17, review of tasks 2.1 to 2.3. Task 2.1's check of whether each
  repository is archived is still open**, not done: GitHub refused this
  session the four repositories (below, "Why"), and recent commits do not
  rule out a repository archived since its last commit. The step had been
  ticked as if complete; the stage plan now keeps that part as an unticked
  line under task 2.1's step 1. Following AGENTS.md ("Network access"), the
  refusal is not worked around and the owner is asked either to enable read
  access for `BurntSushi/rust-csv`, `hsivonen/encoding_rs`, `toml-rs/toml`
  and `composefs/tar-rs`, or to open their four pages and say whether any
  shows the archived banner. Fallback until then: the four crates stay
  adopted on the releases, tags and commits read. The answer is added here
  as a dated line; an archived repository means its crate is reconsidered,
  with a note, before task 2.4 (`csv`, `encoding_rs`, `toml`) or task 2.13
  (`tar`) relies on it.
- **2026-12-17, task 2.4. The archived check is still open as task 2.4
  starts to rely on `csv`, `encoding_rs` and `toml`.** Asked once more
  through GitHub's interface for programs for the first three repositories:
  the same refusal, not worked around. No answer from the owner yet, so the
  fallback above applies and the three stay in use; if one turns out to be
  archived, it is reconsidered with a note before stage 2 closes.
- **2026-12-17, task 2.9a. The vault module changes in one place again**:
  `crates/core/src/vault/db.rs` lists `Migration { number: 3, name:
  "import" }` after `0002` in `MIGRATIONS`, and nothing else in `vault/`
  changes. `crates/core/migrations/0003_import.sql` is the stage plan's
  text, byte for byte (raw records, import change rows, the review queue
  and saved mappings). The database version pinned in
  `crates/core/tests/vault_versions.rs` is now 3. Stage 1's migration,
  backup and rotation tests and `fixtures/vault-v1`'s upgrade run the new
  file unchanged and pass. No library is added; the import code uses
  `serde_json` (stage 1) to write raw records' fields. The builder's
  choices for the batches and the review queue are in note 0017.

## Crates

Publication times as the crates.io index gave them on 2026-12-17
(`just lock-report`).

| Crate | Exact version | Published | Licence | Why |
|---|---|---|---|---|
| `csv` | 1.4.0 | 2025-10-17T13:56:07Z | Unlicense/MIT | Reading bank CSV files (task 2.4); writing the export's CSV files (task 2.13) |
| `encoding_rs` | 0.8.44 | 2026-10-30T14:56:20Z | (Apache-2.0 OR MIT) AND BSD-3-Clause | Decoding Windows-1252 bank files (task 2.4) |
| `toml` (no default features; `parse`, `serde`) | 1.2.3+spec-1.1.0 | 2026-11-25T01:44:12Z | MIT OR Apache-2.0 | Reading import profiles (task 2.4); already in the lock |
| `tar` (no default features) | 0.4.46 | 2026-05-18T19:12:11Z | MIT OR Apache-2.0 | The export bundle (task 2.13) |

## Why

Design 10.3 marks `csv` and `encoding_rs` "not verified": the builder
confirms each is maintained before adopting it. What was read on
2026-12-17, for all four:

- **crates.io** (the crate's record, `https://crates.io/api/v1/crates/<name>`):
  `csv`'s newest release is 1.4.0 (2025-10-17); `encoding_rs`'s 0.8.44
  (2026-10-30, after 0.8.43 the same day and 0.8.42 on 2026-09-24); `toml`'s
  1.2.3 (2026-11-25, after 1.2.2 on 2026-11-21); `tar`'s 0.4.47
  (2026-12-14, too young), then 0.4.46. None of the locked versions is
  yanked.
- **The repository on github.com**, through `git` (the address crates.io
  gives: `BurntSushi/rust-csv`, `hsivonen/encoding_rs`, `toml-rs/toml`,
  `composefs/tar-rs`): each holds the tag of the locked release (`1.4.0`,
  `v0.8.44`, `toml-v1.2.3`, `0.4.46`), and the last commit on its default
  branch is recent: 2026-08-04, 2026-11-18, 2026-12-16 and 2026-12-11. `tar`
  moved from its first author's account to the `composefs` organisation;
  crates.io names the new place. Whether a repository is marked archived is
  shown only on its web page and in GitHub's interface for programs, and both
  answered "access to this repository is not enabled for this session" for
  all four (asked again on 2026-12-17 during the review, the interface for
  all four and the web page for `csv`: the same answer), so
  the archived mark itself was not read. **That check is still open** (the
  dated line above): a branch with commits since August and a release since
  May is what was read, and it shows recent work but not that none of the
  four has been archived since its last commit.
- **Advisories** (the RustSec database as `cargo audit` fetched it,
  last commit 2026-12-16): none for `csv`, `csv-core`, `encoding_rs`, `toml`
  or any package below them. `tar` has four, all fixed before the locked
  version: RUSTSEC-2018-0002 (from 0.4.16), RUSTSEC-2021-0080 (from 0.4.36),
  RUSTSEC-2026-0067 and RUSTSEC-2026-0068 (from 0.4.45).

`tar` loses its default feature `xattr`: the export writes plain files
with fixed modes and times (task 2.13) and needs no extended attributes.
`toml` loses `std` and `display`: profiles are read, never written by the
library (an owner-made mapping is stored as the text that was read, task
2.9a).

## Task 2.1: what the lock gained

`Cargo.lock` went from 540 packages to 549 (9 new; none removed or moved),
exactly the nine the stage plan foresaw. `cargo fetch` chose nothing younger
than 14 days: `just guards` printed no `try:` line and no version was moved
back. `just audit` ended `advisories ok, bans ok, licenses ok, sources ok`;
`cargo audit` found no vulnerability and printed the same two warnings as in
stage 1 (`basic-toml` 0.1.10, RUSTSEC-2026-0374; `chrono` 0.4.45,
RUSTSEC-2026-0543; both unmaintained, neither under the new crates), not
silenced. No licence was added to `deny.toml`.

| Package | Version | Published | Licence |
|---|---|---|---|
| core_detect | 1.0.0 | 2021-05-09 | MIT/Apache-2.0 |
| csv | 1.4.0 | 2025-10-17 | Unlicense/MIT |
| csv-core | 0.1.13 | 2025-10-17 | Unlicense/MIT |
| encoding_rs | 0.8.44 | 2026-10-30 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| filetime | 0.2.30 | 2026-11-16 | MIT/Apache-2.0 |
| multiversion_no_op | 1.0.0 | 2026-07-30 | Apache-2.0 OR MIT |
| ryu | 1.0.23 | 2026-02-08 | Apache-2.0 OR BSL-1.0 |
| simdutf8 | 0.1.5 | 2024-09-22 | MIT OR Apache-2.0 |
| tar | 0.4.46 | 2026-05-18 | MIT OR Apache-2.0 |

Already in the lock and now also used by the core: `toml` 1.2.3 with
`toml_parser`, `toml_datetime`, `serde_spanned` and `winnow`; `serde_core`,
`itoa` and `memchr` (under `csv`); `cfg-if`, `scopeguard` and, at build
time, `rustversion` (under `encoding_rs`); `libc` 0.2.191 (under `tar` and
`filetime`). `core_detect` is in the Linux tree of the core but not in the
Mac (`aarch64-apple-darwin`) tree.

## Keys and network

None of the four is used by the vault module, and none opens a connection;
`just guards` passes (`check-net-boundary.sh` looks at the core's whole
graph). The readers see bank files, which are the owner's data but not
secrets; the export (task 2.13) hands `tar`'s output to `age`, which stage 1
already uses. `filetime` sets file times when `tar` unpacks an archive; this stage only
writes archives.

## What else was considered

- `quick-xml` (in section 4, looked up only): not adopted; the OFX reader is
  a small tokenizer in the core (stage 2 plan, decision 25).
- `toml` 0.9.8, as section 4 had it: a second copy beside the 1.2.3 already
  locked.
- `tar` 0.4.47: younger than 14 days and not a security fix.

## What changes because of it

The root `Cargo.toml` (four `[workspace.dependencies]` lines),
`crates/core/Cargo.toml`, `Cargo.lock`, and the row of `docs/plan.md`
section 4 (now two rows: the four crates locked, `quick-xml` still looked up
only). The owner sees nothing.

Task 2.2: `crates/core/src/vault/db.rs` (the list of migrations), the new
`crates/core/migrations/0002_ledger.sql`, and the pinned database version in
`crates/core/tests/vault_versions.rs`. A vault opened by this build is
upgraded to database version 2, after the snapshot stage 1 takes before
every upgrade. No dependency changed.

Task 2.3: nothing here changes. The generator writes `fixtures/bank/` and
`fixtures/rates/` (note 0007); `fixtures/manifest.json` lists them. No
dependency changed.
