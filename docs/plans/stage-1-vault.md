# Stage 1 — Encrypted vault: implementation plan

> **For whoever builds this, human or AI, in any tool.** Work through the tasks in order, one at a time. Steps use checkbox (`- [ ]`) syntax; tick each as you finish it, and tick the matching box in `docs/plan.md` when a task is done. Read `AGENTS.md` first.

**Goal:** Deliver the encrypted vault (keys, header, database, documents, backup, restore, rotation) behind the interface in `docs/plan.md` section 5.4, with a command-line tool over it and a security review.

**Architecture:** Everything lives in `crates/core/src/vault/`. A random data key is wrapped twice (passphrase, recovery key) in a plain header file; sub-keys derived from it open a SQLCipher database, check the header and sign backup manifests; documents are `age` files tied to database rows. Every change that replaces more than one file is built in a sibling folder and swapped in, so an interruption leaves the old state or the new one.

**Tech Stack:** Rust 1.97.0; `rusqlite` =0.43.0 (`bundled-sqlcipher`, `backup`; SQLCipher 4.20.0 community, SQLite 3.54.1); `argon2` =0.6.0 and `chacha20poly1305` =0.11.0, both with `zeroize`; `sha2` =0.11.1 (with `zeroize` in the core); `rand` =0.10.4; `zeroize` 1.9.2; `zxcvbn` 3.1.1; `unicode-normalization` 0.1.26; `serde` 1.0.228; `thiserror` 2.0.21; `clap` 4.6.10; `rpassword` 7.5.5; `tempfile` 3.27.0 (tests); `time` 0.3.55.
`age` is locked at =0.13.0 and not at section 4's =0.12.1, which `just audit` refuses (problem 15). Not in section 4, each with its version chosen under the 14-day rule, with a decision note: `hmac` (with `zeroize`), `serde_json`, `libc`, `blake2` (only to turn on its `zeroize`), and since the security review `poly1305` (likewise). `hkdf` is not used: HKDF-SHA256 is two HMAC calls in `wrap.rs`, so that its intermediate key can be wiped (note 0010). The table under "Dependencies" below gives the exact line, the reason and the version seen on 2026-12-11 for every crate.

**Spec:** `docs/design.md` sections 9.1 to 9.3, 9.6 (backup), 9.7, 9.8 (database source check), 14 (storage rows); `docs/plan.md` section 7, stage 1.

## Global Constraints

- Never put real financial data, real exports, real reports or real keys into the repository, a cloud session, a test file, a prompt or a log (design 9.9). The repository is **public**.
- Build and test only against invented data and the services' test modes.
- Development and debug builds, the test server and every automated test open only vaults marked as invented.
- The app writes no sensitive data to disk unencrypted. The only exception is an export the owner explicitly asks for in plain form.
- Only `core::net` may open a connection.
- Error messages and logs carry codes, field names and internal row numbers. They never carry amounts, descriptions, merchants, account numbers or secrets.
- Argon2id floor: 64 MiB, 3 passes, 4 lanes. Never the library defaults.
- Calibrate to 0.5–1 second, raising memory first, passes second.
- Floor and ceiling are checked at every unlock before any work is done.
- Idle lock: default 5 minutes, maximum 30. Sleep and screen lock always lock.
- Passphrases are normalised to NFC before use.
- Exact versions are committed. Installs refuse to change them. Package install scripts are off. Build steps are pinned to exact revisions.
- A new version is adopted only after it has been public for 14 days, except a security fix, which is adopted at once with a note.
- Any change to locked versions, the host list, interface permissions, the vault or network modules, or the build workflows needs a dated note in `docs/decisions/`. The automated checks fail without one.
- `just` targets are the only way anything is run.
- The owner is not a programmer. Anything said to them is in plain language.
- Do not create a pull request unless the owner asks for one.

Everything else in docs/plan.md section 1 also applies.

## Review Focus

1. **Typing the secret differently** (`docs/plan.md` section 6, item 4). An accented passphrase typed on another keyboard, or a recovery key typed in lower case, with spaces, or with `O` for `0`, unlocks; a mistyped group is named by number.
   Pinned by 1.1a `two_keyboard_forms_give_the_same_passphrase`, 1.6b `unlock_accepts_the_other_keyboard_form`, 1.4 `forgiving_input_parses` and `one_wrong_character_names_its_group`.
2. **Interruption** (section 6, item 3). Power lost while the header is written, during rotation, backup, restore or a database upgrade leaves a vault that opens in the old state or the new one, and a repair that was itself cut short can still be finished.
   Pinned by 1.3b `interrupted_write_leaves_a_loadable_header`, 1.5a `interrupted_migration_rolls_back`, 1.6a `interrupted_swap_ends_old_or_new` and `repair_finishes_a_roll_back_that_was_cut_short`, 1.8a `interrupted_backup_leaves_no_final_folder`, 1.8b `restore_interrupted_at_each_point_leaves_old_or_new` and `interrupted_upgrade_opens_in_the_old_state`, 1.9 `rotation_interrupted_at_each_point_leaves_one_working_vault`, and across all of them by 1.11a `every_fault_point_leaves_a_vault_that_opens`.
3. **Restoring the wrong or a damaged backup.** A backup with one changed byte, a missing file, or a passphrase that does not fit is refused before anything on disk changes; the state before a restore is always kept, also when the present vault is itself damaged.
   Pinned by 1.8b `restore_refuses_damaged_backup_and_changes_nothing`, `restore_with_wrong_passphrase_changes_nothing`, `restore_over_same_passphrase_vault_backs_it_up_first`, `restore_over_other_passphrase_vault_sets_it_aside`, `restore_over_a_damaged_vault_sets_it_aside`.
4. **Two programs at once.** The command-line tool run while the app holds the vault gets `vault.in_use` and changes nothing, not even a leftover file inside the folder.
   Pinned by 1.6b `second_holder_is_refused` and 1.10 `second_process_gets_in_use`.
5. **Data escaping in plain form.** Error text, standard error, crash output, temporary folders and backups never hold a marker string, a passphrase or the text `SQLite format 3`, and every file the vault writes is readable by the owner only.
   Pinned by 1.5a `wrong_key_prints_nothing_to_standard_error`, 1.6b `create_then_unlock_round_trip` (file modes), 1.6c `error_text_never_contains_a_marker`, 1.10 `a_crash_prints_only_a_code_location`, 1.11a `no_marker_reaches_disk_in_plain_form`.

## File Structure

| File | Responsibility |
|---|---|
| `crates/core/src/error.rs` (create) | `Error`, `Result`, `code()` in the section 5.3 shape, with every variant this stage needs |
| `crates/core/src/vault/mod.rs` | Public surface: `VaultKind`, `VaultId`, `VaultPaths`, `create`, `unlock`, `recover`, `test_recovery_key`, `peek`, the module list and re-exports |
| `crates/core/src/vault/secret.rs`, `crates/core/src/vault/passphrase.rs` | Wiped byte arrays, operating-system randomness, hex; `Passphrase`: NFC, strength floor, six-word generator |
| `data/wordlists/eff_large_wordlist.txt`, `data/wordlists/README.md` | The EFF large word list; its source, hash and licence note |
| `crates/core/src/vault/kdf.rs`, `crates/core/src/vault/wrap.rs` | `KdfParams`, floor and ceiling, Argon2id, calibration; sub-keys, key B, associated data, wrapping the data key |
| `crates/core/src/vault/header.rs` | `vault.json`: format, header check, atomic write, fallback load |
| `crates/core/src/vault/fsutil.rs`, `crates/core/src/vault/fault.rs` | Private, flushed file and folder operations; named failure points for tests (debug builds only) |
| `crates/core/src/vault/recovery.rs` | `RecoveryKey`: display form, check characters, forgiving input |
| `crates/core/src/vault/db.rs`, `crates/core/migrations/0001_vault.sql` | Opening the encrypted database, explicit settings, upgrades, identity cross-check, encrypted copies |
| `crates/core/src/settings.rs`, `crates/core/src/log.rs` | Settings rows; log rows (section 5.3) |
| `crates/core/src/vault/lockfile.rs`, `crates/core/src/vault/swap.rs` | One holder at a time (`vault.lock`, the swap lock); staged folder swap and repair of an interrupted one |
| `crates/core/src/vault/session.rs` | `VaultSession`, `Reauth`, passphrase change, recovery-key replacement, `verify` |
| `crates/core/src/vault/documents.rs`, `crates/core/src/vault/backup.rs` | The document key and `DocumentStore` (one `age` file per document, tied to its row); backup, verify, describe, list, restore, delete |
| `crates/core/src/vault/rotate.rs`, `crates/core/src/vault/process.rs` | Key rotation; memory dumps off and the check that they are |
| `crates/core/src/vault/testkit.rs`, `crates/core/src/vault/testdata/header-k.json` | Shared test values and helpers (test builds only) |
| `crates/cli/src/main.rs` (modify), `crates/cli/src/vault_cmd.rs` | `croesus vault …` through `clap`; `--version` unchanged |
| `crates/cli/tests/common/mod.rs`, `crates/cli/tests/vault_cli.rs`, `crates/cli/tests/vault_leak.rs`, `crates/cli/tests/version.rs` (modify) | The helper that runs the real binary; end-to-end tests; the marker search; the changed text for an unknown argument and for one that is not text |
| `crates/core/tests/vault_interruption.rs`, `crates/core/tests/vault_fixture.rs`, `crates/core/tests/vault_versions.rs` | Fault matrix; the Linux-made fixture opens; pinned database versions and provider (and, since the security review, the `zeroize` features) |
| `crates/fixturegen/src/vault_fixture.rs`, `crates/fixturegen/tests/vault_fixture.rs`; `main.rs`, `manifest.rs`, `tree.rs` under `crates/fixturegen/src/` (modify) | The subcommand that makes an invented vault; the manifest and README learn to keep the committed vault |
| `fixtures/vault-v1/`, `fixtures/vault-v1.recovery-key.txt`; `fixtures/manifest.json`, `fixtures/README.md` (regenerated) | The committed invented vault, made once on Linux |
| `Cargo.toml`, `crates/*/Cargo.toml`, `Cargo.lock`, `crates/core/src/lib.rs` (modify) | Dependencies; optimised hashing in test builds; module declarations |
| `deny.toml`, `docs/decisions/young-versions.txt` (modify) | One licence exception for the bundled database source; one security-fix version younger than 14 days (`p521`; `serde_json` 1.0.157 is already excepted by note 0005) |
| `justfile` (modify) | `test` runs one ignored test alone (1.5a); `fixtures-check` keeps the committed vault; new target `db-source-check` |
| `.github/workflows/mac-build.yml` (modify) | The Mac makes a vault; a Linux job opens it |
| `docs/decisions/0010-vault-format-and-behaviour.md`, `0011-stage-1-dependencies.md`, `0012-vault-fixture.md`, `0013-stage-1-security-review.md` | The stage's three decision notes and the review record |
| `docs/progress.md`, `docs/plan.md`, `README.md` (modify) | Progress entries; ticked boxes, section 4 and 5.2 rows; status line |

**Used by every task.**

- **From stage 0** (read in `docs/plans/stage-0-foundations.md`): there is no `crates/core/src/error.rs` and no `thiserror` yet (task 1.1a creates both); `croesus` and `croesus-fixturegen` read their arguments by hand (task 1.10 brings `clap` to `croesus`; the generator stays hand-parsed, task 1.11b); the workspace lint is `unsafe_code = "deny"`; exact versions live in `[workspace.dependencies]` of the root `Cargo.toml` and a crate takes one with `name = { workspace = true }`; `just ci` is `lint test guards audit fixtures-check`; decision notes `0002` to `0009` exist.
  Stage 0 task 0.9 asks its builder to correct a paragraph "Assumed from stage 0" in this file: that is this paragraph, already corrected. Where one of these facts is not so, fix this plan in the same commit (plan section 2, rule 8).
- **Before each commit step** run `just ci`; it must pass. `just guards` fails a change to `crates/core/src/vault/`, `Cargo.lock`, `deny.toml` or a workflow that comes without a note added or changed in `docs/decisions/`. This stage keeps three notes, each to a page (numbers assume `0010` is the next free one; if it is not, shift them all): `0010-vault-format-and-behaviour.md` and `0011-stage-1-dependencies.md` (both created in 1.1a) and `0012-vault-fixture.md` (created in 1.11b).
  Each line under "Decisions made in this plan" names its note and task in brackets: copy it into that note, dated, in that task's commit. A commit that touches a watched path and has no such line appends one dated line to `0010` instead (`<date>: task 1.x, <what the commit added>`).
- **Dependencies.** A task whose Files block names a crate adds that crate's line from the table to `[workspace.dependencies]` in the root `Cargo.toml`, and `name = { workspace = true }` to the manifest named (under `[dev-dependencies]` where the table says "dev"). Then, every time:
  1. Run `cargo fetch` once without `--locked`, so `Cargo.lock` takes the new packages.
  2. Run `just guards`. For every `try:` line run the printed `cargo update -p NAME@VERSION --precise OLDER`; repeat until no `try:` line is left. (Ran on the whole table with a cutoff of 2026-12-02T16:29:14Z: 22 versions moved back, one of them only on the second pass.)
  3. `p521` 0.14.1 is expected to fail, a security fix younger than 14 days until 2026-12-24T00:52:03Z (it arrives with `age`). Before that time add the line `cargo p521 0.14.1 0011` to `docs/decisions/young-versions.txt` and give the advisory numbers from the table in note `0011`. `serde_json` 1.0.157 is already excepted by note 0005 (`cargo serde_json 1.0.157 0005`); leave that line. For any other package: wait, as stage 0 task 0.4 step 4 describes (`no older version qualifies`, or cargo refusing every suggested version).
  4. `just audit` must end `advisories ok, bans ok, licenses ok, sources ok` and `cargo audit` must report no vulnerability (ran on the pinned-back lock of the whole table: both hold). It printed two warnings, which go into the progress log and are not silenced: `basic-toml` 0.1.10 (RUSTSEC-2026-0374) and `chrono` 0.4.45 (RUSTSEC-2026-0543), both "unmaintained".
     If it reports a vulnerability in a version named here, take the lowest patched version the advisory names, record that in `0011`, and add a `young-versions.txt` line only when that version is younger than 14 days. Never add an advisory to `ignore` in `deny.toml`.
  5. Add the crate's row (name, exact version, publication time as the index gives it that day, why) to note `0011`. Where section 4 of `docs/plan.md` lacks the crate or names another version, correct that table in the same commit.

| Line for `[workspace.dependencies]` | Published | First task: manifest | Why; what was seen on 2026-12-11 |
|---|---|---|---|
| `thiserror = "=2.0.21"` | 2026-09-23 | 1.1a: core | The error type of section 5.3 |
| `zeroize = { version = "=1.9.2", features = ["derive"] }` | 2026-11-17 | 1.1a: core; 1.10: cli | Wiping secrets |
| `rand = "=0.10.4"` | 2026-11-15 | 1.1a: core | `rand::rngs::SysRng`, the operating system's randomness |
| `unicode-normalization = "=0.1.26"` | 2026-10-16 | 1.1a: core | NFC |
| `zxcvbn = "=3.1.1"` | 2026-04-24 | 1.1a: core | Strength floor for typed passphrases |
| `argon2 = { version = "=0.6.0", features = ["zeroize"] }` | 2026-08-27 | 1.2: core | Key A. `zeroize` wipes its first hash and last block, and makes `argon2::Block` wipeable for the memory `derive_key_a` owns |
| `blake2 = { version = "=0.11.0", default-features = false, features = ["zeroize"] }` | 2026-08-26 | 1.2: core | Not in section 4. Already in the lock under `argon2`; a direct line only to turn on its `zeroize` (the BLAKE2b state holds the first hash of the passphrase), which `argon2`'s own feature does not |
| `poly1305 = { version = "=0.9.1", default-features = false, features = ["zeroize"] }` | 2026-07-08 | 1.12: core | Not in section 4 until the security review (finding F7). Already in the lock under `chacha20poly1305`; a direct line only to turn on its `zeroize` (the Poly1305 state holds the one-time key of each wrap), which `chacha20poly1305`'s own feature does not |
| `libc = "=0.2.191"` | 2026-10-16 | 1.2: core | Not in section 4. Physical memory size; the core-file limit |
| `chacha20poly1305 = { version = "=0.11.0", features = ["zeroize"] }` | 2026-06-28 | 1.3a: core | Wrapping. `zeroize` (with `chacha20`'s) wipes the cipher's copy of the wrapping key and the stream state |
| `hmac = { version = "=0.13.0", features = ["zeroize"] }` | 2026-03-29 | 1.3a: core | Not in section 4. HMAC-SHA256: HKDF for the sub-keys and key B (1.3a), the header check (1.3b) and the backup manifest (1.8a). `zeroize` wipes the hash buffers and each result; the core manifest also gives `sha2` its `zeroize`, which wipes the hash states keyed with the HMAC key |
| `serde = { version = "=1.0.228", features = ["derive"] }` | 2025-09-27 | 1.3b: core | Header and manifest structures |
| `serde_json = "=1.0.157"` | 2026-12-07 | 1.3b: core | Not in section 4. Header and manifest files. The newest version older than 14 days, 1.0.154, is refused by `just audit`: RUSTSEC-2026-0649 and -0650 (fixed in 1.0.157), -0659 (fixed in 1.0.156) |
| `time = { version = "=0.3.55", features = ["formatting", "parsing"] }` | 2026-08-01 | 1.3b: core; 1.10: cli; 1.11b: fixturegen | Times passed in and written as RFC 3339 |
| `tempfile = "=3.27.0"` | 2026-03-11 | 1.3b: core, dev; 1.10: cli, dev; 1.11b: fixturegen, dev | Temporary folders in tests only |
| `rusqlite = { version = "=0.43.0", features = ["bundled-sqlcipher", "backup"] }` | 2026-11-15 | 1.5a: core | The encrypted database. Brings `sqlcipher-src` 420.0.0, which needs the licence exception of task 1.5a |
| `age = "=0.13.0"` | 2026-12-01 | 1.6b: core | Document files. Section 4's 0.12.1 is refused by `just audit`: RUSTSEC-2026-0387 (`crypto-bigint` 0.5.5) and RUSTSEC-2026-0620 (`curve25519-dalek` 4.1.3) have no fix in its dependency range. Brings `p521` 0.14.1, itself the fix for RUSTSEC-2026-0662 |
| `clap = { version = "=4.6.10", features = ["derive"] }`, `rpassword = "=7.5.5"` | 2026-11-24, 2026-11-10 | 1.10: cli | Subcommands; the hidden passphrase prompt |

- **`crates/core/src/vault/mod.rs` at the end of the stage.** Each task adds the lines for the modules it creates; nothing else is public. `VaultKind`, `VaultId`, `VaultPaths`, `UnverifiedDescription`, `FORMAT` and the free functions of tasks 1.6b and 1.6c are defined in `mod.rs` itself. `crates/core/src/lib.rs` gains `pub mod error; pub mod log; pub mod settings; pub mod vault;`.
```rust
pub mod backup;    // backup::{create, verify, describe_backup, list, backup_due, restore, delete} and their types
pub mod fault;     // fault::{arm, disarm, ALL_POINTS}: debug builds only
pub mod rotate;    // rotate::{rotate, Rotated, RotateFailed, RotationReport, StaleBackup}
pub(crate) mod db;       // settings.rs, log.rs and later stages' migrations reach it
pub(crate) mod fsutil;
mod documents; mod header; mod kdf; mod lockfile; mod passphrase; mod process; mod recovery; mod secret; mod session; mod swap; mod wrap;
#[cfg(test)] pub(crate) mod testkit;
pub use documents::{DocumentId, DocumentStore};
pub use header::HeaderSource;
pub use kdf::{calibrate, KdfParams};
pub use passphrase::{Passphrase, MIN_GUESSES_LOG10};
pub use process::{core_dump_limit, harden_process};
pub use recovery::RecoveryKey;
pub use session::{PassphraseChanged, Reauth, VaultSession, VerifyReport, EARLIER_COPIES_WARNING, RECOVERY_WARNING, REAUTH_FRESH_SECONDS};
pub use swap::{repair_interrupted, Repair};
```
- **Unsafe code.** Exactly three functions carry `#[allow(unsafe_code)]`, each with a `// SAFETY:` line saying why the call is sound: `kdf::physical_memory_kib` (1.2), `process::harden_process` and `process::core_dump_limit` (1.10). Nothing else in the workspace may.
- **Private files.** On Unix every folder the vault code creates has mode `0o700` and every file `0o600`, also in backups and staging folders. SQLite creates its files with mode `0o644` (seen with the bundled SQLCipher: `Connection::open`, `VACUUM INTO` and `ATTACH` alike), so a database file is always created empty with `fsutil::write_private_file(path, b"")` before SQLite first touches the path (seen: all three accept the empty file and its mode stays `0o600`).
- **Test values.** `P1 = "invented fixture passphrase only"`, `P2 = "second invented passphrase here"`, `P3 = "a third invented passphrase now"` (each scores 19.27 in `zxcvbn` 3.1.1); `T0 = 2026-12-01T00:00:00Z` (Unix time 1,796,083,200); `seq(a)` is the byte array `a, a+1, a+2, …` of the length the type needs.
- **Known set K.** Vault id `seq(0x00)` (16), hashing salt `seq(0x10)` (16), recovery salt `seq(0x20)` (16), data key `seq(0x40)` (32), recovery key `seq(0x60)` (32), wrap nonces `seq(0x80)` and `seq(0xa0)` (24 each), `KdfParams::FLOOR`, kind invented, passphrase `P1`, both times `T0`. Every known answer below was produced from K on 2026-12-11 with the crates of the table above, pinned back as step 2 describes; those not involving Argon2id or XChaCha20 were also reproduced by an independent script.
- **`lp(x)`** means: the length of `x` as 4 big-endian bytes, then `x`. Numbers inside `lp` are big-endian (`u32` unless marked `u64`); text is UTF-8; hex fields are their decoded bytes.
- **No hidden clock.** Every function that needs the time takes `now: time::OffsetDateTime`. The only exceptions are the wrappers that sections 5.3 and 5.4 name without a time parameter (task 1.6b and problem 1). Spans of time in tests are `time::SignedDuration` (in `time` 0.3.55 `time::Duration` is an alias the crate says will be removed).
- **Hashing cost in tests.** Every vault made by test code is `VaultKind::Invented` with `KdfParams::FLOOR`; keep the number of hashes per test small (one hash is about 0.13 s after task 1.2). The exception is a vault made through the `croesus` binary (1.10, 1.11a): the binary calibrates, which on the cloud machine means three hashes at `create` and about half a second for each later unlock at 262,144 KiB.
  Expect `vault_cli` to take one to two minutes and `vault_leak` about fifteen seconds in a debug build (worked out from the hash time, not measured).
- **Test conventions.** In test code, unless a test says otherwise: `root` is a path inside a new temporary folder and does not exist yet; `paths = VaultPaths::new(&root)`; `(s, rk) = testkit::new_vault(&root)`; `r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap()`; `d = s.documents()`; `db` is a path for a database file in a new temporary folder; `conn` is a new database opened with `db::open` and brought up to date with `db::migrate(.., db::MIGRATIONS, ..)` (`testkit::up_to_date_conn()` from task 1.5b); `other` is a second `VaultPaths` on a path that does not exist yet; `dest` is a new empty folder for backups; `backup` is the folder made by `backup::create(&s, &dest, t0())`.
  A test that calls `unlock_at`, `recover_at` or `backup::restore` on the folder of `s` locks `s` first (`s.lock()`), except where the refusal `vault.in_use` is the point of the test. A `/* … */` comment inside a test states the rest of the set-up and the assertions exactly: write them out as code. Every test that arms a fault carries `#[cfg(debug_assertions)]`. Integration tests (`crates/*/tests/`) cannot see `testkit`; each defines the constants and helpers it uses at its top.
- **Step 1 and Step 2 of every task.** Step 1 includes adding the task's `mod` and `pub use` lines to `mod.rs` and creating the new source files with the tests inside `#[cfg(test)] mod tests { use super::*; … }` and nothing else. Step 2's command then fails to compile on the names the tests use and the task has not written yet; each Step 2 names one of them.

---

### Task 1.1a: Errors, secret types and passphrases
**Files:**
- Create: `crates/core/src/error.rs`, `crates/core/src/vault/mod.rs`, `crates/core/src/vault/secret.rs`, `crates/core/src/vault/passphrase.rs`, `crates/core/src/vault/testkit.rs`, `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`
- Modify: `crates/core/src/lib.rs` (`pub mod error; pub mod vault;`), `Cargo.toml`, `crates/core/Cargo.toml` (`thiserror`, `zeroize`, `rand`, `unicode-normalization`, `zxcvbn`; also `sha2`, which stage 0 already pinned in the workspace table), `Cargo.lock`
- Test: unit tests in `error.rs`, `secret.rs` and `passphrase.rs`

**Interfaces:**
- Consumes: the stage 0 workspace only. `mod.rs` starts with `mod passphrase; mod secret; #[cfg(test)] pub(crate) mod testkit; pub use passphrase::{Passphrase, MIN_GUESSES_LOG10};`.
- Produces:
```rust
// error.rs — the section 5.3 shape
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum Error { /* the variants listed below */ }
impl Error { pub fn code(&self) -> &'static str; }
// secret.rs
#[derive(zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct SecretBytes<const N: usize>(/* private: one heap buffer, Box<[u8; N]>, wiped in place */);   // not Clone; Debug prints "SecretBytes<N>(..)"; a move copies only the address (security review, F5)
impl<const N: usize> SecretBytes<N> {
    pub(crate) fn random() -> Result<Self>;  pub(crate) fn from_array(b: [u8; N]) -> Self;  pub(crate) fn expose(&self) -> &[u8; N];
    pub(crate) fn from_slice(b: &[u8]) -> Option<Self>; }   // copies exactly N bytes into the wiped buffer; None for any other length
pub(crate) fn random_array<const N: usize>() -> Result<[u8; N]>;  // rand::rngs::SysRng with rand::TryRng::try_fill_bytes; failure -> Error::Random
pub(crate) fn to_hex(b: &[u8]) -> String;                         // lower case
pub(crate) fn from_hex(s: &str) -> Option<Vec<u8>>;               // lower case only, even length
// passphrase.rs
pub const MIN_GUESSES_LOG10: f64 = 15.0;
#[derive(zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct Passphrase { /* private: zeroize::Zeroizing<String>, generated: bool */ }   // Debug prints "Passphrase(..)"
impl Passphrase {
    pub fn new(text: &str) -> Self;                  // NFC and nothing else: no trimming, no change of case
    pub fn reveal_generated(&self) -> Option<&str>;  // Some only for a passphrase made by generate() (task 1.1b); a typed one cannot be read back
    pub fn check_strength(&self) -> Result<()>;      // generated: Ok. Typed: zxcvbn::zxcvbn(text, &[]).guesses_log10() >= 15.0, else Error::PassphraseTooWeak
    pub(crate) fn expose(&self) -> &[u8]; }
// testkit.rs (test builds only)
pub const P1: &str = "invented fixture passphrase only";  pub const P2: &str = "second invented passphrase here";  pub const P3: &str = "a third invented passphrase now";
pub fn seq<const N: usize>(start: u8) -> [u8; N];
```
The variants and their codes. `Display` prints the code, then ` name=value` for each field: a list is joined by commas and `kind` is printed with `{:?}`. Later tasks use them; none is added after this task.
```text
PassphraseTooWeak "vault.passphrase_too_weak"            KdfOutOfRange { field: &'static str } "vault.kdf_out_of_range"
KdfFailed "vault.kdf_failed"                             NotFound "vault.not_found"
AlreadyExists "vault.already_exists"                     FolderNotEmpty "vault.folder_not_empty"
HeaderCorrupt { field: &'static str } "vault.header_corrupt"     UnsupportedFormat "vault.unsupported_format"
HeaderTampered "vault.header_tampered"                   WrongPassphrase "vault.wrong_passphrase"
WrongRecoveryKey "vault.wrong_recovery_key"              RecoveryKeyLength "vault.recovery_key_length"
RecoveryKeyGroups { groups: Vec<u8> } "vault.recovery_key_groups"   HeaderDatabaseMismatch "vault.header_database_mismatch"
DatabaseTooNew "vault.database_too_new"                  UpgradeNeedsBackup "vault.upgrade_needs_backup"
InUse "vault.in_use"                                     RealVaultInDevBuild "vault.real_vault_in_dev_build"
RepairUnclear { folder: &'static str } "vault.repair_unclear"   ReauthRequired "vault.reauth_required"   (folder: added by the security review, F29)
ReauthExpired "vault.reauth_expired"                     SettingOutOfRange { key: &'static str } "settings.out_of_range"
DocumentTooLarge "document.too_large"                    DocumentNotFound "document.not_found"
DocumentCorrupt "document.corrupt"                       BackupInvalid { reason: &'static str } "backup.invalid"
BackupExists "backup.already_exists"                     BackupOtherVault "backup.other_vault"
Random "system.random_unavailable"                       Database { code: i32 } "database.failed"
Io { op: &'static str, kind: std::io::ErrorKind } "io.failed"    InjectedFault { point: &'static str } "test.injected_fault"
FolderUnusable { reason: &'static str } "vault.folder_unusable"   (added by the security review, findings F19 and F26: "link"; F25 and F30: "name")
FolderHoldsOtherFiles "vault.folder_holds_other_files"   (added by the security review, finding F18, reopened: rotation refuses such a vault folder)
```
- [x] **Step 1: Write the failing test**
```rust
// secret.rs
#[test] fn secret_types_are_wiped_on_drop() { fn wiped<T: zeroize::ZeroizeOnDrop>() {} wiped::<SecretBytes<32>>(); wiped::<crate::vault::passphrase::Passphrase>(); }
#[test] fn debug_shows_no_bytes() { assert_eq!(format!("{:?}", SecretBytes::from_array([0xab; 32])), "SecretBytes<32>(..)"); }
#[test] fn random_values_differ() { assert_ne!(random_array::<32>().unwrap(), random_array::<32>().unwrap()); }
#[test] fn hex_round_trip() { assert_eq!(to_hex(&[0x00, 0xab, 0xff]), "00abff"); assert_eq!(from_hex("00abff"), Some(vec![0x00, 0xab, 0xff]));
    for bad in ["0", "0g", "AB"] { assert_eq!(from_hex(bad), None); } }
#[test] fn from_slice_takes_exactly_n_bytes() { assert_eq!(SecretBytes::<4>::from_slice(&[1, 2, 3, 4]).unwrap().expose(), &[1, 2, 3, 4]);
    assert!(SecretBytes::<4>::from_slice(&[1, 2, 3]).is_none()); assert!(SecretBytes::<4>::from_slice(&[0; 5]).is_none()); }
// passphrase.rs
#[test] fn two_keyboard_forms_give_the_same_passphrase() {
    assert_eq!(Passphrase::new("cre\u{300}me bru\u{302}le\u{301}e").expose(), Passphrase::new("cr\u{e8}me br\u{fb}l\u{e9}e").expose()); }
#[test] fn nothing_but_normalisation_changes() { assert_eq!(Passphrase::new(" Ab  c ").expose(), b" Ab  c "); }
#[test] fn typed_passphrase_cannot_be_read_back() {
    assert!(Passphrase::new(P1).reveal_generated().is_none()); assert_eq!(format!("{:?}", Passphrase::new(P1)), "Passphrase(..)"); }
#[test] fn strength_floor() {
    for weak in ["password", "hunter2hunter2", "Tr0ub4dor&3", "olive kettle dragon"] { assert!(matches!(Passphrase::new(weak).check_strength(), Err(Error::PassphraseTooWeak))); }
    for strong in [P1, P2, P3, "cr\u{e8}me br\u{fb}l\u{e9}e fa\u{e7}ade na\u{ef}ve"] { Passphrase::new(strong).check_strength().unwrap(); } }
// error.rs
#[test] fn display_is_code_and_field_names_only() {
    assert_eq!(Error::WrongPassphrase.to_string(), "vault.wrong_passphrase");
    assert_eq!(Error::KdfOutOfRange { field: "memory_kib" }.to_string(), "vault.kdf_out_of_range field=memory_kib");
    assert_eq!(Error::RecoveryKeyGroups { groups: vec![3, 7] }.to_string(), "vault.recovery_key_groups groups=3,7");
    assert_eq!(Error::Database { code: 26 }.to_string(), "database.failed code=26");
    let io = Error::Io { op: "rename", kind: std::io::ErrorKind::NotFound };
    assert_eq!((io.code(), io.to_string()), ("io.failed", "io.failed op=rename kind=NotFound".to_string())); }
#[test] fn codes_are_unique() { /* build one value of every variant above; collect code() into a set; assert the set has 32 entries (33 since findings F19 and F26, 34 since finding F18, reopened) */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core` does not compile: `cannot find type `SecretBytes` in this scope` (E0425 on Rust 1.97), and the same kind of error for `Passphrase`, `Error` and the functions.
- [x] **Step 3: Implement the Produces list** in `error.rs`, `secret.rs`, `passphrase.rs` and `testkit.rs`. `ZeroizeOnDrop` is derived together with `Zeroize`, never written by hand, so that `secret_types_are_wiped_on_drop` holds only while the wiping code exists. Code that makes a key copies it into `SecretBytes` from a wiped buffer with `from_slice`; `from_array` takes the array by value, which leaves the caller's copy unwiped, and is for tests. `Error` variants carry only static names, numbers and `ErrorKind`: never a path, an operating-system message or SQL text. There is no `From<std::io::Error>` and no `From<rusqlite::Error>`: each call site maps the error itself and names its `op`. Scores seen with `zxcvbn` 3.1.1: `"olive kettle dragon"` 13.12, `"Tr0ub4dor&3"` 11.00, `"hunter2hunter2"` 4.21, `P1` 19.27.
  Create the two decision notes in the format of `docs/decisions/README.md`: `0010` with the decisions tagged `[0010, 1.1a]`, `0011` with a table (crate, exact version, published, why) holding this task's five crates.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault:: && cargo test -p croesus-core error::`
- [x] **Step 5: Commit** — `git add Cargo.toml Cargo.lock crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add the error type, secret types, passphrase normalisation and strength floor"`

### Task 1.1b: Six-word passphrase generator
**Files:**
- Create: `data/wordlists/eff_large_wordlist.txt`, `data/wordlists/README.md`
- Modify: `crates/core/src/vault/passphrase.rs`, `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/plan.md` (tick 1.1)
- Test: unit tests in `passphrase.rs`

**Interfaces:**
- Consumes: `secret::random_array`, `Passphrase` (1.1a).
- Produces:
```rust
impl Passphrase { pub fn generate() -> Result<Self>; }   // six words joined by single spaces; reveal_generated() returns them
pub(crate) fn words() -> &'static [&'static str];        // 7,776 entries, parsed once from the embedded file
pub(crate) fn pick_words(n: usize, draw: &mut dyn FnMut() -> Result<u16>) -> Result<Vec<&'static str>>;
```
- [x] **Step 0: Get the list (needs the owner).** The crate `eff-wordlist` 1.0.3 was read and is not used: its licence is AGPL-3.0 and it depends on `rand` 0.8. Ask the owner, in these words: "I need one public file that I may not fetch myself: the EFF's long word list for passphrases. It is called `eff_large_wordlist.txt` and the Electronic Frontier Foundation published it in July 2016 on www.eff.org. Please download it and give it to me exactly as it is."
  On receipt, before anything else, check: the file is 108,800 bytes and its SHA-256 is `addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e`; it has 7,776 lines; every line is five digits from 1 to 6, one tab, one word; the digit groups run from `11111` to `66666` in rising order with none missing. (The hash was worked out on 2026-12-11 from the word table inside `eff-wordlist` 1.0.3 written as `digits<tab>word<line feed>` lines; it is the hash the planner knows for the published file.) A file that passes the line checks but has another hash, for example one saved with Windows line ends, is not used: ask for a fresh download.
  Save it unchanged. In `README.md` record: the file's name and publisher, the date it was received and how ("supplied by hand", or the address it was downloaded from; nothing about who), its byte size and SHA-256, and the licence as the EFF's own pages state it, quoted with where it is stated (read on 2026-12-16: the EFF's copyright policy, linked as "Copyright (CC BY)" from the dice page and the article, puts original material under "the Creative Commons Attribution 4.0 International License (CC-BY), unless otherwise noted", so the line is "Word list by the Electronic Frontier Foundation, licensed CC BY 4.0"; this plan said "CC BY 3.0 US" before). While waiting, carry on with task 1.2 (plan section 2, rule 4); this task must be done before 1.10.
  Done 2026-12-16: the owner allowed `www.eff.org` on the build machine instead of downloading the file themselves; the file was downloaded from `https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt` (the link on `https://www.eff.org/dice`), copied byte for byte, and passed every check above (note 0010).
- [x] **Step 1: Write the failing test**
```rust
#[test] fn word_list_is_the_eff_large_list() { let w = words(); assert_eq!(w.len(), 7776); assert_eq!((w[0], w[1], w[2], w[7775]), ("abacus", "abdomen", "abdominal", "zoom"));
    assert!(w.iter().all(|x| (3..=9).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')));
    assert_eq!(w.iter().collect::<std::collections::HashSet<_>>().len(), 7776); }
#[test] fn word_list_file_is_unchanged() { /* the embedded text `WORD_LIST` is 108,800 bytes and its SHA-256 in hex (`sha2` is in the core manifest since 1.1a) is the value in Step 0 */ }
#[test] fn word_choice_is_uniform_by_rejection() { let mut v = [0u16, 7775, 7776, 62207, 62208, 65535, 1].into_iter();
    assert_eq!(pick_words(5, &mut || Ok(v.next().unwrap())).unwrap(), ["abacus", "zoom", "abacus", "zoom", "abdomen"]); }
#[test] fn generated_passphrase_has_six_list_words() { let p = Passphrase::generate().unwrap(); let t = p.reveal_generated().unwrap();
    assert_eq!(t.split(' ').count(), 6); assert!(t.split(' ').all(|x| words().contains(&x))); p.check_strength().unwrap(); }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::passphrase` does not compile: `cannot find function `words` in this scope` (E0425), the same for `pick_words`, `cannot find value `WORD_LIST` in this scope` (E0425), and for `generate` `no associated function or constant named `generate` found for struct `passphrase::Passphrase`` (E0599, Rust 1.97).
- [x] **Step 3: Implement `generate`, `words` and `pick_words` in `passphrase.rs`.** Embed with `const WORD_LIST: &str = include_str!("../../../../data/wordlists/eff_large_wordlist.txt");`; a word is the last whitespace-separated field of each non-empty line. `pick_words`: call `draw()`; discard any value of 62,208 or more (62,208 = 8 × 7,776) and draw again; otherwise take `words()[value % 7776]`. `generate` draws with `u16::from_be_bytes(random_array::<2>()?)`.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::passphrase`
- [x] **Step 5: Commit** — `git add data/wordlists crates/core Cargo.lock docs/decisions docs/plan.md docs/plans` then `git commit -m "Add six-word passphrase generator from the EFF large word list"`

### Task 1.2: Passphrase hashing
**Files:**
- Create: `crates/core/src/vault/kdf.rs`
- Modify: `crates/core/src/vault/mod.rs` (`mod kdf; pub use kdf::{calibrate, KdfParams};`), `Cargo.toml` (`argon2`, `blake2`, `libc`, the two profile tables), `crates/core/Cargo.toml` (`argon2`, `blake2`, `libc`), `Cargo.lock`, `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/plan.md` (tick 1.2; section 4 gains `libc` and `blake2`)
- Test: unit tests in `kdf.rs`

**Interfaces:**
- Consumes: `Passphrase::expose`, `SecretBytes`, `to_hex` (1.1a).
- Produces:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams { pub memory_kib: u32, pub passes: u32, pub lanes: u32 }
impl KdfParams {
    pub const FLOOR: KdfParams = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };
    pub const CEILING: KdfParams = KdfParams { memory_kib: 4_194_304, passes: 64, lanes: 16 };
    pub fn check(&self) -> Result<()>;   // Error::KdfOutOfRange { field }: "memory_kib", "passes" or "lanes", the first that fails in that order
}
pub fn calibrate() -> Result<KdfParams>;
pub(crate) fn derive_key_a(p: &Passphrase, salt: &[u8; 16], params: &KdfParams) -> Result<SecretBytes<32>>;   // check() first, then Argon2id
#[allow(unsafe_code)]   // SAFETY line required: sysconf takes no pointer and has no precondition
pub(crate) fn physical_memory_kib() -> Option<u64>;               // libc::sysconf(_SC_PHYS_PAGES) × sysconf(_SC_PAGESIZE) / 1024; None if either is not positive
pub(crate) fn memory_cap_kib(physical_kib: Option<u64>) -> u32;   // min(1_048_576, physical / 8), never below 65_536; None -> 65_536
pub(crate) fn calibrate_with(cap_kib: u32, measure: &mut dyn FnMut(&KdfParams) -> Result<std::time::Duration>) -> Result<KdfParams>;
```
- [x] **Step 1: Write the failing test**
```rust
#[test] fn key_a_known_answer() { assert_eq!(to_hex(derive_key_a(&Passphrase::new(P1), &seq(0x10), &KdfParams::FLOOR).unwrap().expose()),
    "342d29cfd10c3e96f53760475b325fac1e179a6253deff9fec5f514d4be0bcf0"); }
#[test] fn out_of_range_is_refused_before_any_hashing() { let f = KdfParams::FLOOR;
    for (p, field) in [(KdfParams { memory_kib: 65_535, ..f }, "memory_kib"), (KdfParams { passes: 2, ..f }, "passes"), (KdfParams { lanes: 3, ..f }, "lanes"),
                       (KdfParams { memory_kib: 4_194_305, ..f }, "memory_kib"), (KdfParams { passes: 65, ..f }, "passes"), (KdfParams { lanes: 17, ..f }, "lanes"),
                       (KdfParams { memory_kib: u32::MAX, passes: u32::MAX, lanes: 4 }, "memory_kib")] {
        let started = std::time::Instant::now();
        assert!(matches!(derive_key_a(&Passphrase::new(P1), &seq(0x10), &p), Err(Error::KdfOutOfRange { field: got }) if got == field));
        assert!(started.elapsed() < std::time::Duration::from_millis(50)); }
    KdfParams::FLOOR.check().unwrap(); KdfParams::CEILING.check().unwrap(); }
#[test] fn memory_cap() { assert_eq!(memory_cap_kib(Some(16_473_332)), 1_048_576); assert_eq!(memory_cap_kib(Some(4_194_304)), 524_288);
    assert_eq!(memory_cap_kib(Some(262_144)), 65_536); assert_eq!(memory_cap_kib(None), 65_536); }
#[test] fn calibration_raises_memory_first_then_passes() {
    let ms = |p: &KdfParams| 150 * (p.memory_kib as u64 / 65_536) * p.passes as u64 / 3;            // an invented machine: the floor takes 150 ms
    let run = |cap, f: &dyn Fn(&KdfParams) -> u64| calibrate_with(cap, &mut |p| Ok(std::time::Duration::from_millis(f(p)))).unwrap();
    assert_eq!(run(1_048_576, &ms), KdfParams { memory_kib: 262_144, passes: 3, lanes: 4 });      // 150, 300, 600 ms
    assert_eq!(run(131_072, &ms), KdfParams { memory_kib: 131_072, passes: 5, lanes: 4 });        // 150, 300, then passes 4 (400 ms), 5 (500 ms)
    assert_eq!(run(1_048_576, &|p| if p.memory_kib > 65_536 { 1300 } else { 150 * p.passes as u64 }), KdfParams { memory_kib: 65_536, passes: 4, lanes: 4 });
    assert_eq!(run(1_048_576, &|_| 700), KdfParams::FLOOR); }
#[test] fn real_calibration_stays_between_floor_and_ceiling() { calibrate().unwrap().check().unwrap(); }
#[test] fn hashing_state_is_wiped() {   // holds only with the `zeroize` features of `argon2` and `blake2`
    fn wipeable<T: zeroize::Zeroize>() {}  fn wiped<T: zeroize::ZeroizeOnDrop>() {}  wipeable::<argon2::Block>(); wiped::<blake2::Blake2bVarCore>(); }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::kdf` does not compile: `cannot find function `derive_key_a` in this scope` (E0425), and the same kind of error for `KdfParams` and the other names.
- [x] **Step 3: Implement the Produces list in `kdf.rs`.** Hashing: `argon2::Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(memory_kib, passes, lanes, Some(32))?)` then `hash_password_into_with_memory(passphrase, salt, &mut out, &mut blocks[..])`, where `blocks` is a `zeroize::Zeroizing<Vec<argon2::Block>>` of `block_count()` blocks that `derive_key_a` reserves with `try_reserve_exact` (a failure is `KdfFailed`) and that is wiped when it is dropped; `out` is a `Zeroizing<[u8; 32]>` copied into the result with `SecretBytes::from_slice`. Never `hash_password_into`, which frees its blocks unwiped, and never `Params::default()` or `Argon2::default()`. An error from the library after `check()` has passed becomes `Error::KdfFailed`. `calibrate()` is `calibrate_with(memory_cap_kib(physical_memory_kib()), …)` timing one real hash of a fixed dummy passphrase. `calibrate_with`:
```text
1. p = FLOOR; t = measure(p).
2. While t < 500 ms and p.memory_kib × 2 <= cap: q = p with memory doubled; tq = measure(q).
   If tq > 1000 ms, leave this loop keeping p. Otherwise p = q, t = tq.
3. While t < 500 ms and p.passes < 64: p.passes += 1; t = measure(p).
4. Return p.
```
  Add to the workspace root `Cargo.toml`, because tests hash at the real floor and an unoptimised build takes 1.8 s per hash instead of 0.13 s (both measured on the cloud machine):
```toml
[profile.dev.package.argon2]
opt-level = 3
[profile.dev.package.blake2]
opt-level = 3
```
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::kdf`
- [x] **Step 5: Commit** — `git add Cargo.toml Cargo.lock crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add passphrase hashing with floor, ceiling and calibration"`

### Task 1.3a: Sub-keys and wrapped keys
**Files:**
- Create: `crates/core/src/vault/wrap.rs`
- Modify: `crates/core/src/vault/mod.rs` (`mod wrap;` and the three items below), `Cargo.toml` and `crates/core/Cargo.toml` (`chacha20poly1305`, `hmac`; the core manifest also gives `sha2` the feature `zeroize`), `Cargo.lock`, `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/plan.md` (section 4: `chacha20poly1305`, `hmac`)
- Test: unit tests in `wrap.rs`

**Interfaces:**
- Consumes: `SecretBytes`, `random_array`, `to_hex`, `from_hex` (1.1a); `KdfParams` (1.2).
- Produces:
```rust
// mod.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum VaultKind { Real, Invented }      // byte 0x01 / 0x02; header text "real" / "invented"
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct VaultId(pub(crate) [u8; 16]);   // Display: 32 lower-case hex digits
pub(crate) const FORMAT: u32 = 1;
// wrap.rs
pub(crate) fn lp(out: &mut Vec<u8>, field: &[u8]);
pub(crate) enum Purpose { Database, HeaderCheck, Backup }   // "croesus/v1/database", "croesus/v1/header-check", "croesus/v1/backup"
pub(crate) fn subkey(data_key: &SecretBytes<32>, id: &VaultId, purpose: Purpose) -> SecretBytes<32>;   // HKDF-SHA256: salt = id bytes, info = the label
pub(crate) fn derive_key_b(recovery_key: &[u8; 32], salt: &[u8; 16]) -> SecretBytes<32>;              // HKDF-SHA256: info = "croesus/v1/recovery-wrap"
pub(crate) fn aad_passphrase(format: u32, id: &VaultId, kind: VaultKind, kdf: &KdfParams, salt: &[u8; 16]) -> Vec<u8>;
pub(crate) fn aad_recovery(format: u32, id: &VaultId, kind: VaultKind, salt: &[u8; 16]) -> Vec<u8>;
pub(crate) struct Wrapped { pub nonce: [u8; 24], pub ciphertext: [u8; 48] }   // 32 bytes of key + 16 of tag
pub(crate) fn wrap(key: &SecretBytes<32>, data_key: &SecretBytes<32>, aad: &[u8]) -> Result<Wrapped>;   // nonce = random_array::<24>()
pub(crate) fn wrap_with_nonce(key: &SecretBytes<32>, data_key: &SecretBytes<32>, aad: &[u8], nonce: [u8; 24]) -> Wrapped;
pub(crate) fn unwrap(key: &SecretBytes<32>, wrapped: &Wrapped, aad: &[u8]) -> Option<SecretBytes<32>>;
```
- [x] **Step 1: Write the failing test**
```rust
fn id() -> VaultId { VaultId(seq(0x00)) }  fn dk() -> SecretBytes<32> { SecretBytes::from_array(seq(0x40)) }
fn sha(b: &[u8]) -> String { to_hex(&<sha2::Sha256 as sha2::Digest>::digest(b)) }
#[test] fn associated_data_known_answers() { let p = aad_passphrase(1, &id(), VaultKind::Invented, &KdfParams::FLOOR, &seq(0x10));
    assert_eq!(p.len(), 121); assert_eq!(sha(&p), "0d436a1871b0b6f461c67348d0ee548749e11b8230378ba91fa352fc67395ba4");
    assert!(p.starts_with(&[0, 0, 0, 15, b'c', b'r', b'o', b'e', b's', b'u', b's', b'/', b'v', b'1', b'/', b'w', b'r', b'a', b'p', 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 16]));
    let r = aad_recovery(1, &id(), VaultKind::Invented, &seq(0x20));
    assert_eq!(r.len(), 120); assert_eq!(sha(&r), "0170c9b7a96aed8b92794ce0d9c62fb9c8e0214b4a3291e818bf25cd07569667"); }
#[test] fn sub_keys_known_answers() {
    assert_eq!(to_hex(subkey(&dk(), &id(), Purpose::Database).expose()), "caa95dbf7be3522c2948ab09cf712c732684eb2fdd910e1f68268c983a68447e");
    assert_eq!(to_hex(subkey(&dk(), &id(), Purpose::HeaderCheck).expose()), "fb6f1fcff7d8b96747091f985686e280bb690bc1fca85770e59507cb6631794d");
    assert_eq!(to_hex(subkey(&dk(), &id(), Purpose::Backup).expose()), "5264288515a28498b2d0eace301c5580f5d1434931879ea0e96990b80227582f");
    assert_eq!(to_hex(derive_key_b(&seq(0x60), &seq(0x20)).expose()), "932fa549c1e5159d892e8cc6823941fa4dca9d6d0cc42237dad00de9e4c1f784"); }
#[test] fn wraps_known_answers() {   // key A for K is the known answer of task 1.2
    let a = SecretBytes::from_array(from_hex("342d29cfd10c3e96f53760475b325fac1e179a6253deff9fec5f514d4be0bcf0").unwrap().try_into().unwrap());
    let w = wrap_with_nonce(&a, &dk(), &aad_passphrase(1, &id(), VaultKind::Invented, &KdfParams::FLOOR, &seq(0x10)), seq(0x80));
    assert_eq!(to_hex(&w.ciphertext), "3d7fd4b86f3fb4726161ebd55be725bae185ad5ad07c6364fd0d09732623a62bfa44b39427a9f4697830a9995a279edb");
    let w = wrap_with_nonce(&derive_key_b(&seq(0x60), &seq(0x20)), &dk(), &aad_recovery(1, &id(), VaultKind::Invented, &seq(0x20)), seq(0xa0));
    assert_eq!(to_hex(&w.ciphertext), "9af724de873629c2f9f6549e64a3ec8bd1efb7caccca14942a56d9a473e87078ea4eb277cee16bb77c82613554818f6a"); }
#[test] fn unwrap_fails_when_any_bound_value_changes() {
    // wrap under aad_passphrase(K); unwrap must be None with: format 2; id seq(0x01); VaultKind::Real; memory_kib 65_537; passes 4; lanes 5; salt seq(0x11);
    // aad_recovery(K) in place of aad_passphrase(K); another wrapping key; one flipped bit in nonce or ciphertext. With everything unchanged it returns seq(0x40).
}
#[test] fn two_wraps_of_the_same_key_use_different_nonces() { /* wrap twice; nonces differ */ }
#[test] fn hkdf_matches_rfc_5869_test_case_1() {   // RFC 5869 appendix A.1: the first 32 bytes of its output
    let salt: Vec<u8> = (0x00..=0x0c).collect(); let info: Vec<u8> = (0xf0..=0xf9).collect();
    assert_eq!(to_hex(hkdf_sha256(&salt, &[0x0b; 22], &info).expose()), "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf"); }
#[test] fn wrapping_and_mac_state_is_wiped_on_drop() {   // holds only with the `zeroize` features of `chacha20poly1305`, `sha2` and `hmac`
    fn wiped<T: zeroize::ZeroizeOnDrop>() {}  wiped::<XChaCha20Poly1305>(); wiped::<sha2::Sha256>(); wiped::<hmac::digest::CtOutput<hmac::Hmac<sha2::Sha256>>>(); }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::wrap` does not compile: `cannot find function `aad_passphrase` in this scope` (E0425), and the same kind of error for `VaultId`, `subkey` and the other names.
- [x] **Step 3: Implement the Produces list in `wrap.rs` and `mod.rs`** with `chacha20poly1305::XChaCha20Poly1305` (`encrypt`/`decrypt` with `aead::Payload { msg, aad }`; `unwrap` puts the library's plaintext buffer in `zeroize::Zeroizing` and copies the key out with `SecretBytes::from_slice`). HKDF-SHA256 (RFC 5869) is `fn hkdf_sha256(salt: &[u8], key: &[u8], info: &[u8]) -> SecretBytes<32>`, written with `hmac::Hmac<sha2::Sha256>`: `PRK = HMAC(salt, key)`, then the output `HMAC(PRK, info || 0x01)` (32 bytes are one block), each result copied with `from_slice` so that the pseudo-random key and the output stay in wiped buffers. The `hkdf` crate is not used: it drops both unwiped. The associated data, exactly:
```text
aad_passphrase = lp("croesus/v1/wrap") lp(format) lp(id, 16 bytes) lp(kind byte) lp(0x01)
                 lp("argon2id") lp(19) lp(memory_kib) lp(passes) lp(lanes) lp(salt, 16 bytes)          121 bytes
aad_recovery   = lp("croesus/v1/wrap") lp(format) lp(id) lp(kind byte) lp(0x02)
                 lp("hkdf-sha256") lp("croesus/v1/recovery-wrap") lp(salt, 16 bytes)                    120 bytes
```
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::wrap`
- [x] **Step 5: Commit** — `git add Cargo.toml Cargo.lock crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add sub-keys and wrapped data key with bound associated data"`

### Task 1.3b: The header file
**Files:**
- Create: `crates/core/src/vault/header.rs`, `crates/core/src/vault/fsutil.rs`, `crates/core/src/vault/fault.rs`, `crates/core/src/vault/testdata/header-k.json`
- Modify: `crates/core/src/vault/mod.rs` (`mod header; pub(crate) mod fsutil; pub mod fault; pub use header::HeaderSource;` and `VaultPaths`), `crates/core/src/vault/testkit.rs`, `Cargo.toml` and `crates/core/Cargo.toml` (`serde`, `serde_json`, `time`; `tempfile` as a dev-dependency), `Cargo.lock`, `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/plan.md` (section 4 gains `serde_json`; roadmap 1.3 is ticked by task 1.6b, whose `any_changed_header_field_makes_unlock_fail` is the roadmap's proof)
- Test: unit tests in `header.rs`

**Interfaces:**
- Consumes: `wrap::{lp, subkey, Purpose, Wrapped}`, `VaultKind`, `VaultId`, `FORMAT` (1.3a); `KdfParams::check` (1.2).
- Produces:
```rust
// mod.rs
pub struct VaultPaths { /* root, kept without a trailing separator: root.components().collect() */ }
impl VaultPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self;  pub fn root(&self) -> &Path;
    pub fn header(&self) -> PathBuf;       // <root>/vault.json   (5.4)
    pub fn database(&self) -> PathBuf;     // <root>/croesus.db   (5.4)
    pub fn documents(&self) -> PathBuf;    // <root>/vault/       (5.4)
    pub fn header_prev(&self) -> PathBuf;  // <root>/vault.json.prev
    pub fn header_new(&self) -> PathBuf;   // <root>/vault.json.new
    pub fn lock_file(&self) -> PathBuf;    // <root>/vault.lock
    pub fn snapshots(&self) -> PathBuf;    // <root>.snapshots
    pub(crate) fn sibling(&self, suffix: &str) -> PathBuf;   // the root path with suffix appended to its last component: ".rotating", ".old", ".trash", ".swap.lock"
}
// header.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum HeaderSource { Current, Previous }
pub(crate) struct Header { pub format: u32, pub vault_id: VaultId, pub kind: VaultKind, pub key_generation: u64, pub created_at: OffsetDateTime,
    pub passphrase_set_at: OffsetDateTime, pub kdf: KdfParams, pub kdf_salt: [u8; 16], pub recovery_salt: [u8; 16],
    pub wrap_passphrase: Wrapped, pub wrap_recovery: Wrapped, pub cipher_version: String, pub header_check: [u8; 32] }
impl Header {
    pub(crate) fn to_json(&self) -> Vec<u8>;                    // serde_json::to_vec_pretty, then "\n"
    pub(crate) fn from_json(bytes: &[u8]) -> Result<Header>;
    pub(crate) fn canonical_bytes(&self) -> Vec<u8>;
    pub(crate) fn seal(&mut self, data_key: &SecretBytes<32>);                     // sets header_check
    pub(crate) fn verify_check(&self, data_key: &SecretBytes<32>) -> Result<()>;   // hmac::Mac::verify_slice; Error::HeaderTampered
}
pub(crate) fn load(paths: &VaultPaths) -> Result<(Header, HeaderSource)>;
pub(crate) fn write_atomic(paths: &VaultPaths, header: &Header) -> Result<()>;
pub(crate) fn retire_previous(paths: &VaultPaths) -> Result<()>;   // overwrite vault.json.prev with the bytes of vault.json, flushed
// fsutil.rs — on Unix, folders get mode 0o700 and files 0o600, whether the call creates them or finds them there
pub(crate) fn create_private_dir(path: &Path) -> Result<()>;                  // create_dir_all
pub(crate) fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()>;    // create or truncate, write_all, sync_all
pub(crate) fn copy_private_file(from: &Path, to: &Path) -> Result<()>;        // read, write_private_file
pub(crate) fn parent_of(path: &Path) -> PathBuf;                              // path.parent(), or "." when that is None or empty
pub(crate) fn sync_dir(path: &Path) -> Result<()>;                            // File::open(path)?.sync_all()
// fault.rs — `arm`, `disarm` and ALL_POINTS exist only under cfg(debug_assertions); in release builds `point` is an inline Ok(())
pub const ALL_POINTS: &[&str] = &["header.new_written", "header.prev_copied", "header.renamed"];   // later tasks append their points
pub fn arm(point: &'static str);   // this thread only; fires once, then disarms
pub fn disarm();
pub(crate) fn point(name: &'static str) -> Result<()>;   // Err(Error::InjectedFault { point: name }) if armed for `name`
// testkit.rs gains
pub fn t0() -> OffsetDateTime;   // 2026-12-01T00:00:00Z
pub fn k_header() -> Header;     // parsed from testdata/header-k.json
pub fn assert_private(dir: &Path);   // Unix: dir and every folder under it has mode & 0o777 == 0o700, every file 0o600; elsewhere it checks nothing
```
A relative root of one component, such as `mac-vault`, has the parent `""`, and opening `""` fails (seen). Every place in this stage that flushes or creates "the parent" of a path therefore uses `fsutil::parent_of`.

`vault.json` for the known set K (use this text as `testdata/header-k.json`; a real header has the same fields in the same order, pretty-printed):
```json
{ "format": 1, "vault_id": "000102030405060708090a0b0c0d0e0f", "kind": "invented", "key_generation": 1,
  "created_at": "2026-12-01T00:00:00Z", "passphrase_set_at": "2026-12-01T00:00:00Z",
  "kdf": { "algorithm": "argon2id", "version": 19, "memory_kib": 65536, "passes": 3, "lanes": 4, "salt": "101112131415161718191a1b1c1d1e1f" },
  "recovery": { "algorithm": "hkdf-sha256", "salt": "202122232425262728292a2b2c2d2e2f" },
  "wraps": { "passphrase": { "nonce": "808182838485868788898a8b8c8d8e8f9091929394959697", "ciphertext": "3d7fd4b86f3fb4726161ebd55be725bae185ad5ad07c6364fd0d09732623a62bfa44b39427a9f4697830a9995a279edb" },
             "recovery": { "nonce": "a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7", "ciphertext": "9af724de873629c2f9f6549e64a3ec8bd1efb7caccca14942a56d9a473e87078ea4eb277cee16bb77c82613554818f6a" } },
  "database": { "cipher_version": "4.20.0 community", "cipher_page_size": 4096, "cipher_hmac_algorithm": "HMAC_SHA512", "cipher_kdf_algorithm": "PBKDF2_HMAC_SHA512",
                "cipher_plaintext_header_size": 0, "cipher_memory_security": "ON", "temp_store": "MEMORY", "secure_delete": "ON", "foreign_keys": "ON",
                "journal_mode": "DELETE", "synchronous": "FULL" },
  "header_check": "edd1be66bca61a12b289e2323c19adf9487d4a5c37d51ed785facb542ca18b25" }
```
- **Canonical bytes** = `lp("croesus/v1/header")`, then `lp(value)` for every leaf above except `header_check`, in the order shown: numbers as `u32` (`key_generation` as `u64`), `kind` as its one byte, hex fields decoded, other text as UTF-8. For K that is 492 bytes. `header_check` = HMAC-SHA256 of those bytes under `subkey(data_key, id, Purpose::HeaderCheck)`.
- **`from_json`**, in this order:
  1. The bytes must parse as a JSON object, else `HeaderCorrupt { field: "json" }`.
  2. `format` is read before anything else: missing or not an unsigned number → `HeaderCorrupt { field: "format" }`; any value but 1 → `UnsupportedFormat`, whatever else the file holds.
  3. The whole object is parsed strictly: an unknown, missing or wrongly typed field → `HeaderCorrupt { field: "json" }`.
  4. Each field is checked and a failure names it by its dotted name (`"kind"`, `"kdf.algorithm"`, `"kdf.version"` ≠ 19, `"kdf.salt"`, `"recovery.algorithm"`, `"wraps.passphrase.nonce"`, `"database.journal_mode"`, …) in `HeaderCorrupt { field }`: a wrong length for a hex field (16, 16, 16, 24, 48, 24, 48, 32 bytes), `key_generation` < 1, a time not in exactly the form `YYYY-MM-DDTHH:MM:SSZ`, a `database.cipher_version` that is not 1 to 64 printable ASCII characters (space to `~`; the one free text of the header is bounded so that `lp` can always build the canonical bytes), and any other `database` value that differs from the text above.
  5. `kdf.check()` → `KdfOutOfRange`.
- **`write_atomic`**: (1) write `vault.json.new`, flushed; point `header.new_written`. (2) If the present `vault.json` passes `from_json`, copy it to `vault.json.prev`, flushed; point `header.prev_copied` (passed only when the copy was made). (3) Rename `vault.json.new` over `vault.json`; point `header.renamed`. (4) `sync_dir(root)`.
- **`load`**:
  1. `vault.json` reads and passes `from_json` → `Current`.
  2. `from_json` answered `UnsupportedFormat` or `KdfOutOfRange` → that error. There is no fallback from a header this program must not use.
  3. Otherwise (`vault.json` missing, unreadable or `HeaderCorrupt`) try `vault.json.prev`: it reads and passes → `Previous`.
  4. Neither file present → `NotFound`. `vault.json` missing and the previous copy bad → the previous copy's error. Otherwise the error from `vault.json`.
  A wrong passphrase never causes a fallback: `load` uses no key. What happens to `vault.json` after an unlock from the previous copy is step 9 of `unlock_with` in task 1.6b.
- [x] **Step 1: Write the failing test**
```rust
fn json(b: &[u8]) -> serde_json::Value { serde_json::from_slice(b).unwrap() }
const K: &[u8] = include_bytes!("testdata/header-k.json");
#[test] fn known_header_round_trips() { let h = Header::from_json(K).unwrap(); assert_eq!(json(&h.to_json()), json(K)); assert!(h.to_json().ends_with(b"}\n")); }
#[test] fn known_header_check() { let mut h = Header::from_json(K).unwrap(); let dk = SecretBytes::from_array(seq(0x40));
    assert_eq!(h.canonical_bytes().len(), 492); h.verify_check(&dk).unwrap();
    h.header_check = [0; 32]; h.seal(&dk); assert_eq!(to_hex(&h.header_check), "edd1be66bca61a12b289e2323c19adf9487d4a5c37d51ed785facb542ca18b25");
    assert!(matches!(h.verify_check(&SecretBytes::from_array(seq(0x41))), Err(Error::HeaderTampered)));
    h.key_generation = 2; assert!(matches!(h.verify_check(&dk), Err(Error::HeaderTampered))); }
#[test] fn bad_headers_are_refused_with_the_field_name() {
    let text = |j: &serde_json::Value| Header::from_json(&serde_json::to_vec(j).unwrap()).err().unwrap().to_string();
    let edit = |pointer: &str, v: serde_json::Value| { let mut j = json(K); *j.pointer_mut(pointer).unwrap() = v; text(&j) };
    assert_eq!(edit("/format", 2.into()), "vault.unsupported_format"); assert_eq!(edit("/format", "1".into()), "vault.header_corrupt field=format");
    assert_eq!(edit("/kdf/memory_kib", 1024.into()), "vault.kdf_out_of_range field=memory_kib");
    for (pointer, v, field) in [("/kind", "demo".into(), "kind"), ("/kdf/algorithm", "scrypt".into(), "kdf.algorithm"), ("/kdf/version", 16.into(), "kdf.version"),
        ("/kdf/salt", "00".into(), "kdf.salt"), ("/recovery/algorithm", "x".into(), "recovery.algorithm"), ("/wraps/passphrase/nonce", "8081".into(), "wraps.passphrase.nonce"),
        ("/database/cipher_page_size", 1024.into(), "database.cipher_page_size"), ("/database/journal_mode", "WAL".into(), "database.journal_mode"),
        ("/created_at", "2026-12-01 00:00:00".into(), "created_at"), ("/key_generation", 0.into(), "key_generation")] as [(&str, serde_json::Value, &str); 10] {
        assert_eq!(edit(pointer, v), format!("vault.header_corrupt field={field}")); }
    let mut extra = json(K); extra["note"] = "CANARY-7QX2M9KA".into(); assert_eq!(text(&extra), "vault.header_corrupt field=json");
    extra["format"] = 2.into(); assert_eq!(text(&extra), "vault.unsupported_format");       // a later format with a field this program does not know
    assert_eq!(Header::from_json(&K[..100]).err().unwrap().to_string(), "vault.header_corrupt field=json"); }
#[test] fn cipher_version_is_short_printable_text() {
    let with = |v: &str| { let mut j = json(K); j["database"]["cipher_version"] = v.into(); Header::from_json(&serde_json::to_vec(&j).unwrap()) };
    for good in ["4.20.0 community", "x", " !~", &"v".repeat(64)] { assert_eq!(with(good).unwrap().cipher_version, good); }
    for bad in ["", &"v".repeat(65), "4.20.0\ncommunity", "4.20.0 communaut\u{e9}", "4.20.0\u{7f}"] {
        assert_eq!(with(bad).err().unwrap().to_string(), "vault.header_corrupt field=database.cipher_version"); } }
#[test] fn interrupted_write_leaves_a_loadable_header() {
    for (point, expect_generation) in [("header.new_written", 1), ("header.prev_copied", 1), ("header.renamed", 2)] {
        /* fresh temp root; write_atomic(K header, generation 1); arm(point); write_atomic(same header with key_generation 2 and resealed) must be Err(InjectedFault) */
        let (h, source) = load(&paths).unwrap(); assert_eq!((h.key_generation, source), (expect_generation, HeaderSource::Current));
        /* then, disarmed: write_atomic(generation 3) is Ok and load() gives generation 3 */ } }
#[test] fn damaged_current_falls_back_to_previous() { /* write generation 1, then 2; truncate vault.json to 10 bytes; load() == (generation 1, Previous) */ }
#[test] fn writing_over_a_damaged_current_keeps_the_good_previous() { /* continue: write_atomic(generation 3); vault.json.prev still parses with generation 1; load() == (3, Current) */ }
#[test] fn a_later_format_is_never_replaced_by_the_previous_copy() {
    /* write generation 1, then 2; overwrite vault.json with K edited to "format": 2 plus an unknown field "new_field": 1; load() is Err(Error::UnsupportedFormat) */ }
#[test] fn missing_header_is_not_found() { /* empty temp root: load() is Err(Error::NotFound) */ }
#[test] fn missing_current_with_a_bad_previous_gives_the_previous_error() {
    /* only vault.json.prev exists, holding 10 bytes of K: load() is Err(Error::HeaderCorrupt { field: "json" }) */ }
#[cfg(unix)] #[test] fn header_files_are_private() { /* after two write_atomic calls: assert_private(paths.root()) (this covers vault.json and vault.json.prev) */ }
#[test] fn sibling_paths_ignore_a_trailing_separator() { assert_eq!(VaultPaths::new("/x/Croesus/").sibling(".old"), PathBuf::from("/x/Croesus.old"));
    assert_eq!(VaultPaths::new("/x/Croesus").snapshots(), PathBuf::from("/x/Croesus.snapshots")); assert_eq!(VaultPaths::new("v").sibling(".old"), PathBuf::from("v.old")); }
#[test] fn the_parent_of_a_bare_name_is_the_current_folder() {
    assert_eq!(parent_of(Path::new("mac-vault")), PathBuf::from(".")); assert_eq!(parent_of(Path::new("/x/Croesus")), PathBuf::from("/x")); sync_dir(&parent_of(Path::new("v"))).unwrap(); }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::header` does not compile: `cannot find type `Header` in this scope` (E0433, labelled "use of undeclared type `Header`"), and the same kind of error for `load`, `write_atomic` and the other names.
- [x] **Step 3: Implement the Produces list** as the four rules above say. Times are written with `time::format_description::well_known::Rfc3339` after converting to UTC and `replace_nanosecond(0)` (without the conversion a time with another offset would be written in a form `from_json` refuses). `fault::point` uses a thread-local cell.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::header`
- [x] **Step 5: Commit** — `git add Cargo.toml Cargo.lock crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add vault header with integrity check and atomic write"`

### Task 1.4: Recovery key
**Files:**
- Create: `crates/core/src/vault/recovery.rs`
- Modify: `crates/core/src/vault/mod.rs` (`mod recovery; pub use recovery::RecoveryKey;`), `crates/core/src/vault/secret.rs` (two tests), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/plan.md` (tick 1.4)
- Test: unit tests in `recovery.rs` and `secret.rs`

**Interfaces:**
- Consumes: `SecretBytes` (1.1a).
- Produces:
```rust
#[derive(zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct RecoveryKey { /* private: SecretBytes<32> */ }   // Debug prints "RecoveryKey(..)"
impl RecoveryKey {
    pub fn generate() -> Result<Self>;          // 32 bytes of operating-system randomness
    pub fn parse(text: &str) -> Result<Self>;   // Error::RecoveryKeyLength, or Error::RecoveryKeyGroups { groups } (numbered from 1, ascending)
    pub fn to_display(&self) -> String;         // 13 groups of 5 characters joined by "-": 77 characters
    pub(crate) fn from_bytes(b: [u8; 32]) -> Self;  pub(crate) fn expose(&self) -> &[u8; 32]; }
```
The form, exactly:
```text
alphabet  "0123456789ABCDEFGHJKMNPQRSTVWXYZ"   (a character's value is its index, 0 to 31; there is no I, L, O or U)
values    the 256 key bits followed by four 0 bits, cut into 52 five-bit values, first bit first
group g   (g = 1..13) is values[4(g-1) .. 4g] as four characters, then one check character
mul_x(v)  = { let s = v << 1; if s & 0x20 != 0 { s ^ 0x25 } else { s } }      (multiply by x in GF(32), polynomial x^5 + x^2 + 1)
check     c = g; for d in the group's four values { c = mul_x(c) ^ d }; c = mul_x(c); the check character is alphabet[c]
parse     drop spaces, tabs, line ends ('\n', '\r') and '-'; make ASCII letters upper case (any other character is kept and is outside the alphabet);
          since the security review, finding F33: first read full-width ASCII (U+FF01 to U+FF5E) as ASCII, and drop any Unicode white space, every dash of
          Unicode's category Pd, the minus sign U+2212, the soft hyphen U+00AD and the invisible U+200B to U+200D, U+2060 and U+FEFF, as a copy from a
          document or a notes app may put them in;
          read O as 0, and I and L as 1; exactly 65 characters must remain, else RecoveryKeyLength.
          A group is wrong if it holds a character outside the alphabet, if its check character differs, or (group 13) if the low four bits of its fourth value are not zero.
```
- [x] **Step 1: Write the failing test**
```rust
const K_TEXT: &str = "C1GPG-4RV4N-CNK62-ET39Z-D9NPA-RVBEM-DXR77-2WKKP-EHTQ3-CXVRW-F5X7H-PZ3XB-FSZGQ";
#[test] fn known_displays() { assert_eq!(RecoveryKey::from_bytes(seq(0x60)).to_display(), K_TEXT);
    assert_eq!(RecoveryKey::from_bytes([0x00; 32]).to_display(), "00005-0000A-0000F-0000M-0000H-0000Y-0000V-0000D-00008-00007-00002-0000S-0000W");
    assert_eq!(RecoveryKey::from_bytes([0xff; 32]).to_display(), "ZZZZ8-ZZZZ7-ZZZZ2-ZZZZS-ZZZZW-ZZZZK-ZZZZP-ZZZZ0-ZZZZ5-ZZZZA-ZZZZF-ZZZZM-ZZZGF"); }
#[test] fn round_trip() { for _ in 0..100 { let k = RecoveryKey::generate().unwrap(); assert_eq!(RecoveryKey::parse(&k.to_display()).unwrap().expose(), k.expose()); } }
#[test] fn forgiving_input_parses() {
    for typed in [K_TEXT.to_lowercase(), K_TEXT.replace('-', " "), K_TEXT.replace('-', ""), format!("  {}\n", K_TEXT.replace('-', " - ")),
                  K_TEXT.replacen('1', "l", 1), K_TEXT.replacen('1', "I", 1)] { assert_eq!(RecoveryKey::parse(&typed).unwrap().expose(), &seq::<32>(0x60)); }
    assert_eq!(RecoveryKey::parse("oooo5 OOOOa 0000f 0000m 0000h 0000y 0000v 0000d 00008 00007 00002 0000s 0000w").unwrap().expose(), &[0u8; 32]); }
// Added by the security review, finding F33:
#[test] fn a_copied_key_with_other_dashes_and_spaces_parses() { /* K_TEXT in full-width form, after U+FEFF, with U+200B after each '-', and with each '-' replaced by U+00AD,
       U+2010 to U+2014, U+2212, U+00A0, U+202F, U+2009, U+3000 or U+FF0D, parses to seq(0x60); with '-' as U+2013 and one 'C' as 'U' it names group 1;
       with '-' as '_' it is RecoveryKeyLength */ }
#[test] fn one_wrong_character_names_its_group() { let clean: Vec<char> = K_TEXT.replace('-', "").chars().collect();
    for i in 0..65 { for c in "0123456789ABCDEFGHJKMNPQRSTVWXYZ".chars().filter(|c| *c != clean[i]) { let mut t = clean.clone(); t[i] = c;
        assert!(matches!(RecoveryKey::parse(&t.iter().collect::<String>()), Err(Error::RecoveryKeyGroups { groups }) if groups == vec![(i / 5 + 1) as u8])); } } }
#[test] fn swapped_neighbours_and_swapped_groups_are_caught() {
    assert!(matches!(RecoveryKey::parse(&K_TEXT.replacen("C1GPG", "1CGPG", 1)), Err(Error::RecoveryKeyGroups { groups }) if groups == vec![1]));
    assert!(matches!(RecoveryKey::parse(&K_TEXT.replacen("C1GPG-4RV4N", "4RV4N-C1GPG", 1)), Err(Error::RecoveryKeyGroups { groups }) if groups == vec![1, 2])); }
// Added by the security review, finding F11:
#[test] fn debug_prints_nothing_of_the_key() { assert_eq!(format!("{:?}", RecoveryKey::from_bytes(seq(0x60))), "RecoveryKey(..)"); }
#[test] fn other_bad_input() { assert!(matches!(RecoveryKey::parse("C1GPG-4RV4N"), Err(Error::RecoveryKeyLength)));
    assert!(matches!(RecoveryKey::parse(&K_TEXT.replacen('C', "U", 1)), Err(Error::RecoveryKeyGroups { groups }) if groups == vec![1]));
    assert!(matches!(RecoveryKey::parse(&K_TEXT.replace("FSZGQ", "FSZHN")), Err(Error::RecoveryKeyGroups { groups }) if groups == vec![13]));   // H = 17: a padding bit is set
}
// secret.rs: `secret_types_are_wiped_on_drop` (1.1a) gains `wiped::<crate::vault::recovery::RecoveryKey>();`, and:
#[test] fn wiping_clears_every_secret_type() {   // the derived `Drop` runs the same per-field wiping as `zeroize()`
    let mut s = SecretBytes::from_array([0xab; 32]); s.zeroize(); assert_eq!(s.expose(), &[0; 32]);
    let mut p = Passphrase::new(P1); p.zeroize(); assert!(p.expose().is_empty());
    let mut k = RecoveryKey::from_bytes([0xab; 32]); k.zeroize(); assert_eq!(k.expose(), &[0; 32]); }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::recovery` does not compile: `cannot find type `RecoveryKey` in this scope` (E0433, labelled "use of undeclared type `RecoveryKey`"), and the same kind of error for `Error`.
- [x] **Step 3: Implement the Produces list in `recovery.rs`** exactly as the form above says; intermediate strings holding key characters are `zeroize::Zeroizing`. `parse` builds the key in a `Zeroizing<[u8; 32]>` and copies it with `SecretBytes::from_slice`; `from_bytes` takes the key by value and is for tests.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::recovery`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add recovery key with per-group check characters"`

### Task 1.5a: Encrypted database and upgrades
**Files:**
- Create: `crates/core/src/vault/db.rs`, `crates/core/migrations/0001_vault.sql`
- Modify: `crates/core/src/vault/mod.rs` (`pub(crate) mod db;`), `crates/core/src/vault/fault.rs` (append `"migrate.applied_uncommitted"`), `crates/core/src/vault/testkit.rs`, `Cargo.toml` and `crates/core/Cargo.toml` (`rusqlite`), `Cargo.lock`, `deny.toml`, `justfile` (`test` runs the one ignored test alone), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/plan.md` (section 4: `rusqlite` locked)
- Test: unit tests in `db.rs`, one of them ignored by `cargo test` and run alone by `just test`; `just audit` for the licence exception

**Interfaces:**
- Consumes: `SecretBytes`, `to_hex` (1.1a); `VaultId` (1.3a); `fault::point`, `fsutil::write_private_file`, `testkit::assert_private` (1.3b).
- Produces:
```rust
#[derive(Debug, Clone, Copy)] pub(crate) struct Migration { pub number: u32, pub name: &'static str, pub sql: &'static str }
pub(crate) const MIGRATIONS: &[Migration] = &[Migration { number: 1, name: "vault", sql: include_str!("../../migrations/0001_vault.sql") }];
pub(crate) const NOT_SQLITE: i32 = -1;  pub(crate) const SETTING_DIFFERS: i32 = -2;  pub(crate) const INTEGRITY: i32 = -3;   // Error::Database codes that SQLite does not give
pub(crate) fn map_sqlite(e: rusqlite::Error) -> Error;   // SqliteFailure(f, _) and SqlInputError { error: f, .. } -> Error::Database { code: f.extended_code };
                                                         // any other rusqlite error -> Database { code: NOT_SQLITE }
pub(crate) fn open(path: &Path, key: &SecretBytes<32>) -> Result<rusqlite::Connection>;   // extended code 26 after the key -> Error::HeaderDatabaseMismatch
pub(crate) fn verify_settings(conn: &rusqlite::Connection) -> Result<()>;                 // reads every setting back; a difference -> Error::Database { code: SETTING_DIFFERS }
pub(crate) fn migrate(conn: &mut rusqlite::Connection, list: &[Migration],
                      before_upgrade: &mut dyn FnMut(&rusqlite::Connection) -> Result<()>) -> Result<u32>;   // returns how many files it applied
pub(crate) fn write_identity(conn: &rusqlite::Connection, id: &VaultId, key_generation: u64) -> Result<()>;   // vault_meta rows "vault_id" (hex) and "key_generation" (decimal)
pub(crate) fn check_identity(conn: &rusqlite::Connection, id: &VaultId, key_generation: u64) -> Result<()>;   // Error::HeaderDatabaseMismatch
// testkit.rs gains: every file of MIGRATIONS, then Migration { number: MIGRATIONS.len() as u32 + 1, name: "test", sql: "CREATE TABLE test_upgrade(x);" }
pub fn one_more() -> Vec<db::Migration>;
```
`open`: when `path` does not exist, `fsutil::write_private_file(path, b"")` first (see "Private files"); then `Connection::open`; then exactly this, in this order, with `execute_batch` (the key statement is built in a `zeroize::Zeroizing<String>`); then `verify_settings`. Extended code 26 ("not a database") from any statement after the key is `Error::HeaderDatabaseMismatch`: with a wrong key `PRAGMA journal_mode = DELETE` is the first statement that reads the file and fails there (seen; `synchronous` and the first read fail the same way).
```sql
PRAGMA cipher_log_level = NONE;               -- first: SQLCipher otherwise logs "ERROR CORE ..." (standard error on Linux, the system log on a Mac)
PRAGMA cipher_memory_security = ON;           -- accepted before the key (seen); reads back as 1
PRAGMA key = "x'<64 lower-case hex digits>'";
PRAGMA cipher_page_size = 4096;  PRAGMA cipher_hmac_algorithm = HMAC_SHA512;  PRAGMA cipher_kdf_algorithm = PBKDF2_HMAC_SHA512;
PRAGMA cipher_plaintext_header_size = 0;  PRAGMA temp_store = MEMORY;
PRAGMA secure_delete = ON;  PRAGMA foreign_keys = ON;  PRAGMA journal_mode = DELETE;  PRAGMA synchronous = FULL;
SELECT count(*) FROM sqlite_master;           -- the first read of the schema (a wrong key has already failed at journal_mode)
```
`crates/core/migrations/0001_vault.sql`, exactly (never edited after merge):
```sql
CREATE TABLE vault_meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL) STRICT, WITHOUT ROWID;
CREATE TABLE settings (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL) STRICT, WITHOUT ROWID;
CREATE TABLE log (id INTEGER PRIMARY KEY, at TEXT NOT NULL, code TEXT NOT NULL, rows TEXT NOT NULL CHECK (json_valid(rows) AND json_type(rows) = 'array')) STRICT;
CREATE TABLE secrets (name TEXT PRIMARY KEY NOT NULL, value BLOB NOT NULL, updated_at TEXT NOT NULL) STRICT, WITHOUT ROWID;
CREATE TABLE documents (id INTEGER PRIMARY KEY AUTOINCREMENT, vault_file TEXT NOT NULL UNIQUE, cipher_sha256 TEXT NOT NULL, byte_len INTEGER NOT NULL, created_at TEXT NOT NULL) STRICT;
```
- [x] **Step 1: Write the failing test.** In these tests `conn` comes from `open` alone unless a test says it is up to date, `n = MIGRATIONS.len() as i64` (1 in this stage; written this way so the tests stay true when a later stage adds a file), and `db` is a path in a folder made with `fsutil::create_private_dir` inside a new temporary folder (a temporary folder itself has the default mode, `0o755` here).
  `wrong_key_prints_nothing_to_standard_error` cannot run itself as a child process to capture standard error: `scripts/check-net-boundary.sh` refuses starting a program anywhere under `crates/*/src/` (note 0006). It points SQLCipher's log at a file instead and raises the level to the one a new process starts with. Both settings hold for the whole process, and any other test's `open` reading the level back while it is raised would fail, so `cargo test` ignores it and `just test` runs it alone (note 0010).
```rust
fn key(b: u8) -> SecretBytes<32> { SecretBytes::from_array([b; 32]) }
fn user_version(c: &rusqlite::Connection) -> i64 { c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap() }
fn table_exists(c: &rusqlite::Connection, name: &str) -> bool {
    c.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [name], |r| r.get::<_, i64>(0)).unwrap() == 1 }
#[test] fn file_has_no_readable_header_or_marker() { /* open(&db, &key(7)); CREATE TABLE t(x); INSERT 'CANARY-7QX2M9KA'; close */ let bytes = std::fs::read(&db).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3")); assert!(!bytes.windows(15).any(|w| w == b"CANARY-7QX2M9KA")); }
#[cfg(unix)] #[test] fn database_file_is_private() { /* as above, on a path that did not exist: assert_private(db.parent().unwrap()) */ }
#[test] fn wrong_key_fails_on_first_read() { /* as above, then: */ assert!(matches!(open(&db, &key(1)), Err(Error::HeaderDatabaseMismatch))); }
fn log_to(c: &rusqlite::Connection, file: &Path) { let set = |sql: &str| c.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();   // a new process's level, into a file
    assert_eq!(set(&format!("PRAGMA cipher_log = '{}'", file.display())), "0"); assert_eq!(set("PRAGMA cipher_log_level = WARN"), "WARN"); }
#[test] #[ignore = "changes SQLCipher's process-wide log settings; `just test` runs it alone"]
fn wrong_key_prints_nothing_to_standard_error() { /* make a database with key(7) at `db`; conn = open(a second such path, &key(8)); log = a file beside it */ log_to(&conn, &log);
    assert!(matches!(open(&db, &key(1)), Err(Error::HeaderDatabaseMismatch)));
    conn.execute_batch(if cfg!(target_vendor = "apple") { "PRAGMA cipher_log = device;" } else { "PRAGMA cipher_log = stderr;" }).unwrap();   // closes the file: writes out its buffer
    assert_eq!(String::from_utf8(std::fs::read(&log).unwrap()).unwrap(), ""); }
#[test] fn every_setting_reads_back() { let text = |p: &str| conn.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, String>(0)).unwrap();
    let int = |p: &str| conn.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!([text("cipher_log_level"), text("cipher_page_size"), text("cipher_hmac_algorithm"), text("cipher_kdf_algorithm"), text("cipher_plaintext_header_size"),
                text("cipher_memory_security"), text("cipher_use_hmac"), text("fast_kdf_iter"), text("cipher_hmac_salt_mask"), text("cipher_hmac_pgno"), text("journal_mode")],
               ["NONE", "4096", "HMAC_SHA512", "PBKDF2_HMAC_SHA512", "0", "1", "1", "2", "3a", "le", "delete"]);   // fast_kdf_iter, the salt mask and pgno since the security review, finding F9
    assert_eq!([int("temp_store"), int("secure_delete"), int("foreign_keys"), int("synchronous")], [2, 1, 1, 2]); verify_settings(&conn).unwrap();
    /* after PRAGMA synchronous = OFF on the same connection: verify_settings is Err(Error::Database { code: SETTING_DIFFERS }) */ }
// Added by the security review, finding F8: the header's own constants and open's settings are separate lists, tied only here.
#[test] fn the_header_records_the_settings_the_database_reads_back() { /* new_vault: each field of vault.json's "database" block equals PRAGMA <field> read back on s.conn()
       (the words ON/OFF, FULL, MEMORY and the like turned into SQLite's numbers, journal_mode in lower case); every name in TEXT_SETTINGS and INTEGER_SETTINGS is in that block
       or in NOT_RECORDED (cipher_log_level, and the settings SQLCipher 4's format fixes) */ }
// Added by the security review, finding F9:
#[test] fn a_format_setting_left_to_the_library_is_read_back() { /* on a fresh connection, after PRAGMA cipher_hmac_pgno = be, and on another after PRAGMA fast_kdf_iter = 3:
       verify_settings is Err(Error::Database { code: SETTING_DIFFERS }) */ }
#[test] fn migration_0001_creates_exactly_five_tables() { /* after migrate(.., &MIGRATIONS[..1], ..): the names in sqlite_master where type='table' and name not like
       'sqlite_%', sorted, are ["documents","log","secrets","settings","vault_meta"]; an INSERT into log with rows '{"a":1}' fails */ }
#[test] fn every_migration_file_is_listed_in_order() { /* the file names in crates/core/migrations/ (env!("CARGO_MANIFEST_DIR")), sorted, are
       format!("{:04}_{}.sql", m.number, m.name) for each m of MIGRATIONS; MIGRATIONS[i].number is i + 1 and its sql is that file's text */ }
#[test] fn migrations_apply_once() { assert_eq!(migrate(&mut conn, MIGRATIONS, &mut |_| Ok(())).unwrap() as i64, n); assert_eq!(user_version(&conn), n);
    assert_eq!(migrate(&mut conn, MIGRATIONS, &mut |_| Ok(())).unwrap(), 0); }
#[test] fn upgrade_calls_the_backup_hook_first_and_only_when_data_exists() { let more = one_more(); let mut calls = 0;
    migrate(&mut conn, MIGRATIONS, &mut |_| { calls += 1; Ok(()) }).unwrap(); assert_eq!(calls, 0);                       // a new database: no backup
    migrate(&mut conn, &more, &mut |c| { calls += 1; assert_eq!(user_version(c), n); assert!(!table_exists(c, "test_upgrade")); Ok(()) }).unwrap();
    assert_eq!((calls, user_version(&conn)), (1, n + 1));
    migrate(&mut conn, &more, &mut |_| { calls += 1; Ok(()) }).unwrap(); assert_eq!(calls, 1); }
#[test] fn failing_hook_stops_the_upgrade() { /* conn up to date; the hook returns Err(Error::UpgradeNeedsBackup): migrate(.., &one_more(), ..) is that error,
       user_version stays n, test_upgrade is absent */ }
#[test] fn failed_migration_rolls_back() { /* conn up to date; the list is MIGRATIONS plus number n + 1 with sql "CREATE TABLE z(x); CREATE TABLE z(x);":
       migrate is Err(Error::Database { code: 1 }), user_version stays n, table z is absent */ }
#[cfg(debug_assertions)] #[test] fn interrupted_migration_rolls_back() { /* conn up to date; fault::arm("migrate.applied_uncommitted"); migrate(.., &one_more(), ..)
       is Err(InjectedFault), user_version n, test_upgrade absent; run again disarmed: user_version n + 1 */ }
#[test] fn newer_database_is_refused() { /* PRAGMA user_version = 99; migrate is Err(Error::DatabaseTooNew) */ }
#[test] fn identity_cross_check() { /* conn up to date; write_identity(id seq(0x00), 1): check with seq(0x00), 1 is Ok; with seq(0x01), 1 and with seq(0x00), 2
       it is Err(Error::HeaderDatabaseMismatch) */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::db` does not compile: `cannot find function `open` in this scope` (E0425), and the same kind of error for `migrate`, `MIGRATIONS` and the other names. Once `rusqlite` is in the lock, `just audit` fails too: `licenses FAILED`, naming `sqlcipher-src` and the licences `blessing` and `WTFPL`. (To see the noise the standard-error test guards against, leave out the first pragma and its line in `verify_settings` once: the ignored test fails, its log file holding three `ERROR CORE …` lines. SQLCipher buffers a log file, so the test reads it only after pointing the log elsewhere, which closes it.)
- [x] **Step 3: Implement the Produces list in `db.rs`, add the licence exception and the line in the `justfile`.**
  `migrate`: read `PRAGMA user_version` (= number of the last file applied); above the highest number in `list` → `DatabaseTooNew`; if it is 1 or more and at least one file is pending, call `before_upgrade` once and return its error unchanged if it fails; then for each pending file, in one transaction: `execute_batch(sql)`, `fault::point("migrate.applied_uncommitted")`, `PRAGMA user_version = <number>`, commit. `Connection::open` appears nowhere else in the workspace. `map_sqlite` also takes `SqlInputError`: `rusqlite` 0.43.0 gives a statement that SQLite refuses at a known place in its text (`CREATE TABLE` of a table that exists, as in `failed_migration_rolls_back`) in that form, not as `SqliteFailure`.
  In the `justfile`, `test` gains, after `cargo test --locked`, the line `cargo test --locked --package croesus-core --lib -- --ignored --exact vault::db::tests::wrong_key_prints_nothing_to_standard_error`, piped through `awk '{ print } /^test result: ok\. 1 passed;/ { ran = 1 } END { if (!ran) { print "test: the ignored test did not run" > "/dev/stderr"; exit 1 } }'`. Without the `awk` check a renamed or moved test runs as `0 passed … filtered out` and the target still passes (seen; the check was added by the review of tasks 1.5a to 1.6c).
  In `deny.toml`, inside `[licenses]` and before the `[licenses.private]` line, add the three lines below (ran: with them `cargo deny --locked check` ends `licenses ok`). `sqlcipher-src` 420.0.0 declares `MIT AND BSD-3-Clause AND blessing AND WTFPL`: `blessing` is SQLite's own public-domain text and `WTFPL` covers the libtomcrypt files in the package, which neither a Linux nor a Mac build compiles. Neither restricts use or asks for this project's source. The exception is for this one crate; the two licences do not join the general `allow` list.
```toml
exceptions = [
    { crate = "sqlcipher-src", allow = ["blessing", "WTFPL"] },
]
```
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::db` (one test ignored), then `just test`, which also runs the ignored test alone, then `just audit` ends `advisories ok, bans ok, licenses ok, sources ok`.
- [x] **Step 5: Commit** — `git add Cargo.toml Cargo.lock deny.toml justfile crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add encrypted database with explicit settings and numbered upgrades"`

### Task 1.5b: Settings and the log
**Files:**
- Create: `crates/core/src/settings.rs`, `crates/core/src/log.rs`
- Modify: `crates/core/src/lib.rs` (`pub mod log; pub mod settings;`), `crates/core/src/vault/testkit.rs` (`up_to_date_conn`), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/plan.md` (tick 1.5)
- Test: unit tests in both new files

**Interfaces:**
- Consumes: `vault::db::map_sqlite` (1.5a); in tests `vault::testkit::t0` (1.3b) and `testkit::up_to_date_conn`, which this task adds over `db::{open, migrate, MIGRATIONS}`: `SecretBytes` is private to `vault`, so tests outside it cannot make a key for `db::open` themselves.
- Produces:
```rust
// settings.rs
pub const IDLE_LOCK_DEFAULT_SECONDS: u32 = 300;  pub const IDLE_LOCK_MIN_SECONDS: u32 = 60;  pub const IDLE_LOCK_MAX_SECONDS: u32 = 1800;
pub(crate) fn get(conn: &rusqlite::Connection, key: &str) -> Result<Option<String>>;
pub(crate) fn set(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<()>;
pub fn idle_lock_seconds(conn: &rusqlite::Connection) -> Result<u32>;                         // key "idle_lock_seconds"; 300 when absent
pub fn backup_destination(conn: &rusqlite::Connection) -> Result<Option<PathBuf>>;            // key "backup_destination"
pub fn set_backup_destination(conn: &rusqlite::Connection, folder: &Path) -> Result<()>;
pub fn last_backup_at(conn: &rusqlite::Connection) -> Result<Option<time::OffsetDateTime>>;   // key "last_backup_at", RFC 3339
pub(crate) fn set_last_backup_at(conn: &rusqlite::Connection, now: time::OffsetDateTime) -> Result<()>;
pub(crate) fn time_text(time: time::OffsetDateTime) -> Result<String>;                     // UTC to the whole second, RFC 3339, as the header writes it; log.rs uses it too
// log.rs
#[non_exhaustive] #[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogCode { VaultCreated, PassphraseChanged, RecoveryUsed, RecoveryKeyReplaced, KeysRotated, BackupWritten, DatabaseUpgraded }
impl LogCode { pub fn as_str(&self) -> &'static str; }   // "vault.created", "vault.passphrase_changed", "vault.recovery_used", "vault.recovery_key_replaced",
                                                         // "vault.keys_rotated", "backup.written", "database.upgraded"
pub fn record(conn: &rusqlite::Connection, code: LogCode, rows: &[i64]) -> Result<()>;       // section 5.3: record_at with time::OffsetDateTime::now_utc()
pub fn record_at(conn: &rusqlite::Connection, code: LogCode, rows: &[i64], now: time::OffsetDateTime) -> Result<()>;
// testkit.rs gains: `conn` of the test conventions, in a new temporary folder (returned, so that it lives as long as the connection),
// opened with db::open and the key [7; 32], then db::migrate(.., db::MIGRATIONS, &mut |_| Ok(()))
pub fn up_to_date_conn() -> (tempfile::TempDir, rusqlite::Connection);
```
- [x] **Step 1: Write the failing test** (`conn` is up to date in all of them: `let (_dir, conn) = testkit::up_to_date_conn();`)
```rust
#[test] fn idle_lock_defaults_to_300() { assert_eq!(idle_lock_seconds(&conn).unwrap(), 300); set(&conn, "idle_lock_seconds", "120").unwrap(); assert_eq!(idle_lock_seconds(&conn).unwrap(), 120); }
#[test] fn backup_settings_round_trip() { assert_eq!(backup_destination(&conn).unwrap(), None); assert_eq!(last_backup_at(&conn).unwrap(), None);
    set_backup_destination(&conn, Path::new("/invented/drive")).unwrap(); set_last_backup_at(&conn, t0()).unwrap();
    assert_eq!(backup_destination(&conn).unwrap(), Some("/invented/drive".into())); assert_eq!(last_backup_at(&conn).unwrap(), Some(t0())); }
#[test] fn record_at_writes_code_time_and_rows() { record_at(&conn, LogCode::VaultCreated, &[1, 2], t0()).unwrap();
    assert_eq!(conn.query_row("SELECT at, code, rows FROM log", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).unwrap(),
               ("2026-12-01T00:00:00Z".into(), "vault.created".into(), "[1,2]".into())); }
```
  Added to the plan's list by task 1.5b, one for each choice step 3 makes where the plan was silent (note 0010):
```rust
// settings.rs
#[test] fn stored_values_that_do_not_fit_are_refused() { /* idle_lock_seconds stored as "60" and "1800" reads back as 60 and 1800; stored as each of "59", "1801", "0",
       "-300", "300.0", "", "five minutes" it is Err(Error::SettingOutOfRange { key: "idle_lock_seconds" }); last_backup_at stored as "2026-12-01" is
       Err(Error::SettingOutOfRange { key: "last_backup_at" }) */ }
#[cfg(unix)] #[test] fn destination_that_is_not_utf8_is_refused() { /* set_backup_destination with the bytes b"/invented/\xff" is
       Err(Error::Io { op: "path", kind: InvalidInput }); backup_destination stays None */ }
// log.rs
#[test] fn codes_are_stable_text() { /* as_str of the seven codes, in order, are the seven texts of the Produces list */ }
#[test] fn record_writes_the_present_time_to_the_second() { /* record(&conn, LogCode::BackupWritten, &[]): `at` parses as RFC 3339, lies between the time before
       (to the whole second) and after the call, and has 20 characters; code "backup.written"; rows "[]" */ }
#[test] fn time_before_the_year_0_is_refused() { /* record_at at -0001-01-01T00:00:00Z is Err(Error::Io { op: "time", kind: InvalidInput }); the log has no row */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core settings:: && cargo test -p croesus-core log::` does not compile: `cannot find function `idle_lock_seconds` in this scope` (E0425), the same for `record_at`, `cannot find type `LogCode` in this scope` (E0433), and `unresolved import `crate::vault::testkit::up_to_date_conn`` (E0432) until step 3 adds it.
- [x] **Step 3: Implement the Produces list.** `set` is an upsert. A folder path that is not UTF-8 is refused with `Error::Io { op: "path", kind: InvalidInput }`. The setter for the idle time lives on the session (1.6b), because lengthening it needs a `&Reauth`.
  Where the plan was silent (note 0010): a stored `idle_lock_seconds` that is not a whole number from 60 to 1800 is `Error::SettingOutOfRange { key: "idle_lock_seconds" }`, neither clamped nor replaced by the default; a stored `last_backup_at` that is not RFC 3339 is `SettingOutOfRange { key: "last_backup_at" }`. `set_last_backup_at` and `record_at` write the time with `time_text`: in UTC to the whole second, the form of the header; a time with no RFC 3339 form (before the year 0) is `Error::Io { op: "time", kind: InvalidInput }`. `rows` is written as `[` the numbers joined by `,` `]`. `set_last_backup_at` carries `expect(dead_code)` outside test builds until task 1.8a.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core settings:: && cargo test -p croesus-core log::`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add settings and log rows in the encrypted database"`

### Task 1.6a: Locks, the staged folder swap and repair
**Files:**
- Create: `crates/core/src/vault/lockfile.rs`, `crates/core/src/vault/swap.rs`
- Modify: `crates/core/src/vault/mod.rs` (`mod lockfile; mod swap; pub use swap::{repair_interrupted, Repair};`), `crates/core/src/vault/fsutil.rs`, `crates/core/src/vault/fault.rs` (append the four `swap.*` points), `docs/decisions/0010-vault-format-and-behaviour.md`
- Test: unit tests in both new files (plain folders and files; no keys)

**Interfaces:**
- Consumes: `VaultPaths`, `fsutil`, `fault::point`, `header::load`, `testkit::k_header` (1.3b).
- Produces:
```rust
// lockfile.rs — files are opened with create(true), never truncated, never deleted; std::fs::File::try_lock; TryLockError::WouldBlock -> Error::InUse;
// a missing folder -> Error::NotFound; mode 0o600 when created, and set to 0o600 only once the lock is held (a refused program changes nothing)
pub(crate) struct VaultLock { /* File */ }  impl VaultLock { pub(crate) fn acquire(paths: &VaultPaths) -> Result<Self>; }   // <root>/vault.lock, held for a session's life
pub(crate) struct SwapLock { /* File */ }   impl SwapLock { pub(crate) fn acquire(paths: &VaultPaths) -> Result<Self>; }    // <root>.swap.lock; parent folder missing -> Error::NotFound
// swap.rs
pub(crate) const MARKER: &str = "COMPLETE";
pub(crate) const IGNORED: [&str; 2] = ["vault.lock", ".DS_Store"];   // a folder holding only these counts as empty
pub(crate) fn holds_vault(root: &Path) -> bool;                      // vault.json, vault.json.prev or croesus.db is present
pub(crate) fn is_empty_or_absent(root: &Path) -> Result<bool>;       // absent, or a folder holding nothing but IGNORED names; a file at root is not empty
pub(crate) fn refuse_real_in_debug(paths: &VaultPaths) -> Result<()>;
pub(crate) fn refuse_unusable(paths: &VaultPaths) -> Result<()>;    // added by the security review: a root that is not a name -> FolderUnusable { reason: "name" } (F25, F30);
                                                                     // R, O, N or T a symbolic link -> FolderUnusable { reason: "link" } (F19, F26)
pub(crate) enum OldFolder<'a> { Discard, KeepAs(&'a Path) }
pub(crate) fn install(paths: &VaultPaths, held: &SwapLock, old: OldFolder<'_>) -> Result<()>;   // puts <root>.rotating in place of <root>
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Repair { Nothing, DiscardedUnfinished, RolledBack, FinishedCleanup }
pub(crate) fn repair_siblings(paths: &VaultPaths, held: &SwapLock) -> Result<Repair>;   // rows 1 to 5 below: touches nothing inside a root that holds a vault
pub(crate) fn repair_in_root(paths: &VaultPaths, held: &VaultLock) -> Result<Repair>;   // rows 6 and 7 below
pub fn repair_interrupted(paths: &VaultPaths) -> Result<Repair>;
// fsutil.rs
pub(crate) fn remove_tree_marker_last(dir: &Path, marker: &str) -> Result<()>;   // delete everything in dir except <dir>/<marker> (links themselves, not their targets);
                                                                                 // flush dir; then the marker (if there), then dir; flush its parent.
                                                                                 // A dir that is itself a link is removed as a link (security review, F19 and F26)
```
`refuse_real_in_debug` returns `Ok(())` at once in a release build (`if !cfg!(debug_assertions)`, not `#[cfg]`, so that the same code is used in both builds). In a debug build it reads the header with `header::load(paths)`, with `header::load` on `<root>.old` and with `header::load` on `<root>.rotating` (N added by the security review, finding F21: a create or a restore into an empty folder stopped before its rename leaves a real vault in N alone, which row 5 deleted); any one that loads and says `Real` → `Err(RealVaultInDevBuild)`; a header that does not load, when the root or `<root>.old` holds a vault (`holds_vault`) or `<root>.rotating` holds `vault.json` or `vault.json.prev` → that load's error, unchanged (`HeaderCorrupt`, or `NotFound` for a database with no header): the kind of such a vault cannot be read, so it may be real (added by the security review, finding F32: restore set such a vault aside, and unlock and the repair changed files inside it, before the load failed); anything else → `Ok(())`. `<root>.rotating` with no header file is let through, because it has none while it is being built. In a debug build, then, a vault whose header does not load is not restored over in place; a release build sets it aside as before. Both are read, not `<root>.old` only when the first fails: an invented vault staged in place of a real one and not committed would otherwise be rolled back, which moves the real one. It takes no lock and writes nothing, so a debug build refuses a real vault before it has touched it.

`refuse_unusable` (added by the security review, findings F19 and F26, as `refuse_links`; named so and given its first check by findings F25 and F30): a root whose last part is not a name (`Path::file_name` is `None`: `.`, `..`, `/`, nothing) → `Err(FolderUnusable { reason: "name" })`, before anything is read: `<root>.rotating`, `<root>.swap.lock` and `<root>.snapshots` would then lie inside the vault (`..rotating`), and a rename of the root through `.` fails (`ResourceBusy`) after a whole staged vault was built inside it. Then R, O, N or T that is a symbolic link (`symlink_metadata`) → `Err(FolderUnusable { reason: "link" })`; anything else, an entry that cannot be read included, → `Ok(())`. The swap renames these names themselves: through a linked root, `install` renamed the link to O and then T, and deleting T emptied the folder the link pointed to, after the commit; `remove_dir` then failed on the link, so create and rotation returned an error and never the new recovery key, and repair row 1 failed the same way at every later unlock. It reads only the four entries, takes no lock and writes nothing. `create_at`, `unlock_with`, `recover_at`, `test_recovery_key`, `peek`, `backup::restore` and `repair_interrupted` call it first. A link in a folder above the root changes nothing: every rename is made beside the root.

`install`, in order (R = `<root>`, N = `<root>.rotating`, O = `<root>.old`, T = `<root>.trash`; "the parent" is `fsutil::parent_of(R)`):
1. Write the empty file `N/COMPLETE`, flushed; flush N and the parent. Point `swap.marker_written`.
2. For `KeepAs(dest)`, create `parent_of(dest)` now. If R exists, rename R → O; flush the parent. Point `swap.old_renamed`.
3. Rename N → R; flush the parent. Point `swap.new_renamed`.
4. If O exists, rename it to T (`Discard`) or to `dest` (`KeepAs`); flush the parent and, for `KeepAs`, `parent_of(dest)`. This rename is the commit. Point `swap.committed`.
5. Delete T; remove `R/COMPLETE`; flush R.

The repair table. `repair_siblings` first checks, before it changes anything, that each folder it would delete or move holds nothing a swap does not put there (`swap::holds_only_vault_files`: the regular files `vault.json`, `vault.json.prev`, `vault.json.new`, `croesus.db`, `croesus.db-journal`, `manifest.json`, `vault.lock`, `COMPLETE` and `.DS_Store`, and `vault/` with document files, with or without `.partial`, and `.DS_Store`; links and anything not a folder count as something else): T if it exists, N if it exists, O if it exists, and R when it holds `COMPLETE` beside an O. The first that fails is `Err(RepairUnclear { folder })` with `"trash"`, `"rotating"`, `"old"` or `"root"`, and nothing changes (added by the security review, finding F29: a folder of the owner's named `<root>.trash` or `<root>.rotating` was deleted, one named `<root>.old` moved into place, and a copy kept as `<root>.old` gave `vault.repair_unclear` with no hint). It then applies row 1, then returns the result of the first of rows 2 to 5 that matches; when none matches it returns `FinishedCleanup` if row 1 deleted something and `Nothing` otherwise. `repair_in_root` applies rows 6 and 7 in turn and returns row 6's result when it matched, else `Nothing`.

| Row | Found | Meaning | Action | Result |
|---|---|---|---|---|
| 1 | T exists | cleanup after a commit did not finish | delete T | see above |
| 2 | O exists, R holds `COMPLETE` | new folder in place, not committed | `remove_tree_marker_last(R)`; rename O → R; delete N if present | `RolledBack` |
| 3 | O exists; R is absent or `is_empty_or_absent(R)` | stopped between the two renames, or a roll-back of row 2 stopped after it emptied R | remove R if present; rename O → R; delete N if present | `RolledBack` |
| 4 | O exists, R holds anything else | not a state this code makes (a copy of the vault kept as `<root>.old`, for one) | change nothing | `Err(RepairUnclear { folder: "old" })` |
| 5 | N exists | build or marker step interrupted | `remove_tree_marker_last(N)` | `DiscardedUnfinished` |
| 6 | `R/COMPLETE` exists | committed, marker left behind | remove the marker | `FinishedCleanup` |
| 7 | `R/vault.json.new` exists | a header write stopped before its rename | remove it | `Nothing` |

`repair_interrupted`, in order: `refuse_unusable` (added by the security review); `refuse_real_in_debug`; `SwapLock` (busy → `InUse`); `repair_siblings`; if `holds_vault(R)`: `VaultLock` (busy → `InUse`) and `repair_in_root`. It returns the first of the two results that is not `Nothing`. Rows 6 and 7 change files inside a vault, so they run only under that vault's own lock: a program that is about to be told `vault.in_use` has changed nothing.
- [x] **Step 1: Write the failing test.** `both(&paths, &lock)` is a test helper: `repair_siblings(&paths, &lock)`, then `VaultLock::acquire` and `repair_in_root`; it returns the first result that is not `Nothing`.
```rust
// lockfile.rs
#[test] fn second_vault_lock_is_refused_until_the_first_is_dropped() { /* R is an empty folder */ let a = VaultLock::acquire(&paths).unwrap();
    assert!(matches!(VaultLock::acquire(&paths), Err(Error::InUse))); drop(a); VaultLock::acquire(&paths).unwrap(); }
#[test] fn lock_file_is_kept_and_made_private_once_held() { /* R/vault.lock holds "x" with mode 0o644: VaultLock::acquire makes it 0o600; set back to 0o644,
       a second acquire is Err(InUse) and the mode stays 0o644; a SwapLock's file is 0o600; after the locks are dropped R/vault.lock still holds "x" */ }
#[test] fn swap_lock_needs_the_parent_folder() { /* a root inside a folder that does not exist: SwapLock::acquire is Err(Error::NotFound) */ }
// swap.rs
#[test] fn emptiness_ignores_the_lock_file_and_finder_files() { /* is_empty_or_absent: true for an absent R, an empty R, and an R holding only "vault.lock" and
       ".DS_Store"; false once R also holds "g". holds_vault: true for an R holding only vault.json, only vault.json.prev, only croesus.db; false for an R holding "g" */ }
#[test] fn install_into_absent_or_empty_root() { /* N holds file "g" = "new"; R absent (then: R an empty folder; then: R holding only ".DS_Store"):
       install(Discard) is Ok; R/g == "new"; no N, O, T, R/COMPLETE */ }
#[test] fn install_replaces_root() { /* R/g == "old", N/g == "new": after install(Discard) R/g == "new" and no N, O, T or R/COMPLETE is left;
       the same with install(KeepAs(dest)) also gives dest/g == "old" */ }
#[cfg(debug_assertions)] #[test] fn interrupted_swap_ends_old_or_new() {
    for (point, expect, repair) in [("swap.marker_written", "old", Repair::DiscardedUnfinished), ("swap.old_renamed", "old", Repair::RolledBack),
                                    ("swap.new_renamed", "old", Repair::RolledBack), ("swap.committed", "new", Repair::FinishedCleanup)] {
        /* fresh R/G == "old", N/G == "new" (G = "croesus.db", a name a vault folder holds; "g" before finding F29); lock = SwapLock::acquire(&paths); fault::arm(point); install(&paths, &lock, Discard) is Err(InjectedFault) */
        assert_eq!(both(&paths, &lock), repair); assert_eq!(std::fs::read_to_string(paths.root().join(G)).unwrap(), expect);
        for gone in [paths.sibling(".rotating"), paths.sibling(".old"), paths.sibling(".trash"), paths.root().join("COMPLETE")] { assert!(!gone.exists()); }
        assert_eq!(both(&paths, &lock), Repair::Nothing); } }
#[test] fn repair_finishes_a_roll_back_that_was_cut_short() { /* O/G == "old", N/G == "new", R an empty folder (then: R holding only ".DS_Store"):
       repair_siblings is RolledBack; R/G == "old"; no O and no N is left */ }
#[test] fn repair_refuses_an_unclear_state() { /* R/g and O/g both present, no R/COMPLETE: Err(Error::RepairUnclear { folder: "old" }); both folders unchanged */ }
// Added by the security review (finding F29).
#[test] fn repair_touches_no_folder_it_did_not_make() { /* R/vault.json present beside, in turn: T holding notes.txt (folder "trash"), N holding
       notes.txt ("rotating"), O holding notes.txt ("old"), O holding vault.json and croesus.db ("old", row 4), N holding croesus.db and notes.txt
       ("rotating"): repair_siblings is Err(RepairUnclear { folder }) and both folders are unchanged (T was deleted before). O holding notes.txt
       with no R: the same with "old", and no R is made. A file, not a folder, named <root>.trash: "trash", the file kept. A T holding vault.json,
       vault.json.prev, croesus.db, vault.lock, .DS_Store and vault/ with a document file and the same name with .partial: FinishedCleanup, T gone */ }
#[test] fn repair_removes_a_stale_new_header_only_under_the_vault_lock() { /* R/vault.json.new present: repair_siblings is Nothing and the file is still there;
       repair_in_root is Nothing and the file is gone */ }
#[test] fn repair_is_refused_while_another_holder_swaps() { let _held = SwapLock::acquire(&paths).unwrap(); assert!(matches!(repair_interrupted(&paths), Err(Error::InUse))); }
#[cfg(debug_assertions)] #[test] fn a_debug_build_repairs_nothing_in_a_real_vault() {
    /* R/vault.json = Header { kind: VaultKind::Real, ..k_header() }.to_json(); N/g present: repair_interrupted is Err(Error::RealVaultInDevBuild) and N/g is still there.
       The same with that file in O and R absent: the error again, and O and N are untouched.
       Then R holding k_header().to_json() as vault.json and the file COMPLETE, and the real header in O: the error again, R and O untouched.
       In all three no <root>.swap.lock is made.
       Added by the security review (finding F21): the real header and croesus.db in N, no R and no O: repair_interrupted and create_at are each
       Err(RealVaultInDevBuild); N is untouched, no R is made, no <root>.swap.lock (repair_interrupted gave DiscardedUnfinished before) */ }
// Added by the security review (findings F19 and F26).
#[cfg(unix)] #[test] fn a_root_that_is_a_link_is_refused_before_anything_is_touched() { /* a vault at <tmp>/elsewhere/target, a backup of it, and the link
       <tmp>/link to it: unlock_at, recover_at, test_recovery_key, peek, backup::restore and repair_interrupted on the link are each
       Err(FolderUnusable { reason: "link" }); every file under the target is unchanged, the link is still a link, and no <link>.swap.lock, .old,
       .rotating, .trash or .snapshots exists. create_at through a link to an empty folder: the same error, the folder still empty. A vault with
       a link named <root>.old, .rotating or .trash: unlock_at gives the same error and nothing changes */ }
// Added by the security review (findings F25 and F30).
#[test] fn a_root_without_a_name_is_refused_before_anything_is_touched() { /* a vault at root with a folder root/sub, and a backup of it:
       VaultPaths::new(root/sub/..) has no file_name; unlock_at, recover_at, test_recovery_key, peek, backup::restore and repair_interrupted
       on it are each Err(FolderUnusable { reason: "name" }); the names in root, root/sub and the temporary folder are unchanged */ }
// fsutil.rs
#[cfg(unix)] #[test] fn a_link_to_delete_is_removed_and_not_followed() { /* <tmp>/target holds "g" and COMPLETE; remove_tree_marker_last(<tmp>/link, "COMPLETE")
       removes the link; both files are still there (it failed before with Io { op: "remove_dir", kind: NotADirectory }, the target emptied) */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::swap && cargo test -p croesus-core vault::lockfile` does not compile: `cannot find function `install` in this scope` (E0425), and the same for `is_empty_or_absent`, `holds_vault` and the repair functions; `VaultLock`, `SwapLock`, `OldFolder` and `Repair` give "cannot find type … in this scope" (E0433), and the `pub use` line and the tests' imports `unresolved imports` (E0432).
- [x] **Step 3: Implement the Produces list** exactly as the step list and the table say. `std::fs::rename` replaces an existing empty folder and fails on a non-empty one (seen on Linux), which is why row 3 removes R first. Not yet run on a Mac: if flushing a folder fails there, record it and decide in note `0010`.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::swap && cargo test -p croesus-core vault::lockfile`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plans` then `git commit -m "Add vault locks, staged folder swap and repair of interrupted swaps"`

### Task 1.6b: Create, unlock, lock and Reauth
**Files:**
- Create: `crates/core/src/vault/session.rs`, `crates/core/src/vault/documents.rs`
- Modify: `crates/core/src/vault/mod.rs` (`mod documents; mod session;`, the `pub use session::…` line as far as this task goes, and the functions below), `crates/core/src/vault/testkit.rs`, `crates/core/src/vault/fault.rs` (append `"create.staged_built"`), `crates/core/src/vault/swap.rs` (`NEW`, `OLD` and `exists` become `pub(crate)`), `crates/core/src/settings.rs` (`IDLE_LOCK_SECONDS_KEY` becomes `pub(crate)`), the dead-code expectations that this task fulfils (`swap.rs`, `fsutil.rs`, `recovery.rs`, `db.rs`, `wrap.rs`, `secret.rs`), `Cargo.toml` and `crates/core/Cargo.toml` (`age`), `Cargo.lock`, `docs/decisions/young-versions.txt` (if `p521` 0.14.1 is still younger than 14 days), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/plan.md` (tick 1.3, whose proof `any_changed_header_field_makes_unlock_fail` is this task's; section 4: `age`)
- Test: unit tests in `session.rs` and `documents.rs`

**Interfaces:**
- Consumes: everything from 1.1a to 1.6a.
- Produces:
```rust
// mod.rs — create and unlock are the section 5.4 names: one-line wrappers that pass time::OffsetDateTime::now_utc() to the `_at` form. Tests call only `_at` forms.
pub fn create(paths: &VaultPaths, passphrase: &Passphrase, kind: VaultKind, kdf: KdfParams) -> Result<(VaultSession, RecoveryKey)>;
pub fn create_at(paths: &VaultPaths, passphrase: &Passphrase, kind: VaultKind, kdf: KdfParams, now: OffsetDateTime) -> Result<(VaultSession, RecoveryKey)>;
pub fn unlock(paths: &VaultPaths, passphrase: &Passphrase) -> Result<VaultSession>;
pub fn unlock_at(paths: &VaultPaths, passphrase: &Passphrase, now: OffsetDateTime) -> Result<VaultSession>;   // unlock_with(.., db::MIGRATIONS)
pub(crate) fn unlock_with(paths: &VaultPaths, passphrase: &Passphrase, now: OffsetDateTime, migrations: &[db::Migration]) -> Result<VaultSession>;
pub struct UnverifiedDescription { pub vault_id: VaultId, pub kind: VaultKind, pub key_generation: u64, pub created_at: OffsetDateTime, pub passphrase_set_at: OffsetDateTime }
pub fn peek(paths: &VaultPaths) -> Result<UnverifiedDescription>;   // header::load only: no key is used, so nothing in it is proven until an unlock succeeds;
                                                                      // swap::refuse_unusable first (security review, F19 and F26)
// session.rs
pub struct VaultSession { /* private: connection, paths, header, data key, VaultLock, HeaderSource */ }
impl VaultSession {
    pub fn conn(&self) -> &rusqlite::Connection;  pub fn conn_mut(&mut self) -> &mut rusqlite::Connection;  pub fn kind(&self) -> VaultKind;   // 5.4
    pub fn reauth(&self, passphrase: &Passphrase) -> Result<Reauth>;                                  // 5.4: reauth_at with now_utc()
    pub fn reauth_at(&self, passphrase: &Passphrase, now: OffsetDateTime) -> Result<Reauth>;          // hashes again and unwraps; Error::WrongPassphrase
    pub fn lock(self);                                                                                // 5.4: closes the database, drops the keys, frees vault.lock
    pub fn paths(&self) -> &VaultPaths;  pub fn vault_id(&self) -> VaultId;  pub fn key_generation(&self) -> u64;  pub fn header_source(&self) -> HeaderSource;
    pub fn set_idle_lock_seconds(&self, seconds: u32, reauth: Option<&Reauth>, now: OffsetDateTime) -> Result<()>; }
pub const REAUTH_FRESH_SECONDS: i64 = 120;
pub struct Reauth { /* private: vault id, issued_at; not Clone; no public constructor */ }
impl Reauth { pub(crate) fn check(&self, session: &VaultSession, now: OffsetDateTime) -> Result<()>; }   // same vault and 0 <= now - issued_at <= 120 s, else Error::ReauthExpired
// documents.rs — this task writes only these two; task 1.7 adds the store
pub(crate) const DOCUMENT_KEY_NAME: &str = "document-key";
pub(crate) fn new_document_key() -> Result<zeroize::Zeroizing<String>>;   // 32 bytes from SecretBytes::random (a failed draw is Error::Random), written as age 0.13.0 writes an X25519 identity: Bech32 (BIP 173) with the part "age-secret-key-", upper case (security review, F4; it was age::x25519::Identity::generate(), which panics when the draw fails, under #[allow(deprecated)])
// testkit.rs gains: create_at(&VaultPaths::new(dir), &Passphrase::new(P1), VaultKind::Invented, KdfParams::FLOOR, t0()).unwrap()
pub fn new_vault(dir: &Path) -> (VaultSession, RecoveryKey);
```
`create_at`, in order (N = `<root>.rotating`, built through `VaultPaths::new(paths.sibling(".rotating"))`):
1. `swap::refuse_unusable(paths)` (added by the security review, findings F19 and F26). `VaultKind::Real` in a debug build → `RealVaultInDevBuild`; then `swap::refuse_real_in_debug(paths)`, so that a debug build reads the kind of a vault beside the root before step 2's repair could move it (decision 17). Then `kdf.check()`, `passphrase.check_strength()` and `settings::time_text(now)` (a time with no RFC 3339 form is `io.failed op=time`, not a panic in the header code). Nothing has been touched yet.
2. `SwapLock`; `swap::repair_siblings`.
3. The root must pass `swap::is_empty_or_absent`. If not: `AlreadyExists` when `swap::holds_vault`, otherwise `FolderNotEmpty`.
4. In N: the private folder and its `vault/`; a random vault id, data key, hashing salt, recovery salt and recovery key.
5. `N/croesus.db`: `db::open` with the database sub-key; `db::migrate` with `db::MIGRATIONS`; `write_identity(id, 1)`; the row `("document-key", new_document_key()? bound and read back as bytes, now as RFC 3339)` in `secrets`; `log::record_at(conn, LogCode::VaultCreated, &[], now)`; read `PRAGMA cipher_version`; close.
6. `N/vault.json`: the header with `key_generation` 1, `created_at = passphrase_set_at = now`, both wraps and that `cipher_version`, sealed. Its bytes are read back with `Header::from_json` and `verify_check` before they are written with `write_private_file`; the session keeps the header read back (times to the whole second, as the file holds them). Flush N and `N/vault`. Point `create.staged_built`.
7. `swap::install(paths, &swap_lock, OldFolder::Discard)`.
8. `VaultLock` on the root; only then release the `SwapLock`. Open `croesus.db` again and return the session (`HeaderSource::Current`) with the recovery key.

When the root was absent, the rename of the staged folder into place is itself the commit: a failure after it leaves a whole vault that opens with the passphrase, although the caller never received its recovery key (problem 16).

`unlock_with`, in order (R, N and O as in task 1.6a):
1. `swap::refuse_unusable(paths)` (added by the security review, findings F19 and F26); `swap::refuse_real_in_debug(paths)`.
2. R holds no vault (`swap::holds_vault` is false: R absent, empty or holding other files) and neither O nor N exists → `NotFound`. No lock file is made in or beside a folder without a vault (decision 18); where O or N shows an interrupted swap, step 3 repairs it first.
3. `SwapLock` (busy → `InUse`); `swap::repair_siblings`.
4. `swap::holds_vault(R)` is false → `NotFound`. Nothing has been created inside R.
5. `VaultLock` (busy → `InUse`); `swap::repair_in_root`; release the `SwapLock`.
6. `header::load` (this checks floor and ceiling). A `Real` header in a debug build → `RealVaultInDevBuild`.
7. `derive_key_a`; `wrap::unwrap` with `aad_passphrase` (`None` → `WrongPassphrase`); `verify_check` (`HeaderTampered`).
8. `croesus.db` missing → `HeaderDatabaseMismatch`, and no empty database is made in its place. `db::open` with the database sub-key; `db::migrate(&mut conn, migrations, &mut |_| Err(Error::UpgradeNeedsBackup))` (task 1.8b replaces this hook; with one migration file it cannot fire); `db::check_identity(id, key_generation)`.
9. Header upkeep. When the header came from `Previous`: `header::write_atomic(paths, &header)`, which puts the header just verified in place of the damaged `vault.json`; the session still reports `HeaderSource::Previous`. (Task 1.6c adds the second half of this step.)
10. `session.documents().sweep_orphans()` (added by task 1.7).

`set_idle_lock_seconds`: a value outside 60 to 1800 → `SettingOutOfRange { key: "idle_lock_seconds" }`; a value above the present one needs `Some(reauth)` (`ReauthRequired`) that passes `Reauth::check`; a value at or below the present one needs neither. A present value that cannot be read (`settings::idle_lock_seconds` gives `SettingOutOfRange`) counts as shorter than any new one, so replacing it needs a `reauth`; any other error is returned.
`lock` closes the connection (an error from closing is ignored: dropping the connection closes it again), then wipes the data key, then frees `vault.lock`. `VaultSession`'s `Debug` prints the vault id, kind, key generation and header source, never a key.
- [x] **Step 1: Write the failing test**
```rust
// Added by the security review, finding F11 (in session.rs):
#[test] fn debug_prints_no_key() { /* new_vault: format!("{s:?}") is exactly "VaultSession { vault_id: <s.vault_id() as Debug>, kind: Invented, key_generation: 1, header_source: Current, .. }",
       and holds neither the hex nor the Debug form of the data key or the database sub-key */ }
#[test] fn create_then_unlock_round_trip() { let (s, _rk) = new_vault(&root);
    assert_eq!((s.kind(), s.key_generation(), s.header_source()), (VaultKind::Invented, 1, HeaderSource::Current)); s.lock(); assert_private(&root);
    let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
    assert_eq!(s.conn().query_row("SELECT value FROM vault_meta WHERE key = 'key_generation'", [], |r| r.get::<_, String>(0)).unwrap(), "1");
    assert_eq!(s.conn().query_row("SELECT count(*) FROM secrets WHERE name = 'document-key' AND typeof(value) = 'blob'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert!(paths.documents().is_dir()); assert_eq!(peek(&paths).unwrap().vault_id, s.vault_id()); assert_private(&root); }
#[test] fn wrong_passphrase_fails() { s.lock(); assert!(matches!(unlock_at(&paths, &Passphrase::new(P2), t0()), Err(Error::WrongPassphrase))); }
#[test] fn unlock_accepts_the_other_keyboard_form() { /* create with "cr\u{e8}me br\u{fb}l\u{e9}e fa\u{e7}ade na\u{ef}ve"; lock;
       unlock_at with "cre\u{300}me bru\u{302}le\u{301}e fac\u{327}ade nai\u{308}ve" is Ok */ }
#[test] fn second_holder_is_refused() { let (s, _) = new_vault(&root); std::fs::write(paths.header_new(), b"left by a header write in progress").unwrap();
    assert!(matches!(unlock_at(&paths, &Passphrase::new(P1), t0()), Err(Error::InUse)));
    assert_eq!(std::fs::read(paths.header_new()).unwrap(), b"left by a header write in progress");      // the refused program changed nothing
    s.lock(); unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap(); assert!(!paths.header_new().exists()); }
#[test] fn unlock_of_a_missing_or_empty_folder_creates_nothing() { assert!(matches!(unlock_at(&paths, &Passphrase::new(P1), t0()), Err(Error::NotFound)));
    assert!(!paths.sibling(".swap.lock").exists()); std::fs::create_dir(&root).unwrap();
    assert!(matches!(unlock_at(&paths, &Passphrase::new(P1), t0()), Err(Error::NotFound))); assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    assert!(!paths.sibling(".swap.lock").exists()); }   // this last line added by the review of tasks 1.5a to 1.6c
#[test] fn create_after_a_failed_unlock_of_an_empty_folder() { /* root is an empty folder; unlock_at is Err(NotFound); then put the files "vault.lock" and ".DS_Store"
       into it: create_at is Ok and the vault unlocks */ }
#[cfg(debug_assertions)] #[test] fn debug_build_refuses_real_vaults() {
    assert!(matches!(create_at(&paths, &Passphrase::new(P1), VaultKind::Real, KdfParams::FLOOR, t0()), Err(Error::RealVaultInDevBuild))); assert!(!paths.root().exists());
    /* an invented vault, locked, whose vault.json has "kind" edited to "real", and beside it a folder <root>.rotating holding a file g:
       unlock_at is Err(Error::RealVaultInDevBuild) and <root>.rotating/g is still there.
       Added by the review of tasks 1.5a to 1.6c: <root>.old holding Header { kind: VaultKind::Real, ..k_header() }.to_json() as vault.json, the root absent
       (then: the root holding k_header().to_json() as vault.json and the file COMPLETE): create_at(P1, Invented) is Err(Error::RealVaultInDevBuild),
       neither folder has changed, and no <root>.swap.lock is made */ }
#[test] fn create_refuses_weak_passphrase_existing_vault_and_non_empty_folder() { /* "olive kettle dragon" -> PassphraseTooWeak and no folder;
       second create_at on the same root -> AlreadyExists; a root holding one stray file -> FolderNotEmpty, file untouched */ }
#[test] fn any_changed_header_field_makes_unlock_fail() {
    // code_after_edit(pointer): restore the original vault.json; change that one leaf (hex text: the first digit becomes '0', or '1' if it was '0'; number: +1;
    // time: ...00:00:00Z -> ...00:00:01Z; other text: append "x"); return the code of the error from unlock_at(P1), and panic if it succeeds
    for p in ["/vault_id", "/kdf/salt", "/kdf/passes", "/wraps/passphrase/nonce", "/wraps/passphrase/ciphertext"] { assert_eq!(code_after_edit(p), "vault.wrong_passphrase"); }
    for p in ["/key_generation", "/created_at", "/passphrase_set_at", "/recovery/salt", "/wraps/recovery/nonce", "/wraps/recovery/ciphertext",
              "/database/cipher_version", "/header_check"] { assert_eq!(code_after_edit(p), "vault.header_tampered"); }
    for p in every_leaf_pointer(&original) { code_after_edit(&p); }   // the JSON pointers of all 30 leaves: every single edit makes unlock fail
}
#[test] fn hashing_settings_below_the_floor_are_refused_before_hashing() { /* "/kdf/memory_kib" set to 1024: code "vault.kdf_out_of_range", returned in under 50 ms */ }
#[test] fn header_from_another_vault_is_refused() { /* vaults A (P1) and B (P2); copy B's vault.json over A's: unlock_at(A, P2) is Err(Error::HeaderDatabaseMismatch) */ }
#[test] fn unlock_from_the_previous_copy_rewrites_the_header() { /* new vault, locked; copy vault.json to vault.json.prev; cut vault.json down to 10 bytes */
    let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap(); assert_eq!(s.header_source(), HeaderSource::Previous); s.lock();
    assert_eq!(std::fs::read(paths.header()).unwrap(), std::fs::read(paths.header_prev()).unwrap());
    assert_eq!(unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap().header_source(), HeaderSource::Current); }
#[cfg(debug_assertions)] #[test] fn interrupted_create_leaves_no_vault_or_a_whole_one() {
    for point in ["create.staged_built", "swap.marker_written", "swap.old_renamed"] { /* root absent; arm; create_at is Err(InjectedFault);
        unlock_at is Err(Error::NotFound); create_at again is Ok */ }
    for point in ["swap.new_renamed", "swap.committed"] { /* root absent; arm; create_at is Err(InjectedFault); the vault is whole: unlock_at(P1) is Ok */ } }
#[test] fn reauth_is_fresh_for_120_seconds() { let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap(); r.check(&s, t0() + time::SignedDuration::seconds(120)).unwrap();
    assert!(matches!(r.check(&s, t0() + time::SignedDuration::seconds(121)), Err(Error::ReauthExpired)));
    assert!(matches!(r.check(&s, t0() - time::SignedDuration::seconds(1)), Err(Error::ReauthExpired)));
    assert!(matches!(s.reauth_at(&Passphrase::new(P2), t0()), Err(Error::WrongPassphrase))); }
#[test] fn idle_lock_is_shortened_freely_and_lengthened_only_with_reauth() { s.set_idle_lock_seconds(120, None, t0()).unwrap();
    assert!(matches!(s.set_idle_lock_seconds(600, None, t0()), Err(Error::ReauthRequired)));
    s.set_idle_lock_seconds(600, Some(&r), t0()).unwrap(); assert_eq!(settings::idle_lock_seconds(s.conn()).unwrap(), 600);
    for bad in [59, 1801] { assert!(matches!(s.set_idle_lock_seconds(bad, Some(&r), t0()), Err(Error::SettingOutOfRange { key: "idle_lock_seconds" }))); } }
// Added by task 1.6b, one for each choice above that the plan had left open (note 0010):
#[test] fn an_unreadable_idle_lock_is_replaced_only_with_reauth() { /* settings::set(conn, "idle_lock_seconds", "9999"); set_idle_lock_seconds(120, None) is
       Err(ReauthRequired); with Some(&r) it is Ok and the setting reads 120 */ }
#[test] fn reauth_from_another_vault_is_refused() { /* a Reauth of vault A: check(&A) is Ok, check(&B) and B.set_idle_lock_seconds(600, Some(&r)) are Err(ReauthExpired) */ }
#[test] fn unlock_with_a_missing_database_creates_nothing() { /* new vault, locked; croesus.db deleted: unlock_at is Err(HeaderDatabaseMismatch) and croesus.db is still absent */ }
// documents.rs
#[test] fn document_key_is_an_age_identity() { /* new_document_key() is 74 characters, starts "AGE-SECRET-KEY-", parses with Identity::from_str, and two differ */ }
// Added by the security review, finding F4 (with document_key_is_an_age_identity also checking that age writes the key back unchanged):
#[test] fn document_key_text_is_bech32_as_age_writes_it() { /* document_key_text of seq(0x00) and seq(0xc0) equals the text the reference code of BIP 173 gives, in a buffer of capacity 74, and age writes each back unchanged */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::session` does not compile: `cannot find function `new_vault` in this scope` (E0425), and the same kind of error for `unlock_at`, `create_at` and `peek` (the tests import `crate::vault::*` and `crate::vault::testkit::*`); the `pub use session::…` line gives `unresolved imports` (E0432).
- [x] **Step 3: Implement the Produces list** following the two ordered lists above. `new_document_key` is the only place in the workspace with `#[allow(deprecated)]` (until the security review, finding F4: it no longer calls `Identity::generate`, so no code carries it). Its text is 74 characters and starts `AGE-SECRET-KEY-` (seen with `age` 0.13.0).
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::session`
- [x] **Step 5: Commit** — `git add Cargo.toml Cargo.lock crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add vault create, unlock, lock and reauthentication"`

### Task 1.6c: Recover, change passphrase, replace the recovery key
**Files:**
- Modify: `crates/core/src/vault/mod.rs` (the three functions below; `PassphraseChanged` and `EARLIER_COPIES_WARNING` join the `pub use session::…` line; `unlock_with` split into the steps it now shares with `recover_at`), `crates/core/src/vault/session.rs`, `crates/core/src/vault/header.rs` (its module-wide dead-code expectation, fulfilled once `retire_previous` is used), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/plan.md` (tick 1.6)
- Test: unit tests in `session.rs`

**Interfaces:**
- Consumes: 1.6b; `header::{write_atomic, retire_previous}` (1.3b); `wrap` (1.3a); `swap::refuse_real_in_debug` (1.6a); `log::record_at` (1.5b).
- Produces:
```rust
// mod.rs
pub fn recover(paths: &VaultPaths, key: &RecoveryKey, new_passphrase: &Passphrase) -> Result<(VaultSession, RecoveryKey)>;   // 5.4: recover_at with now_utc()
pub fn recover_at(paths: &VaultPaths, key: &RecoveryKey, new_passphrase: &Passphrase, now: OffsetDateTime) -> Result<(VaultSession, RecoveryKey)>;
pub fn test_recovery_key(paths: &VaultPaths, key: &RecoveryKey) -> Result<()>;   // takes no lock, writes nothing
// session.rs
pub const EARLIER_COPIES_WARNING: &str = "Changing the passphrase does not protect copies of your data made earlier, such as backups or a copy someone has already taken: those still open with the old passphrase. Anyone who has such a copy and the old passphrase can also open copies of your data made later, until the keys are rotated. To protect against that, use Rotate keys and then delete the older backups.";   // the second sentence added by the security review (finding F3)
pub const RECOVERY_WARNING: &str = "Using the recovery key does not protect copies of your data made earlier, such as backups, the copies kept beside the vault folder or a copy someone has already taken: those still open with the old passphrase and with the recovery key you just used. Anyone who has such a copy and either of them can also open copies of your data made later, until the keys are rotated. To protect against that, use Rotate keys and then delete the older backups.";   // shown with the new key after a recovery (security review, findings F1 and F35)
#[must_use] pub struct PassphraseChanged { pub warning: &'static str }
impl VaultSession {
    pub fn change_passphrase(&mut self, reauth: &Reauth, new: &Passphrase, now: OffsetDateTime) -> Result<PassphraseChanged>;
    pub fn replace_recovery_key(&mut self, reauth: &Reauth, now: OffsetDateTime) -> Result<RecoveryKey>; }
// Steps 2 to 5 of the pattern below, shared by the three (task 1.6c): returns the header as vault.json holds it.
pub(super) struct NewKeys<'a> { pub passphrase: Option<&'a SecretBytes<32>>, pub recovery: Option<&'a SecretBytes<32>> }
pub(super) fn replace_header(paths: &VaultPaths, conn: &rusqlite::Connection, next: &Header, keys: NewKeys<'_>, code: LogCode, now: OffsetDateTime) -> Result<Header>;
```
All three changes follow one pattern, after `reauth.check` (the two session methods), `new.check_strength()` (where a passphrase is set) and `settings::time_text(now)` (all three, as in `create_at`: a time with no RFC 3339 form is `io.failed op=time` before anything is written, never the panic in `header::time_text`):
1. Copy the current header. Make a new random salt and nonce for the wrap that changes (`recover_at` changes both wraps and makes a new recovery key; the hashing settings stay as they are). Set `passphrase_set_at = now` when the passphrase wrap changes. `seal`. `key_generation` does not change in this task.
2. `log::record_at` with `PassphraseChanged`, `RecoveryKeyReplaced` or `RecoveryUsed`, before any file changes: a database that cannot be written (a full disk) stops the change here with the old header in place. A change that then fails leaves a row for an attempt, which is harmless.
3. `header::write_atomic`. Its rename is the commit.
4. Load the file again and unwrap it with the new secret: proof that the new header opens before the old one is given up. The file read is `vault.json` itself, not `header::load` (whose fallback would read the old copy); the keys are key A and key B made in step 1, so no second hash is needed; every wrap that changed is opened and `verify_check` run, as an unlock would; a wrap that does not open is `HeaderTampered`.
5. `header::retire_previous`.

An error is returned only while `vault.json` holds no header that opens with the new secret, so that the old secrets still open the vault: once the rename has happened the change is done, and its new secret must reach the caller. When `write_atomic` fails, step 4 decides: if the proof passes, only the folder flush after the rename failed and the change goes on; otherwise `write_atomic`'s error is returned. A failure in step 5 is not returned: the next unlock retires the kept copy (step 9 of `unlock_with`), as after an interruption there. An injected fault stands for the program stopping at its point and is returned as it is (a real interruption after the rename is problem 16).

The two session methods keep the header read back in step 4. When a step fails, the file holds the old header, unless the new one failed its proof or an injected fault stood for an interruption after the rename; the session then takes what `header::load` gives, if it passes `verify_check` with the session's data key, so that `reauth` asks for the passphrase the next unlock will ask for.
`recover_at`, in order: `new_passphrase.check_strength()` and `settings::time_text(now)`; steps 1 to 6 of `unlock_with`; `derive_key_b`, `wrap::unwrap` with `aad_recovery` (`None` → `WrongRecoveryKey`), `verify_check`; step 8 of `unlock_with`; the pattern above. Nothing after the pattern may return an error: the change is done and its new recovery key must reach the caller. Step 9 of `unlock_with` has nothing to do for the header just written (the pattern's step 5 retired the kept copy, or left it to the next unlock), so `recover_at` does not run it (changed by the review of tasks 1.5a to 1.6c: run there, it would have returned a failed retirement after the commit). The session reports the `HeaderSource` the header was first loaded from, as `unlock` does. `unlock_with`'s steps 1 to 6, 8 and 9 are the functions `open_folder`, `open_database` and `header_upkeep` in `mod.rs`, so `recover_at` runs the same code for steps 1 to 6 and 8.
`test_recovery_key`, in order: `swap::refuse_unusable` (added by the security review, findings F19 and F26); `swap::refuse_real_in_debug`; `header::load`, and a `Real` header in a debug build → `RealVaultInDevBuild`; `derive_key_b`; `wrap::unwrap` (`WrongRecoveryKey`); `verify_check`.
Step 9 of `unlock_with` gains its second half: when the header came from `Current` and `vault.json.prev` exists with other bytes, call `retire_previous`. This finishes a change that was cut off right after its rename. A kept copy that is missing needs nothing; one that cannot be read is `io.failed op=read_header`, and the unlock fails (not a state this code makes).
- [x] **Step 1: Write the failing test**
```rust
#[test] fn recovery_forces_a_new_passphrase_and_a_new_recovery_key() { let (s, rk) = new_vault(&root); s.lock(); let t1 = t0() + time::SignedDuration::hours(1);
    let (s, rk2) = recover_at(&paths, &rk, &Passphrase::new(P2), t1).unwrap(); assert_eq!(s.key_generation(), 1); s.lock();
    assert!(matches!(unlock_at(&paths, &Passphrase::new(P1), t1), Err(Error::WrongPassphrase))); unlock_at(&paths, &Passphrase::new(P2), t1).unwrap().lock();
    assert!(matches!(test_recovery_key(&paths, &rk), Err(Error::WrongRecoveryKey))); test_recovery_key(&paths, &rk2).unwrap();
    assert_eq!(peek(&paths).unwrap().passphrase_set_at, t1);
    assert_eq!(std::fs::read(paths.header()).unwrap(), std::fs::read(paths.header_prev()).unwrap());   // the header that still held the old wraps is gone
}
#[test] fn test_recovery_key_changes_nothing() { /* bytes of vault.json equal before and after; works while a session is open.
    Changed by the security review (finding F24): every entry in the folder that holds the root (kind, mode, bytes, modification and change times), with <root>.swap.lock
    removed first, is the same after the right key and after a well-formed wrong key, with the session open and after s.lock() */ }
#[cfg(debug_assertions)] #[test] fn test_recovery_key_refuses_a_real_vault_in_a_debug_build() {
    /* vault.json with "kind" edited to "real": test_recovery_key(&paths, &rk) is Err(Error::RealVaultInDevBuild) */ }
#[test] fn a_well_formed_but_wrong_recovery_key_fails_at_unwrap() { s.lock();
    assert!(matches!(recover_at(&paths, &RecoveryKey::generate().unwrap(), &Passphrase::new(P2), t0()), Err(Error::WrongRecoveryKey)));
    /* added by the security review (finding F24): every entry beside and in the root keeps its kind, mode and bytes (the lock files are taken, so their times may change) */ }
#[test] fn recovery_paths_refuse_a_tampered_header() { /* added by the security review (finding F2): vault.json with "created_at" or "kdf.passes" edited (fields the
    recovery wrap does not bind): test_recovery_key and recover_at with rk are Err(HeaderTampered); the same edit in a backup's vault.json: backup::restore with
    Credential::RecoveryKey(&rk) into a new folder is Err(HeaderTampered) and creates nothing */ }
#[test] fn change_passphrase_rewraps_the_same_data_key() { let done = s.change_passphrase(&r, &Passphrase::new(P2), t0()).unwrap();
    assert_eq!(done.warning, EARLIER_COPIES_WARNING); assert_eq!(s.key_generation(), 1); s.lock();
    assert!(matches!(unlock_at(&paths, &Passphrase::new(P1), t0()), Err(Error::WrongPassphrase))); unlock_at(&paths, &Passphrase::new(P2), t0()).unwrap();
    assert_eq!(std::fs::read(paths.header()).unwrap(), std::fs::read(paths.header_prev()).unwrap()); test_recovery_key(&paths, &rk).unwrap(); }
#[cfg(debug_assertions)] #[test] fn change_passphrase_interrupted_leaves_old_or_new() {
    for (point, works) in [("header.new_written", P1), ("header.prev_copied", P1), ("header.renamed", P2)] { /* arm; change_passphrase(P2) is Err; lock;
        the other passphrase gives WrongPassphrase; unlock_at(works) is Ok, and after it vault.json.prev is absent or byte-equal to vault.json */ } }
#[test] fn replace_recovery_key_invalidates_the_old_one() { let rk2 = s.replace_recovery_key(&r, t0()).unwrap(); test_recovery_key(&paths, &rk2).unwrap();
    assert!(matches!(test_recovery_key(&paths, &rk), Err(Error::WrongRecoveryKey))); }
#[test] fn sensitive_changes_need_a_fresh_reauth() { let late = t0() + time::SignedDuration::seconds(121);
    assert!(matches!(s.change_passphrase(&r, &Passphrase::new(P2), late), Err(Error::ReauthExpired))); assert!(matches!(s.replace_recovery_key(&r, late), Err(Error::ReauthExpired))); }
#[test] fn weak_new_passphrase_is_refused() { /* change_passphrase and recover_at with "olive kettle dragon": Err(Error::PassphraseTooWeak); P1 still unlocks */ }
#[test] fn error_text_never_contains_a_marker() {
    // collect the errors from: unlock_at with Passphrase::new("CANARY-7QX2M9KA is not the passphrase"); RecoveryKey::parse("CANARY-K3W8ZP5T");
    // unlock_at on the missing root "<tmp>/CANARY-R6N1YD4H"; Header::from_json of K with "kind": "CANARY-B9F2XJ7C";
    // create_at on a root that holds a file named "CANARY-7QX2M9KA.txt"
    for e in errors { assert!(!e.to_string().contains("CANARY")); assert!(!format!("{e:?}").contains("CANARY")); } }
// Added by task 1.6c. The first pins decision 11 as soon as each change returns: the plan's tests compare vault.json.prev only after
// an unlock, whose step 9 retires the kept copy too, so they pass without step 4. The other two pin choices the plan left open (note 0010).
#[test] fn a_damaged_header_does_not_bring_back_the_old_secrets() { /* change_passphrase(P2), its warning EARLIER_COPIES_WARNING, and rk2 = replace_recovery_key, lock; vault.json cut to 10 bytes:
       test_recovery_key(rk) is Err(WrongRecoveryKey), unlock_at(P1) Err(WrongPassphrase); (s, rk3) = recover_at(rk2, P3) reports HeaderSource::Previous;
       lock; vault.json cut again: rk2 and P2 are refused the same way, rk3 passes, unlock_at(P3) reports Previous; assert_private(&root) */ }
#[cfg(debug_assertions)] #[test] fn after_a_failed_change_the_session_follows_the_header_on_disk() {
    /* for ("header.new_written", P1 works, P2 refused) and ("header.renamed", P2 works, P1 refused): arm; change_passphrase(P2) is Err;
       s.reauth_at(works) is Ok and s.reauth_at(refused) is Err(WrongPassphrase) */ }
#[test] fn a_time_with_no_rfc_3339_form_changes_nothing() { /* now = year -1: change_passphrase, replace_recovery_key and (after lock) recover_at
       are Err(Io { op: "time", .. }); vault.json unchanged, no vault.json.prev; P1 unlocks */ }
// Added by the review of tasks 1.5a to 1.6c: a change reports an error only while the old secrets still open the vault.
#[test] fn a_log_row_that_cannot_be_written_stops_the_change_before_the_header() { /* s.conn() set to PRAGMA query_only = ON: replace_recovery_key and
       change_passphrase(P2) are Err(Error::Database { .. }); vault.json unchanged, no vault.json.prev; test_recovery_key(rk) and s.reauth_at(P1) are Ok; lock; P1 unlocks */ }
#[test] fn a_header_write_that_fails_before_its_rename_keeps_the_old_secrets() { /* a folder made at vault.json.new: replace_recovery_key is
       Err(Error::Io { op: "open", .. }); test_recovery_key(rk) and s.reauth_at(P1) are Ok */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::session` does not compile: `cannot find function `recover_at` in this scope` (E0425), and the same for `test_recovery_key`; `no method named `change_passphrase` found for struct `session::VaultSession`` (E0599), and the same for `replace_recovery_key`; the `pub use session::…` line gives `unresolved imports` (E0432) for `EARLIER_COPIES_WARNING` and `PassphraseChanged`.
- [x] **Step 3: Implement the Produces list** following the pattern and the two ordered lines above.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::session`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add recovery, passphrase change and recovery key replacement"`

### Task 1.7: Document store and verify
**Files:**
- Modify: `crates/core/src/vault/documents.rs`, `crates/core/src/vault/session.rs`, `crates/core/src/vault/mod.rs` (`pub use documents::{DocumentId, DocumentStore};`, `VerifyReport` in the `pub use session::…` line, step 10 of `unlock_with`), `crates/core/src/vault/fault.rs` (append `"document.file_written"`), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/plan.md` (tick 1.7)
- Test: unit tests in `documents.rs`

**Interfaces:**
- Consumes: `VaultSession::{conn, paths}`, `documents::DOCUMENT_KEY_NAME` (1.6b); `fsutil` (1.3b); `random_array`, `to_hex` (1.1a); `db::{verify_settings, check_identity, INTEGRITY}` (1.5a).
- Produces:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct DocumentId(pub i64);
pub struct DocumentStore<'a> { /* &'a VaultSession */ }
impl DocumentStore<'_> {
    pub const MAX_BYTES: usize = 64 * 1024 * 1024;
    pub fn put(&self, content: &[u8], now: OffsetDateTime) -> Result<DocumentId>;   // Error::DocumentTooLarge. Call it with no transaction open on the session's connection
    pub fn get(&self, id: DocumentId) -> Result<zeroize::Zeroizing<Vec<u8>>>;       // Error::DocumentNotFound | Error::DocumentCorrupt
    pub fn verify_all(&self) -> Result<u32>;             // every row: file present, hash equal, decrypts, tied to its id; returns the count
    pub(crate) fn sweep_orphans(&self) -> Result<u32>;   // removes files named [0-9a-f]{32}.age or [0-9a-f]{32}.age.partial that no row names
}
pub(crate) const MAGIC: [u8; 8] = *b"CRDOC\x01\x00\x00";
pub(crate) fn seal_document(identity: &str, id: i64, content: &[u8]) -> Result<Vec<u8>>;   // age file of MAGIC, id as 8 big-endian bytes, content
pub(crate) fn open_document(identity: &str, id: i64, ciphertext: &[u8]) -> Result<zeroize::Zeroizing<Vec<u8>>>;   // any failure -> Error::DocumentCorrupt
// session.rs
pub struct VerifyReport { pub documents: u32, pub key_generation: u64, pub header_source: HeaderSource }
impl VaultSession { pub fn documents(&self) -> DocumentStore<'_>;   /* 5.4 */   pub fn verify(&self) -> Result<VerifyReport>; }
```
`put`, in order:
1. `content.len() > MAX_BYTES` → `DocumentTooLarge`; `settings::time_text(now)` (a time with no RFC 3339 form is `io.failed op=time` before anything is written, as in `create_at`; added by task 1.7).
2. `conn.unchecked_transaction()`. With a transaction already open on the connection SQLite refuses this (`Error::Database { code: 1 }`, seen) before any file exists. A later stage that stores a document together with rows of its own calls `put` first and opens its transaction afterwards.
3. id = `SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'documents'), 0) + 1`.
4. `seal_document(key, id, content)`; name = `to_hex(&random_array::<16>()?) + ".age"`.
5. Write `<name>.partial` in `paths.documents()` with `write_private_file`, rename it to `<name>`, flush the folder. Point `document.file_written`.
6. `INSERT` the row with that explicit id, the name, the file's SHA-256, `byte_len = content.len()` and `created_at = now`; commit.

`get`: no row → `DocumentNotFound`. File missing, larger than `MAX_BYTES + 65_536` (refused unread), SHA-256 different from the row (compared before decrypting), or `open_document` failing → `DocumentCorrupt`. Added by task 1.7: a row whose `vault_file` is not 32 lower-case hex digits and `.age` (so a row cannot name a file outside `vault/`), or whose `byte_len` differs from the decrypted content's length, → `DocumentCorrupt`; `verify_all` checks every row the same way.
The document key: a missing `document-key` row, or one that is not a blob of UTF-8 text, is `Error::Database { code: db::INTEGRITY }`, and so is a key `seal_document` cannot parse (`open_document` gives `DocumentCorrupt` for it, as for any failure).
`verify`: `PRAGMA cipher_integrity_check` and `PRAGMA foreign_key_check` must return no row and `PRAGMA integrity_check` the one row `ok`, else `Error::Database { code: db::INTEGRITY }`; then `db::verify_settings`, `db::check_identity`, `verify_all`. The page check runs first: it names a damaged page in a row, where `integrity_check` stops at that page with SQLite's own code 11 (seen by task 1.7 with SQLCipher 4.20.0; this plan first listed `integrity_check` first).
`sweep_orphans` leaves folders alone, and a missing `vault/` holds nothing to remove (`Ok(0)`), so a vault whose empty `vault/` was lost still opens.
Step 10 of `unlock_with` is now `session.documents().sweep_orphans()`. Where `recover_at` runs it too, it comes after the header change, so an error from it there is not returned: the next unlock sweeps again (task 1.6c: nothing after the pattern may return an error).
- [x] **Step 1: Write the failing test**
```rust
#[test] fn round_trip() { let a = d.put(b"CANARY-R6N1YD4H invented receipt", t0()).unwrap(); let b = d.put(b"", t0()).unwrap(); assert_eq!((a, b), (DocumentId(1), DocumentId(2)));
    assert_eq!(d.get(a).unwrap().as_slice(), b"CANARY-R6N1YD4H invented receipt"); assert_eq!(d.get(b).unwrap().len(), 0); assert_eq!(d.verify_all().unwrap(), 2);
    /* each file under vault/: name is 32 hex digits + ".age", starts with b"age-encryption.org/v1", holds no "CANARY"; the first row's byte_len is 32 and its
       cipher_sha256 is the file's SHA-256 in hex */ assert_private(paths.root()); }
#[test] fn altered_file_is_refused() { /* flip one byte of a's file: */ assert!(matches!(d.get(a), Err(Error::DocumentCorrupt))); }
#[test] fn swapped_files_are_refused_even_with_matching_hashes() { /* a and b of the same length, so that only the id inside the file tells them apart;
       exchange the two files' contents: get(a) and get(b) are Err(DocumentCorrupt) (hash).
       Then also exchange the two rows' cipher_sha256 with SQL: still Err(DocumentCorrupt) (the id inside the file) */ }
#[test] fn missing_file_and_unknown_id() { /* delete a's file: get(a) is Err(Error::DocumentCorrupt), verify_all is Err; get(DocumentId(99)) is Err(Error::DocumentNotFound) */ }
#[test] fn too_large_is_refused_before_any_work() { let big = vec![0u8; DocumentStore::MAX_BYTES + 1];
    assert!(matches!(d.put(&big, t0()), Err(Error::DocumentTooLarge))); assert_eq!(std::fs::read_dir(paths.documents()).unwrap().count(), 0); }
#[test] fn put_inside_an_open_transaction_is_refused_before_any_file_is_written() { let _tx = s.conn().unchecked_transaction().unwrap();
    assert!(matches!(d.put(b"x", t0()), Err(Error::Database { code: 1 }))); assert_eq!(std::fs::read_dir(paths.documents()).unwrap().count(), 0); }
#[cfg(debug_assertions)] #[test] fn interrupted_put_leaves_an_orphan_that_unlock_removes() {
    /* fault::arm("document.file_written"); put is Err(InjectedFault); one file, no row. lock; unlock_at: vault/ is empty; the next put returns DocumentId(1) and get works */ }
#[test] fn sweep_leaves_other_files_alone() { /* a file "notes.txt" in vault/ survives unlock; "0123…cdef.age.partial" (32 hex digits) does not */ }
#[test] fn ids_are_never_reused() { /* put (1), put (2), DELETE row 2 with SQL, lock, unlock, put returns DocumentId(3) */ }
#[test] fn verify_reports_counts() { /* two documents are put first */ let v = s.verify().unwrap();
    assert_eq!((v.documents, v.key_generation, v.header_source), (2, 1, HeaderSource::Current)); }
// Added by task 1.7 (note 0010): the checks of a row and verify's page check.
#[test] fn a_row_that_does_not_fit_its_file_is_refused() { /* a put; byte_len set to 20 with SQL: get(a) and verify_all are Err(DocumentCorrupt). A copy of
       a's file at <root>/copy.age, and the row set to byte_len 21, vault_file '../copy.age': get(a) and verify_all are still Err(DocumentCorrupt) */ }
#[test] fn verify_finds_a_damaged_page() { /* a put, then CREATE TABLE filler (x BLOB) with one zeroblob(20000) row, so the last page belongs to a table unlock
       does not read; verify is Ok; lock; one bit of the last 4,096-byte page of croesus.db flipped; unlock_at works and verify is
       Err(Database { code: db::INTEGRITY }) */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::documents` does not compile: `no method named `documents` found for struct `session::VaultSession` in the current scope` (E0599), and the same for `verify`; the `pub use documents::…` and `pub use session::…` lines give `unresolved imports` (E0432) for `DocumentId`, `DocumentStore` and `VerifyReport`. (Rust 1.97 reports no "cannot find type `DocumentId`": the tests import `crate::vault::*`, and a name whose import failed raises no second error.)
- [x] **Step 3: Implement the Produces list** following the rules above. The document key is read from `secrets` for each operation, as bytes, into a `zeroize::Zeroizing<String>`, parsed with `age::x25519::Identity::from_str`, and never kept in the session. Encrypt with `age::Encryptor::with_recipients(std::iter::once(&identity.to_public() as &dyn age::Recipient))` and `wrap_output`; decrypt with `age::Decryptor::new(..)?.decrypt(std::iter::once(&identity as &dyn age::Identity))` (both seen working with `age` 0.13.0). Everything stays in memory.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::documents`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add document store with files tied to their records"`

### Task 1.8a: Backup, verify and describe
**Files:**
- Create: `crates/core/src/vault/backup.rs`
- Modify: `crates/core/src/vault/mod.rs` (`pub mod backup;`), `crates/core/src/vault/db.rs`, `crates/core/src/vault/fault.rs` (append `"backup.database_copied"`, `"backup.documents_copied"`, `"backup.manifest_written"`), `crates/core/src/vault/session.rs` (`header` and `data_key`, both `pub(super)`; `pragma_rows` moves to `db.rs`), `crates/core/src/vault/documents.rs` (`is_document_file_name` becomes `pub(super)`), `crates/core/src/vault/wrap.rs` and `crates/core/src/settings.rs` (the `expect(dead_code)` on `Purpose::Backup` and `set_last_backup_at` removed), `docs/decisions/0010-vault-format-and-behaviour.md`
- Test: unit tests in `backup.rs` and `db.rs`
- Since the review of tasks 1.1b to 1.9 also: `crates/core/src/vault/fsutil.rs` (`create_private_dir_flushed` and its test), `crates/core/src/vault/swap.rs` (`TRASH` becomes `pub(crate)`)

**Interfaces:**
- Consumes: `VaultSession` (1.6b, 1.7); `Header`, `fsutil`, `testkit::assert_private` (1.3b); `wrap::{subkey, Purpose, lp}` (1.3a); `db::{open, check_identity}` (1.5a); `settings::set_last_backup_at`, `log::record_at` (1.5b).
- Produces:
```rust
pub struct BackupInfo { pub path: PathBuf, pub created_at: OffsetDateTime, pub key_generation: u64, pub files: u32 }   // files = entries in the manifest
pub struct UnverifiedBackup { pub path: PathBuf, pub vault_id: VaultId, pub kind: VaultKind, pub key_generation: u64,
    pub backup_created_at: OffsetDateTime, pub passphrase_set_at: OffsetDateTime }
pub fn create(session: &VaultSession, destination: &Path, now: OffsetDateTime) -> Result<BackupInfo>;   // write, then settings::set_last_backup_at and log BackupWritten
pub fn verify(session: &VaultSession, backup: &Path) -> Result<()>;   // verify_with_key with the session's data key
pub fn describe_backup(backup: &Path) -> Result<UnverifiedBackup>;    // reads vault.json and manifest.json only; nothing is proven until the backup is unlocked
pub fn list(destination: &Path) -> Result<Vec<UnverifiedBackup>>;     // every describable folder named Croesus-backup-* (not *.partial), oldest first; a missing destination gives an empty list
pub fn backup_due(now: OffsetDateTime, last: Option<OffsetDateTime>) -> bool;   // true when last is None, now - last >= 24 hours, or last > now (finding F36)
pub(crate) fn folder_name(now: OffsetDateTime) -> String;             // "Croesus-backup-" + UTC time as YYYYMMDDTHHMMSSZ
pub(crate) fn write(conn: &rusqlite::Connection, header: &Header, data_key: &SecretBytes<32>, root: &VaultPaths, destination: &Path,
                    now: OffsetDateTime) -> Result<BackupInfo>;
pub(crate) fn verify_with_key(backup: &Path, data_key: &SecretBytes<32>) -> Result<Header>;
pub(crate) fn manifest_canonical_bytes(m: &Manifest) -> Vec<u8>;      // Manifest: the file below as values; a private serde struct ManifestFile reads and writes it
// db.rs
pub(crate) fn snapshot_into(conn: &rusqlite::Connection, dest: &Path) -> Result<()>;
pub(crate) fn pragma_rows(conn: &rusqlite::Connection, name: &str) -> Result<Vec<rusqlite::types::Value>>;   // moved from session.rs
// session.rs: the backup reads the session's header and data key (task 1.9 too)
impl VaultSession { pub(super) fn header(&self) -> &Header; pub(super) fn data_key(&self) -> &SecretBytes<32>; }
// fsutil.rs (added by the review of tasks 1.1b to 1.9): create_private_dir, then each folder it created flushed into the folder that holds it
pub(crate) fn create_private_dir_flushed(path: &Path) -> Result<Vec<PathBuf>>;   // the folders it created, outermost first
```
`snapshot_into`: `dest.to_str()` must be `Some` (a path that is not UTF-8 → `Error::Io { op: "path", kind: InvalidInput }`); `fsutil::write_private_file(dest, b"")`; `conn.execute("VACUUM INTO ?1", [text])`; open the new file and `sync_all`. (`Path` cannot be bound as a parameter; the text can. Seen: the copy opens with the same key and keeps mode `0o600`.)

`manifest.json` (written pretty-printed with a final newline, shown here on fewer lines; `files` sorted by `path`, which uses `/`):
```json
{ "format": 1, "vault_id": "000102030405060708090a0b0c0d0e0f", "key_generation": 1, "created_at": "2026-12-01T00:00:00Z",
  "files": [
    { "path": "croesus.db", "size": 8192, "sha256": "c0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedf" },
    { "path": "vault.json", "size": 1361, "sha256": "e0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff" } ],
  "hmac": "a4c73898fd2a5ddaf64cffe010f0f260183662c2303df6541963f6db34abd7bf" }
```
`hmac` = HMAC-SHA256 under `subkey(data_key, id, Purpose::Backup)` of `lp("croesus/v1/backup-manifest") lp(format) lp(vault id) lp(key_generation as u64) lp(created_at)`, then for each file in order `lp(path) lp(size as u64) lp(sha256, 32 bytes)`. The example is the known answer for K (218 canonical bytes).

`write`, in order (P = `<destination>/<folder_name(now)>.partial`):
1. A destination that is the root, or lies inside it or inside `<root>.rotating`, `<root>.old` or `<root>.trash`, → `BackupInvalid { reason: "inside_vault" }`, before anything is touched: a rotation or a restore discards those folders whole, with every backup in them. Paths are compared after `fs::canonicalize` of their longest part that exists, the rest appended; a rest holding a `..` (after a folder not yet made, which `create_dir_all` would follow back up) → `BackupInvalid { reason: "path" }`. Then `PRAGMA cipher_integrity_check` on the session's connection must return no row, else `BackupInvalid { reason: "database" }`, before anything is touched (added by the security review, finding F14: SQLCipher reads a page whose check fails as zeros, without an error, so `VACUUM INTO` made a copy that passed its own checks, and a restore over the damaged vault then backed that copy up and deleted the original; problem 11). If the destination does not exist, `create_private_dir_flushed` it, which flushes each folder it creates into the folder that holds it. Delete every `Croesus-backup-*.partial` and `Croesus-copy-*.partial` folder in it. (The check, the flush and the second name were added by the review of tasks 1.1b to 1.9: a backup written into `<root>/Backups` was deleted by the next rotation or restore, and a new destination's own entry was never flushed.)
2. `<destination>/<folder_name(now)>` already there → `BackupExists`.
3. `create_private_dir(P)` and `P/vault`.
4. `snapshot_into(conn, P/croesus.db)`. Point `backup.database_copied`.
5. `write_private_file(P/vault.json, header.to_json())`; `copy_private_file` every file the `documents` table names into `P/vault/` (a missing one → `DocumentCorrupt`). Point `backup.documents_copied`.
6. Build the manifest by reading the written files back; write `P/manifest.json` with `write_private_file`; flush `P/vault` and P. Point `backup.manifest_written`.
7. Rename P to the final name; flush the destination.
8. `verify_with_key`; if it fails, delete the folder and return its error.

`verify_with_key`, in order; unless another error is named, a refusal is `BackupInvalid { reason }`:
1. `manifest.json` must read and parse strictly → `"manifest"`.
2. `vault.json` must be there (`"missing_file"`) and pass `Header::from_json` (its error is returned unchanged); the manifest's `vault_id` and `key_generation` must equal the header's → `"manifest"`.
3. The `hmac` must verify under the backup sub-key of `data_key` and the header's vault id → `"hmac"`.
4. Every file the manifest lists is a regular file (`"missing_file"`) of that size (`"size"`) and SHA-256 (`"hash"`); the folder and its `vault/` hold nothing else except `manifest.json` → `"extra_file"`. Changed by the security review (finding F27): each folder may also hold the regular file `.DS_Store` the Mac's Finder leaves in a folder it has shown, or a backup the owner had looked at could be neither restored nor deleted; restore never copies it. AppleDouble `._` files, which a Mac may write on a drive formatted FAT or exFAT, are still refused: which names it writes there has not been seen on a Mac.
5. `croesus.db` opens with `db::open` under the database sub-key, and `integrity_check` and `cipher_integrity_check` find nothing → `"database"`.
6. `db::check_identity` passes and every `documents` row has a manifest entry `vault/<vault_file>` with the row's hash → `"identity"`.

Where the plan was silent (note 0010, task 1.8a):
- `Manifest` holds the values (`VaultId`, `OffsetDateTime`, 32-byte hashes); a private serde struct `ManifestFile` is the file, as `Header` and `HeaderFile` are. "Parse strictly" is `Manifest::from_json`: exactly these fields, each once; format 1; vault id and hashes lower-case hex of their length; key generation 1 or more; `created_at` written `YYYY-MM-DDTHH:MM:SSZ`; each path `croesus.db`, `vault.json` or `vault/` and a name `put` gives; paths in strictly increasing order; `croesus.db` and `vault.json` both listed (so step 5 never makes `db::open` create a file). Any fault is `"manifest"`.
- `write` first checks `now` with `settings::time_text` (nothing is touched before). In step 1 an existing destination is left as it is (only a missing one is created private). In step 5 a row whose file name is not of the form `put` gives, or whose file is missing or not a regular file, is `DocumentCorrupt`, so a row cannot make a backup read or write outside `vault/`. A failure other than an injected fault leaves P for the next `write` to delete, as an interruption does. In step 8 the verification's error is returned even when the folder cannot be deleted.
- `verify_with_key`: links are not followed (`manifest.json` that is not a regular file is `"manifest"`, `vault.json` `"missing_file"`); the size is compared before a file is read, so a file of another size is not hashed; besides `manifest.json` the folder may hold the folder `vault`; a listed file that cannot be read is `io.failed`; every failure in step 5 is `"database"` and every failure in step 6 `"identity"`.
- `folder_name` formats the time in UTC; every caller first checks that `now` has an RFC 3339 form. `list` sorts by the manifest's time, then by path, and skips links and names that are not UTF-8.
- `backup_due` is as written: a `last` in the future (a clock that was wrong) is not due until 24 hours after it. Stage 3 (task 3.12) shows the age of the newest backup. Changed by the security review (finding F36): a `last` in the future is due, or the daily backup stops for as long as the clock was ahead; the backup then taken records the present time.
- [x] **Step 1: Write the failing test**
```rust
// backup.rs
#[test] fn manifest_known_answer() { /* the Manifest above: manifest_canonical_bytes(..).len() == 218; HMAC-SHA256 under the K backup sub-key (task 1.3a) == the "hmac" shown */ }
#[test] fn backup_folder_has_the_exact_layout() { /* vault with settings row ("note", "CANARY-7QX2M9KA") and two documents */ let info = create(&s, &dest, t0()).unwrap();
    assert_eq!(info.path, dest.join("Croesus-backup-20261201T000000Z")); assert_eq!((info.files, info.key_generation), (4, 1));
    /* entries are exactly: croesus.db, manifest.json, vault.json, vault/ holding two *.age files; settings::last_backup_at == Some(t0()) */
    assert_private(&info.path); verify(&s, &info.path).unwrap(); }
#[test] fn backup_holds_no_marker_and_no_plain_database() { /* for every file in the backup: no b"CANARY", no b"SQLite format 3" */ }
#[test] fn damaged_backup_is_refused() {
    for (damage, reason) in [("flip a byte in croesus.db", "hash"), ("flip a byte in a document", "hash"), ("delete a document", "missing_file"), ("add vault/extra.age", "extra_file"),
                             ("change a size in manifest.json", "hmac"), ("replace vault.json with another vault's", "manifest"), ("delete vault.json", "missing_file")] {
        /* fresh copy of a good backup; apply `damage` */ assert!(matches!(verify(&s, &copy), Err(Error::BackupInvalid { reason: r }) if r == reason)); } }
#[cfg(debug_assertions)] #[test] fn interrupted_backup_leaves_no_final_folder() {
    for point in ["backup.database_copied", "backup.documents_copied", "backup.manifest_written"] {
        /* arm; create is Err(InjectedFault); list(&dest) is empty; create again one second later is Ok and no *.partial folder remains
           (in the same second the new folder takes the name of the one left behind, so its removal would go unseen) */ } }
#[test] fn describe_reads_without_unlocking() { let d = describe_backup(&info.path).unwrap();
    assert_eq!((d.vault_id, d.kind, d.key_generation, d.backup_created_at, d.passphrase_set_at), (s.vault_id(), VaultKind::Invented, 1, t0(), t0())); }
#[test] fn second_backup_in_the_same_second_is_refused() { assert!(matches!(create(&s, &dest, t0()), Err(Error::BackupExists))); }
#[test] fn backup_due_after_24_hours() { assert!(backup_due(t0(), None)); assert!(!backup_due(t0() + time::SignedDuration::seconds(86_399), Some(t0())));
    assert!(backup_due(t0() + time::SignedDuration::seconds(86_400), Some(t0()))); }
// Added by task 1.8a (note 0010): each fails when the check it names is removed (checked).
#[test] fn list_gives_describable_backups_oldest_first() { /* backups at t0 + 1 hour and t0; folders "Croesus-backup-20261202T000000Z.partial", "Croesus-backup-broken"
    and "photos": list gives the two backups, oldest first; a missing destination gives an empty list */ }
#[test] fn the_inside_of_a_backup_is_checked_too() { /* damage re-signed with the session's data key: a flipped byte in the last page of croesus.db
    (a table neither db::open nor step 6 reads) is "database"; a document and its entry removed is "identity"; another vault's backup is "hmac" */ }
#[test] fn more_damage_is_named() { /* a file or a folder beside the manifest is "extra_file"; a document cut short is "size" */ }
#[test] fn a_damaged_vault_gives_no_backup() { /* a flipped byte in a document of the vault: Err(BackupInvalid { reason: "identity" }) and dest is empty;
    the file deleted: Err(DocumentCorrupt), list(&dest) is empty, last_backup_at is None; the file put back: create is Ok */ }
// Added by the review of tasks 1.1b to 1.9 (note 0010).
#[test] fn no_backup_is_written_inside_the_vault() { /* create into the root, <root>/Backups, <root>/vault/Backups, <root>.rotating/Backups, <root>.old,
    <root>.trash/Backups and (Unix) <a link to the root>/Backups: Err(BackupInvalid { reason: "inside_vault" }); into <tmp>/missing/../vault/Backups:
    Err(BackupInvalid { reason: "path" }); the root's files and names and the folder that holds it unchanged, last_backup_at is None;
    create into <tmp>/Backups and into <root>.snapshots is Ok */ }
// fsutil.rs, added by the review of tasks 1.1b to 1.9
#[test] fn each_new_folder_is_flushed_into_the_folder_that_holds_it() { /* create_private_dir_flushed(<tmp>/a/b) returns [<tmp>/a, <tmp>/a/b], both private;
    called again, and on <tmp>, it returns nothing */ }
// db.rs
#[cfg(unix)] #[test] fn snapshot_refuses_a_path_that_is_not_text() { use std::os::unix::ffi::OsStrExt; let bad = db.with_file_name(std::ffi::OsStr::from_bytes(b"\xff.db"));
    assert!(matches!(snapshot_into(&conn, &bad), Err(Error::Io { op: "path", kind: std::io::ErrorKind::InvalidInput }))); }
```
  The tests in `backup.rs` name the vault items they use (`use crate::vault::{VaultId, VaultKind, VaultSession};`) instead of `use crate::vault::*`: that glob brings in the vault's own `create`, which at Step 2 gives E0061 ("this function takes 4 arguments but 3 arguments were supplied") and, once `backup::create` exists, makes `create` ambiguous between the two globs.
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::backup` does not compile: `cannot find function `create` in this scope` (E0425), and the same kind of error for `verify`, `list`, `describe_backup`, `snapshot_into`, `backup_due` and `manifest_canonical_bytes`; `Manifest::from_json` gives `cannot find type `Manifest` in this scope` (E0433).
- [x] **Step 3: Implement the Produces list** following the ordered lists above.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::backup && cargo test -p croesus-core vault::db`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plans` then `git commit -m "Add verified backups with a signed manifest"`

### Task 1.8b: Restore, delete, and the backup before an upgrade
**Files:**
- Modify: `crates/core/src/vault/backup.rs`, `crates/core/src/vault/mod.rs` (the hook in step 8 of `unlock_with`), `crates/core/src/vault/fault.rs` (append `"restore.staged_built"`), `crates/core/src/vault/swap.rs` (the `expect(dead_code)` on `OldFolder::KeepAs` removed), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/plan.md` (tick 1.8)
- Test: unit tests in `backup.rs`

**Interfaces:**
- Consumes: 1.8a; `swap::{install, OldFolder, repair_siblings, repair_in_root, holds_vault, is_empty_or_absent, refuse_real_in_debug}`, `SwapLock`, `VaultLock` (1.6a); `Reauth::check`, `unlock_with` (1.6b); `header::load`, `fsutil::copy_private_file` (1.3b); `testkit::one_more` (1.5a).
- Produces:
```rust
pub enum Credential<'a> { Passphrase(&'a Passphrase), RecoveryKey(&'a RecoveryKey) }
#[derive(Debug, PartialEq, Eq)] pub enum Previous { None, BackedUp(PathBuf), SetAside(PathBuf) }
pub struct RestoreReport { pub vault_id: VaultId, pub key_generation: u64, pub backup_created_at: OffsetDateTime, pub previous: Previous,
    pub needs_recover: bool }   // needs_recover: added by the review of tasks 1.1b to 1.9
pub fn restore(backup: &Path, paths: &VaultPaths, credential: Credential<'_>, now: OffsetDateTime) -> Result<RestoreReport>;
pub fn delete(session: &VaultSession, reauth: &Reauth, backup: &Path, now: OffsetDateTime) -> Result<()>;
// Added by the security review (findings F15 and F28): every folder this module makes, and what rotation lists
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum CopyKind { Backup, Unfinished, SetAside, WholeCopy }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct EarlierCopy { pub path: PathBuf, pub kind: CopyKind, pub vault_id: VaultId, pub key_generation: u64,
    pub created_at: OffsetDateTime }   // the time in the folder's name
pub fn copies_in(folder: &Path) -> Result<Vec<EarlierCopy>>;   // Croesus-backup-*, Croesus-replaced-*, Croesus-copy-*, and *.partial of the first and last, whose header loads
// Added by the review of tasks 1.1b to 1.9: the snapshot before an upgrade when the vault's own content cannot be signed (hook rules below)
pub(crate) fn copy_whole(paths: &VaultPaths, now: OffsetDateTime) -> Result<PathBuf>;
```
`restore`, in order (R, N as in task 1.6a; "holds a vault" is `swap::holds_vault`):
1. `swap::refuse_unusable(paths)` (added by the security review, findings F19 and F26). A backup that lies inside R, N, `<root>.old` or `<root>.trash` (paths compared as in step 1 of `write`) → `BackupInvalid { reason: "inside_vault" }`: the swap or its repair would move or delete it (added by the review of tasks 1.1b to 1.9). Read the backup's `vault.json`: missing → `BackupInvalid { reason: "missing_file" }`; an error from `Header::from_json` is returned unchanged. In a debug build a `Real` header → `RealVaultInDevBuild`, and then `swap::refuse_real_in_debug(paths)` for the present root. Nothing has been touched.
2. `SwapLock` (busy → `InUse`); `repair_siblings`. If R holds a vault: `VaultLock` (busy → `InUse`) and `repair_in_root`. If it holds none, R must pass `is_empty_or_absent`, else `FolderNotEmpty`.
3. Unwrap the backup's data key with the credential (`WrongPassphrase` or `WrongRecoveryKey`); `verify_check`; `verify_with_key(backup, &data_key)`. The copy's `user_version` must not be above every migration of this build, `db::MIGRATIONS` (`db::refuse_too_new`: `DatabaseTooNew`); added by the security review (finding F31): a backup a newer build had upgraded replaced the working vault with one this build cannot open. A refusal up to here has changed nothing on disk.
4. If R holds a vault, save its present state. Try, in this order: `header::load(paths)`; unwrap with the same credential; `verify_check`; `db::open` under its database sub-key; `backup::write` into `paths.snapshots()`; close the database.
   - All of it worked → `Previous::BackedUp(path)`; the old folder is discarded at the swap.
   - Anything failed (another passphrase, a damaged header or database, a missing document file, a failed write; only an `InjectedFault` is returned as it is) → delete every `Croesus-backup-*.partial` and `Croesus-copy-*.partial` folder in `paths.snapshots()` and keep the old folder whole: `Previous::SetAside(<root>.snapshots/Croesus-replaced-<YYYYMMDDTHHMMSSZ>)`. A folder of that name already there → `BackupExists`, with nothing changed.
   - R holds anything but a vault folder's own files (`swap::holds_only_vault_files`) → no backup is tried, and the old folder is kept whole in the same way (`SetAside`, or `BackupExists`). A backup holds only the vault's own files and the folder is then deleted whole, so a file the owner had put in it was lost (added by the security review, finding F18).
   - R holds no vault → `Previous::None`.
5. Build N: `create_private_dir(N)` and `N/vault`; `copy_private_file` for `vault.json`, `croesus.db` and every `vault/` file the manifest lists; check each copy's size and SHA-256 against the manifest (`BackupInvalid { reason: "size" }` or `"hash"`); flush `N/vault` and N. Point `restore.staged_built`. A failure here leaves N for the next repair to remove.
6. `swap::install` with `OldFolder::KeepAs(&set_aside)` after `SetAside`, otherwise `OldFolder::Discard`.
7. Return the report; `needs_recover` is true when the credential was the recovery key. No session is returned: the caller then calls `unlock`, or, when `needs_recover` is true, `recover` with the same key, which makes the owner choose a new passphrase and take a new recovery key (design 9.2). (`needs_recover` was added by the review of tasks 1.1b to 1.9: the restored header still opens with the key typed, and nothing told a caller to replace it; task 1.10's command does it, problem 19.)

`delete`, in order: `reauth.check`; the folder's name must start with `Croesus-backup-` (`BackupInvalid { reason: "name" }`); its `manifest.json` must parse (`"manifest"`) and carry this session's vault id (`BackupOtherVault`); it may hold only regular files the manifest lists plus `manifest.json` and the `vault` folder, and `.DS_Store` in either folder (finding F27) (`"extra_file"`); only then remove it and flush its parent. Changed by the security review (findings F15 and F28): every name `copies_in` recognises is accepted; for a folder other than a backup, its header must load (`"header"`) and carry this session's vault id (`BackupOtherVault`), and it may hold only a vault folder's own files (`vault.json`, `vault.json.prev`, `vault.json.new`, `croesus.db`, `croesus.db-journal`, `manifest.json`, `vault.lock`, `COMPLETE`, `.DS_Store`, and `vault/` with document files, with or without `.partial`, and `.DS_Store`) (`"extra_file"`); it is removed with the header file it loaded from last.

The hook in step 8 of `unlock_with` becomes `backup::write(conn, &header, &data_key, paths, &paths.snapshots(), now)`, with these rules:
- `Ok` → the upgrade goes ahead.
- `Err(BackupExists)`: an earlier attempt in the same second already took the snapshot. If the folder `paths.snapshots()/folder_name(now)` passes `verify_with_key` and its header has this vault id and key generation, it counts as taken and the upgrade goes ahead.
- `Err(DocumentCorrupt)`, or `Err(BackupInvalid { reason })` with `reason` `"database"` or `"identity"`: the vault's own content cannot be signed (a document file missing or altered, a database copy that fails its check). The snapshot is then `backup::copy_whole(paths, now)`, in order (S = `paths.snapshots()`): `now` checked; a missing S `create_private_dir_flushed`; every `Croesus-backup-*.partial` and `Croesus-copy-*.partial` folder in S deleted; `S/Croesus-copy-<YYYYMMDDTHHMMSSZ>` already there → `BackupExists`; `<that name>.partial` and its `vault/` made private, with a private copy (`copy_private_file`) of every regular file in the root but `vault.lock` and of every regular file in `vault/` (links and other folders are not copied); both folders flushed; renamed to the final name; S flushed. Once the copy is made the upgrade goes ahead; any failure of it, a copy of that name already there included, is `UpgradeNeedsBackup` (an unlock a second later takes its own). The database file is copied as it is: no transaction is open when `migrate` calls the hook, and the journal mode is `DELETE`, so the file is whole. Nothing in the copy is checked; it is the vault as it was, damage included, and opens with its passphrase. (Changed by the review of tasks 1.1b to 1.9, decision 25: refusing the upgrade locked the owner out of a vault with one damaged document after any update that adds a migration, against decision 24 and problem 9.)
- Every other error is returned as `Error::UpgradeNeedsBackup` and nothing is upgraded: a failure of `<root>.snapshots` itself, or of the signed backup's own files.
- When `migrate` applied at least one file: `log::record_at(conn, LogCode::DatabaseUpgraded, &[], now)`.
- An upgrade that was interrupted is simply tried again at the next unlock, snapshot first; a retry in a later second leaves a second snapshot.

Where the plan was silent (note 0010, task 1.8b):
- `restore` checks `now` with `settings::time_text` before step 1 reads anything. In step 1 a `vault.json` that is not a regular file (a link) is `"missing_file"`, as in `verify_with_key`. In step 3 the header `verify_with_key` reads must equal the one step 1 opened (`"manifest"`), so the header installed is the one the credential opened. `Credential::open` (private) unwraps and runs `verify_check`, in step 3 and in step 4 alike.
- Step 4: `header::load` may fall back to `vault.json.prev`, as an unlock does; a missing `croesus.db` fails before `db::open`, which would make an empty one in the folder that is kept; a header that fails its check is set aside, not backed up. The `*.partial` folders are deleted only when `<root>.snapshots` exists; one that is not a folder makes `restore` fail with `io.failed` before N is built.
- Step 5 copies the manifest's list (it holds `vault.json` and `croesus.db`). Both locks are freed after `swap::install`, the vault's own first.
- `delete`: a path that is not a folder, or is a link, is `"manifest"`; in it, a link or a folder other than `vault` is `"extra_file"`; a backup missing some listed files can be deleted. The folder is removed with `fsutil::remove_tree_marker_last(backup, "manifest.json")`, so a deletion cut short leaves a folder that `delete` accepts again. The signature is not checked: a backup from before a rotation no longer verifies, and those are the ones rotation asks the owner to delete.
- The hook is `snapshot_before_upgrade` in `mod.rs`. `recover_at` shares step 8 and so takes the same snapshot before an upgrade. An injected fault inside the hook's `write` is `UpgradeNeedsBackup`, as "every other error" says.
- `Previous` and `RestoreReport` derive `Debug`, `PartialEq` and `Eq`.
- [x] **Step 1: Write the failing test.** `user_version` and `table_exists` are the helpers of task 1.5a, copied to the top of this test module.
```rust
#[test] fn restore_into_an_empty_folder_reproduces_the_vault() {
    let report = restore(&backup, &other, Credential::Passphrase(&Passphrase::new(P1)), t0()).unwrap(); assert_eq!(report.previous, Previous::None); assert_private(other.root());
    assert!(!report.needs_recover);   // added by the review of tasks 1.1b to 1.9
    let r = unlock_at(&other, &Passphrase::new(P1), t0()).unwrap(); /* same vault id, same settings row, both documents byte for byte, r.verify() is Ok */ }
#[test] fn restore_refuses_damaged_backup_and_changes_nothing() { /* one flipped byte in the backup's croesus.db: Err(BackupInvalid { reason: "hash" });
       every file under the present root is byte for byte as before; no sibling folders */ }
#[test] fn restore_with_wrong_passphrase_changes_nothing() { /* Credential::Passphrase(P2): Err(Error::WrongPassphrase); present root unchanged */ }
#[test] fn restore_is_refused_while_a_session_is_open() { /* Err(Error::InUse) */ }
#[test] fn restore_over_same_passphrase_vault_backs_it_up_first() { /* backup at t0; then add settings row ("after", "1"); lock; restore at t0 + 1 hour */
    let Previous::BackedUp(snap) = report.previous else { panic!() }; assert!(snap.starts_with(paths.snapshots()));
    /* unlock: row "after" is absent. lock; restore(&snap, ..) at t0 + 2 hours, then unlock: row "after" is back */ }
#[test] fn restore_over_other_passphrase_vault_sets_it_aside() { /* present vault made with P2; backup of another vault made with P1 */
    let Previous::SetAside(kept) = report.previous else { panic!() };
    unlock_at(&VaultPaths::new(&kept), &Passphrase::new(P2), t0()).unwrap(); unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap(); }
#[test] fn restore_over_a_damaged_vault_sets_it_aside() { /* backup at t0; lock; cut the present croesus.db down to its first 100 bytes */
    let report = restore(&backup, &paths, Credential::Passphrase(&Passphrase::new(P1)), t0() + time::SignedDuration::hours(1)).unwrap();
    let Previous::SetAside(kept) = report.previous else { panic!() }; assert_eq!(kept, paths.snapshots().join("Croesus-replaced-20261201T010000Z"));
    assert_eq!(std::fs::metadata(kept.join("croesus.db")).unwrap().len(), 100); unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap().verify().unwrap();
    /* a second case, on a fresh vault with two documents: the database is whole and one document file is deleted before the restore. SetAside again,
       and paths.snapshots() holds the set-aside folder and nothing else (no *.partial folder) */ }
#[cfg(debug_assertions)] #[test] fn a_debug_build_touches_no_vault_whose_header_does_not_load() { /* added by the security review, finding F32. backup at t0; lock;
       cut vault.json to its first 50 bytes (there is no vault.json.prev); write a vault.json.new. restore at t0 + 1 hour, unlock_at and repair_interrupted
       are each Err(HeaderCorrupt), and the files under the root are unchanged (vault.json.new kept), with no <root>.snapshots and no <root>.rotating.
       Then the folder renamed to <root>.old: unlock_at is Err(HeaderCorrupt), <root>.old unchanged and no root made */ }
#[test] fn restore_with_a_recovery_key_then_recover() { /* restore(.., Credential::RecoveryKey(&rk), ..) is Ok; recover_at(&paths, &rk, P2) is Ok.
       Added by the review of tasks 1.1b to 1.9: report.needs_recover is true; after recover_at, test_recovery_key with rk is Err(WrongRecoveryKey),
       with the new key Ok, and unlock_at with P1 is Err(WrongPassphrase) */ }
#[cfg(debug_assertions)] #[test] fn restore_interrupted_at_each_point_leaves_old_or_new() {
    for (point, state) in [("restore.staged_built", "old"), ("swap.marker_written", "old"), ("swap.old_renamed", "old"), ("swap.new_renamed", "old"), ("swap.committed", "new")] {
        /* present vault has row ("state", "old"), the backup has ("state", "new"); arm; restore is Err(InjectedFault); unlock_at(P1) is Ok, the row equals `state`,
           verify() is Ok, no .rotating/.old/.trash left */ } }
#[test] fn delete_needs_reauth_and_a_backup_of_this_vault() {
    assert!(matches!(delete(&s, &r, &other_vaults_backup, t0()), Err(Error::BackupOtherVault)));
    assert!(matches!(delete(&s, &r, &plain_folder_named_photos, t0()), Err(Error::BackupInvalid { reason: "name" })));
    assert!(matches!(delete(&s, &r, &backup, t0() + time::SignedDuration::seconds(121)), Err(Error::ReauthExpired))); delete(&s, &r, &backup, t0()).unwrap(); assert!(!backup.exists()); }
#[test] fn upgrade_takes_a_backup_first() { let (more, n) = (one_more(), db::MIGRATIONS.len() as i64); /* vault made with MIGRATIONS; lock */
    unlock_with(&paths, &Passphrase::new(P1), t0(), &more).unwrap().lock(); let snaps = list(&paths.snapshots()).unwrap(); assert_eq!(snaps.len(), 1);
    /* restoring snaps[0] into `other` and unlocking that with unlock_at gives a database whose user_version is n and that has no test_upgrade table */
    let s = unlock_with(&paths, &Passphrase::new(P1), t0() + time::SignedDuration::hours(1), &more).unwrap();   // nothing is pending: no second snapshot
    assert_eq!(list(&paths.snapshots()).unwrap().len(), 1); /* the log holds exactly one row with code "database.upgraded" */ }
#[test] fn upgrade_without_a_backup_is_refused() { /* vault made with MIGRATIONS; lock; put a plain file where the folder <root>.snapshots would go */
    assert!(matches!(unlock_with(&paths, &Passphrase::new(P1), t0(), &one_more()), Err(Error::UpgradeNeedsBackup)));
    /* remove the file: unlock_at(P1) is Ok and user_version is still db::MIGRATIONS.len() */ }
#[cfg(debug_assertions)] #[test] fn interrupted_upgrade_opens_in_the_old_state() { let (more, n) = (one_more(), db::MIGRATIONS.len() as i64);
    for (retry_at, snapshots) in [(t0(), 1), (t0() + time::SignedDuration::hours(1), 2)] { /* fresh vault with settings row ("state", "old"); lock */
        fault::arm("migrate.applied_uncommitted"); assert!(matches!(unlock_with(&paths, &Passphrase::new(P1), t0(), &more), Err(Error::InjectedFault { .. })));
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap(); assert_eq!(user_version(s.conn()), n); assert!(!table_exists(s.conn(), "test_upgrade"));
        /* row "state" is "old"; s.verify() is Ok */ s.lock(); assert_eq!(list(&paths.snapshots()).unwrap().len(), 1);
        let s = unlock_with(&paths, &Passphrase::new(P1), retry_at, &more).unwrap();     // in the same second the snapshot already there counts as taken
        assert_eq!(user_version(s.conn()), n + 1); assert_eq!(list(&paths.snapshots()).unwrap().len(), snapshots); } }
// Added by task 1.8b (note 0010): each fails when the rule it names is removed (checked).
#[test] fn restore_refusals_before_the_key_touch_nothing() { /* a time with no RFC 3339 form: Err(Io { op: "time", .. }); a backup without vault.json:
    "missing_file"; in a debug build, a backup whose vault.json says "real": RealVaultInDevBuild; none of them makes `other` or <other>.swap.lock;
    `other` holding notes.txt: Err(FolderNotEmpty), notes.txt alone in it */ }
#[test] fn restore_keeps_what_it_cannot_back_up_as_it_is() { /* a backup whose vault.json has another created_at (bound into no wrap): Err(HeaderTampered);
    a present vault without croesus.db, and the folder <root>.snapshots/Croesus-replaced-20261201T010000Z already there: Err(BackupExists), the root unchanged
    and nothing else beside it; that folder removed: SetAside, and the kept folder holds no croesus.db; a present vault with another created_at: SetAside */ }
#[cfg(debug_assertions)] #[test] fn a_fault_while_the_present_state_is_backed_up_is_returned() { /* arm "backup.database_copied":
    Err(InjectedFault), <root>.snapshots holds only Croesus-backup-20261201T010000Z.partial, unlock_at(P1) and verify() are Ok */ }
#[test] fn delete_removes_only_a_backup_it_recognises() { /* a Croesus-backup-* folder without manifest.json: "manifest"; a file beside the manifest or in
    vault/: "extra_file"; on Unix a link to the backup: "manifest"; each leaves the folder as it was; a backup missing a document and croesus.db is deleted */ }
#[test] fn only_a_verified_snapshot_of_this_vault_counts_as_taken() { /* another vault's backup made at t0() into <root>.snapshots:
    unlock_with(.., t0(), &one_more()) is Err(UpgradeNeedsBackup); unlock_at gives user_version n and no test_upgrade table */ }
// Added by the review of tasks 1.1b to 1.9 (note 0010).
#[test] fn restore_refuses_a_backup_inside_the_vault() { /* a copy of a good backup in <root>/Backups, then in <root>.rotating: restore from it is
    Err(BackupInvalid { reason: "inside_vault" }); the root's files unchanged, the copy still there, no <root>.snapshots */ }
#[test] fn upgrade_of_a_damaged_vault_copies_it_whole_first() { /* a vault with two documents, locked, one document file deleted (then, on a fresh
    vault, one flipped byte in it): unlock_with(.., t0(), &one_more()) is Ok with user_version n + 1; <root>.snapshots holds exactly
    Croesus-copy-20261201T000000Z, list of it is empty; the copy is private and holds every file of the root as it was before the unlock, vault.lock
    aside; unlock_at on the copy gives user_version n and no test_upgrade table. A third vault with a document deleted and a folder
    Croesus-copy-20261201T000000Z already in <root>.snapshots: Err(UpgradeNeedsBackup), that folder still empty, user_version n; at t0 + 1 second
    the upgrade is Ok and <root>.snapshots holds both copies */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::backup` does not compile: `cannot find function `restore` in this scope` (E0425) and the same for `delete`; `cannot find type `Credential` in this scope` (E0433) and the same for `Previous`.
- [x] **Step 3: Implement the Produces list** following the two ordered lists and the hook rules above.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::backup`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add restore, backup deletion and the backup before an upgrade"`

### Task 1.9: Rotate keys
**Files:**
- Create: `crates/core/src/vault/rotate.rs`
- Modify: `crates/core/src/vault/mod.rs` (`pub mod rotate;`), `crates/core/src/vault/db.rs`, `crates/core/src/vault/fault.rs` (append `"rotate.database_exported"`, `"rotate.documents_reencrypted"`, `"rotate.header_written"`), `crates/core/src/vault/session.rs` (`close_keeping_lock`, which `lock` now calls), `crates/core/src/vault/documents.rs` (`new_file_name` and `sha256_hex`, shared with `put`), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/plan.md` (tick 1.9)
- Test: unit tests in `rotate.rs`; one in `db.rs` for `export_rekeyed`

**Interfaces:**
- Consumes: `VaultSession` internals (header, data key, connection) and `documents::new_document_key` (1.6b); `documents::{seal_document, open_document}` (1.7); `swap::install`, `SwapLock`, `VaultLock` (1.6a); `backup::list` (1.8a); `settings::backup_destination` (1.5b).
- Produces:
```rust
pub struct StaleBackup { pub path: PathBuf, pub kind: backup::CopyKind, pub key_generation: u64, pub backup_created_at: OffsetDateTime }   // kind: security review, F15 and F28
pub struct RotationReport { pub old_generation: u64, pub new_generation: u64, pub documents: u32, pub stale_backups: Vec<StaleBackup> }
pub struct Rotated { pub session: VaultSession, pub recovery_key: RecoveryKey, pub report: RotationReport }
pub struct RotateFailed { pub error: Error, pub session: Option<VaultSession> }   // Debug prints "RotateFailed(<code>)" and nothing of the session
pub fn rotate(session: VaultSession, passphrase: &Passphrase, now: OffsetDateTime) -> std::result::Result<Rotated, Box<RotateFailed>>;   // vault::rotate::rotate
// db.rs
pub(crate) fn export_rekeyed(conn: &rusqlite::Connection, dest: &Path, new_key: &SecretBytes<32>) -> Result<()>;
// session.rs: `lock` without freeing `vault.lock`, which it hands back
pub(super) fn close_keeping_lock(self) -> VaultLock;
// documents.rs, shared with `put`
pub(super) fn new_file_name() -> Result<String>;   pub(super) fn sha256_hex(bytes: &[u8]) -> String;
```
`rotate` returns `Box<RotateFailed>`, not `RotateFailed`: the session inside makes the error at least 520 bytes, which clippy refuses (`result_large_err`), and the plan's tests read the same with the box (note 0010, task 1.9). `StaleBackup` and `RotationReport` derive `Debug`, `Clone`, `PartialEq` and `Eq`; `Rotated` derives `Debug` (the session and the recovery key print no secret).
`export_rekeyed`: `dest.to_str()` as in `snapshot_into`; `fsutil::write_private_file(dest, b"")`; then exactly this (`?2` is the text `x'<64 hex digits>'`, built in a wiped buffer and bound as a parameter); then flush the new file.
```sql
ATTACH DATABASE ?1 AS rotated KEY ?2;
PRAGMA rotated.cipher_page_size = 4096;  PRAGMA rotated.cipher_hmac_algorithm = HMAC_SHA512;
PRAGMA rotated.cipher_kdf_algorithm = PBKDF2_HMAC_SHA512;  PRAGMA rotated.cipher_plaintext_header_size = 0;
SELECT sqlcipher_export('rotated');
PRAGMA rotated.user_version = <the source's user_version>;   -- sqlcipher_export leaves it at 0 (seen); the document id counter is copied (seen)
DETACH DATABASE rotated;
```
`rotate`, in order (R, N as in task 1.6a):
1. Check the passphrase against the current header: `derive_key_a`, `wrap::unwrap` (`None` → `WrongPassphrase`). This is the re-entry, so no `Reauth` is taken. Before the passphrase is hashed, R must hold nothing but a vault folder's own files (`swap::holds_only_vault_files`), else `Err(FolderHoldsOtherFiles)`: step 8 discards the old folder whole, and a file or folder of the owner's in it went with it; cut short after the swap's first rename or its commit, such a rotation also left the vault refused by the repair (`vault.repair_unclear folder=old` or `folder=trash`) until the file was moved by hand. Refused rather than kept: the rest of the old folder holds the old keys, which must not survive (added by the security review, finding F18, reopened).
2. `SwapLock` (busy → `InUse`). A failure in step 1 or 2 has changed nothing and hands the session back: `RotateFailed { session: Some(..) }`, so a mistyped passphrase or a file to move out does not lock the vault. From step 3 on a failure returns `session: None`: the vault is locked, and the next unlock repairs what was left and opens the old state or the new one.
3. Delete N if it exists. One that holds anything a swap does not put there (`swap::holds_only_vault_files`) is kept: `Err(RepairUnclear { folder: "rotating" })` (added by the security review, finding F29).
4. Make a new data key, hashing salt, recovery key, recovery salt and document key. The vault id, kind, hashing settings, `created_at` and `passphrase_set_at` stay; `key_generation` goes up by 1.
5. `create_private_dir(N)` and `N/vault`; `db::export_rekeyed` from the session's connection into `N/croesus.db` under the new database sub-key. Point `rotate.database_exported`.
6. Open `N/croesus.db` with `db::open` and, in one transaction: `write_identity(id, new generation)`; replace the `document-key` row of `secrets`; for each `documents` row read the old file, `open_document` with the old key, `seal_document` with the new key, write it into `N/vault` under a new random name, update `vault_file` and `cipher_sha256`; `log::record_at(KeysRotated)`. Commit; close. Point `rotate.documents_reencrypted`.
7. Write the new header, with both wraps under the new keys and sealed with the new data key, to `N/vault.json`; flush `N/vault` and N. Point `rotate.header_written`.
8. Close the old connection; `swap::install(paths, &swap_lock, OldFolder::Discard)`. Step 1 found the old folder to hold only the vault's own files; one put there while the rotation runs is not seen, as with create and restore.
9. Take the `VaultLock` of the new root, then release the `SwapLock`; open the new database and build the session (`HeaderSource::Current`).
10. Report: the number of documents, and as `stale_backups` every entry of `backup::list` over `settings::backup_destination` (when set) and over `paths.snapshots()` that has this vault id and a lower `key_generation`. Changed by the security review (findings F15 and F28): `backup::copies_in` instead of `backup::list`, so that unfinished backups, the vault folders a restore set aside and the whole copies taken before an upgrade, which all still open with the old keys, are listed too; the time is the one in the folder's name.

Where the plan was silent (note 0010, task 1.9):
- Step 1 first checks `now` with `settings::time_text`, then the vault folder (security review, finding F18, reopened), then hashes and unwraps with `VaultSession::reauth_at` (the same `derive_key_a` and `wrap::unwrap`; the proof is dropped). A refusal of any hands the session back.
- Step 3 deletes N with `fsutil::remove_tree_marker_last(N, "COMPLETE")`, as the repair does. Step 4 starts from a copy of the session's header, so the format stays too; a `key_generation` that cannot go up by 1 is `vault.header_corrupt field=key_generation`.
- `export_rekeyed` reads the source's `user_version` before it writes anything, and runs `DETACH` also when a step after the `ATTACH` failed, returning that step's error.
- Step 6 reads each document with `DocumentStore::get` from the session, so every check of `get` applies (file name, size, hash, the id inside, length): a damaged document stops the rotation. The `document-key` row is replaced with an `UPDATE` that must change exactly one row (a missing row is `database.failed code=-3`, as `read_document_key` reports it). Each new file is written straight into `N/vault` (no `.partial` name: an interrupted build discards N whole). `cipher_version` is read from the new database after the commit, as `create_at` does, and goes into the new header.
- Step 7 seals the header, reads its bytes back with `Header::from_json` and `verify_check` before writing them, as `create_at` does; the session keeps the header read back.
- Step 8 closes the old database with `VaultSession::close_keeping_lock`, which wipes the old keys and hands back `vault.lock`, so the vault stays held through the swap. Step 9 takes the new root's lock, then frees the old lock and the swap lock.
- Step 10 returns no error: the rotation is done and its new recovery key must reach the caller, so a setting or a folder that cannot be read adds nothing. Each folder is listed once, and the list is sorted oldest first (by the manifest's time, then by path), as `backup::list` sorts.
- An error after the commit inside `swap::install`, or in step 9, still returns `session: None`: the vault opens with the passphrase at the new key generation, and its new recovery key never reached the caller (problem 16).
- [x] **Step 1: Write the failing test**
```rust
#[test] fn rotation_replaces_every_key() { /* vault with settings row ("note", "CANARY-7QX2M9KA") and two documents; remember vault id, header bytes, document file names */
    let Rotated { session: s, recovery_key: rk2, report } = rotate(s, &Passphrase::new(P1), t0()).unwrap();
    assert_eq!((report.old_generation, report.new_generation, report.documents, s.key_generation()), (1, 2, 2, 2)); assert_eq!(s.vault_id(), old_id);
    assert_eq!(s.documents().get(DocumentId(1)).unwrap().as_slice(), first_content); s.verify().unwrap();
    /* settings row intact; no old file name remains in vault/; kdf.salt differs; no vault.json.prev */ s.lock(); assert_private(paths.root());
    unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap().lock(); test_recovery_key(&paths, &rk2).unwrap(); assert!(matches!(test_recovery_key(&paths, &rk), Err(Error::WrongRecoveryKey))); }
#[test] fn old_keys_open_nothing_afterwards() {
    /* a scratch root holding the OLD vault.json beside the NEW croesus.db: */ assert!(matches!(unlock_at(&scratch, &Passphrase::new(P1), t0()), Err(Error::HeaderDatabaseMismatch)));
    /* the old document key (read from secrets before rotating) with open_document on every new file: */ assert!(matches!(opened, Err(Error::DocumentCorrupt))); }
#[cfg(debug_assertions)] #[test] fn rotation_interrupted_at_each_point_leaves_one_working_vault() {
    for (point, generation) in [("rotate.database_exported", 1), ("rotate.documents_reencrypted", 1), ("rotate.header_written", 1), ("swap.marker_written", 1),
                                ("swap.old_renamed", 1), ("swap.new_renamed", 1), ("swap.committed", 2)] {
        /* fresh vault with two documents; arm */ let failed = rotate(s, &Passphrase::new(P1), t0()).err().unwrap();
        assert!(matches!(failed.error, Error::InjectedFault { .. })); assert!(failed.session.is_none());
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap(); assert_eq!(s.key_generation(), generation); assert_eq!(s.verify().unwrap().documents, 2);
        assert_eq!(test_recovery_key(&paths, &rk).is_ok(), generation == 1);
        for gone in [paths.sibling(".rotating"), paths.sibling(".old"), paths.sibling(".trash"), paths.root().join("COMPLETE")] { assert!(!gone.exists()); } } }
#[test] fn rotation_lists_older_backups() { /* backup::create into dest at t0; settings::set_backup_destination(dest); rotate; backup::create at t0 + 1 hour */
    assert_eq!(report.stale_backups.len(), 1);
    assert_eq!((report.stale_backups[0].key_generation, &report.stale_backups[0].path), (1, &dest.join("Croesus-backup-20261201T000000Z"))); }
// Added by the security review, finding F11:
#[test] fn debug_of_a_rotation_prints_no_key() { /* after rotate(s, P1): format!("{rotated:?}") is exactly "Rotated { session: <its Debug>, recovery_key: RecoveryKey(..), report: <its Debug> }",
       and holds neither the new recovery key's display form nor the hex or Debug form of the new data key */ }
#[test] fn rotation_with_the_wrong_passphrase_changes_nothing() { let failed = rotate(s, &Passphrase::new(P2), t0()).err().unwrap();
    assert!(matches!(failed.error, Error::WrongPassphrase)); assert_eq!(format!("{failed:?}"), "RotateFailed(vault.wrong_passphrase)");
    let s = failed.session.unwrap(); assert_eq!(s.key_generation(), 1); s.verify().unwrap(); }   // the session came back: a typing mistake does not lock the vault
#[test] fn rotation_is_refused_while_another_holder_swaps() { let _held = SwapLock::acquire(&paths).unwrap(); let failed = rotate(s, &Passphrase::new(P1), t0()).err().unwrap();
    assert!(matches!(failed.error, Error::InUse)); assert!(failed.session.is_some()); }
// Added by task 1.9 (note 0010): each fails when the rule it names is removed (checked).
#[test] fn a_time_with_no_rfc_3339_form_hands_the_session_back() { /* rotate at year -1: Err(Io { op: "time", .. }), the session comes back at
    key generation 1, vault.json unchanged, no <root>.rotating, the old recovery key still opens the vault */ }
#[test] fn rotation_deletes_no_staged_folder_it_did_not_make() { /* added by the security review (finding F29): a <root>.rotating holding
    "notes.txt": rotate is Err(RepairUnclear { folder: "rotating" }) and the file is kept; unlock_at gives the same error until the folder is
    removed, then opens at key generation 1 */ }
// Added by the security review (finding F18, reopened).
#[test] fn rotation_refuses_a_vault_folder_holding_other_files() { /* for "notes.txt", "vault/notes.txt" and "Receipts/notes.txt" in the root, with
    ".DS_Store" in the root and in vault/: rotate with P1, then with P2 on the session handed back, is Err(FolderHoldsOtherFiles) each time and
    every file under the temporary folder is unchanged; the session is at key generation 1 and verifies; the old recovery key still opens the
    vault; once the file (or the folder "Receipts") is moved out of the root, rotate succeeds at key generation 2 and the file is intact */ }
#[cfg(debug_assertions)] #[test] fn a_folder_holding_other_files_is_never_left_half_rotated() { /* "notes.txt" in the root; for each of the
    seven points of rotation_interrupted_at_each_point_leaves_one_working_vault, armed: rotate is Err(FolderHoldsOtherFiles) with the session
    handed back; unlock_at gives key generation 1; "notes.txt" is in the root; no <root>.rotating, <root>.old, <root>.trash or R/COMPLETE; the
    old recovery key opens the vault (before: vault.repair_unclear folder=old after swap.old_renamed and swap.new_renamed, folder=trash after
    swap.committed, and the file not in the root) */ }
#[test] fn rotation_keeps_the_rest_and_logs_it() { /* a <root>.rotating holding croesus.db and vault/<32 zeros>.age, as a rotation cut short leaves
    it (a file "stray" before finding F29); a third document whose row is deleted; rotate at
    t0 + 1 hour: no vault/<32 zeros>.age in the root, no <root>.rotating, unlock_at is Err(InUse); format, vault id, kind, created_at, passphrase_set_at,
    the hashing settings and the database section of vault.json unchanged; both salts, both wrap ciphertexts and header_check changed;
    key_generation 2; another document key; one secrets row; one log row "vault.keys_rotated" and still one "vault.created";
    user_version is db::MIGRATIONS.len(); vault/ holds two files; document 2 reads back; the next put is DocumentId(4) */ }
#[test] fn stale_backups_are_this_vaults_older_ones() { /* backups of this vault at t0 in the destination and in <root>.snapshots, another
    vault's in the destination, and a copy of this vault's whose manifest and header claim key generation 5: exactly the two first are
    listed, at key generation 1 and time t0 */ }
// Added by the security review (findings F15 and F28).
#[test] fn every_older_copy_of_this_vault_is_listed() { /* a backup in the destination at t0; a copy of the root (without vault.lock) as
    <root>.snapshots/Croesus-replaced-20261201T000001Z, with "<32 zeros>.age.partial" in its vault/ and ".DS_Store" in both folders; copy_whole at t0 + 2 s; a backup at t0 + 3 s renamed to ….partial; a second set-aside
    folder at t0 + 4 s holding "notes.txt": all five are listed in that order with kinds Backup, SetAside, WholeCopy, Unfinished, SetAside, at
    key generation 1; delete refuses the one with notes ("extra_file") and removes the other four */ }
#[test] fn a_vault_without_its_document_key_is_not_rotated() { /* the secrets row deleted: Err(Database { code: db::INTEGRITY }),
    no session; unlock_at gives key generation 1, the old recovery key still opens it, no <root>.rotating */ }
// db.rs
#[cfg(unix)] #[test] fn export_rekeyed_gives_a_copy_under_the_new_key_only() { /* up-to-date database with settings row ("note", marker);
    export_rekeyed under key(9): nothing stays attached (database_list has one row); the copy has no "SQLite format 3" and no marker, is private,
    is Err(HeaderDatabaseMismatch) under key(7), opens under key(9) with user_version n and the row; a path that is not text: Err(Io { op: "path" })
    and no file */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core vault::rotate` does not compile: `cannot find function `rotate` in this scope` (E0425), and `cannot find struct, variant or union type `Rotated` in this scope` (E0422), which the tests use as a pattern.
- [x] **Step 3: Implement the Produces list** following the ordered list above. Documents are handled one at a time in memory.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core vault::rotate`
- [x] **Step 5: Commit** — `git add crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add key rotation built in a sibling folder and swapped in"`

### Task 1.10: Command-line tool
**Files:**
- Create: `crates/cli/src/vault_cmd.rs`, `crates/cli/tests/common/mod.rs`, `crates/cli/tests/vault_cli.rs`, `crates/core/src/vault/process.rs`
- Modify: `crates/cli/src/main.rs`, `crates/cli/tests/version.rs`, `Cargo.toml` and `crates/cli/Cargo.toml` (`clap`, `rpassword`, `zeroize`, `time`; `tempfile` as a dev-dependency), `Cargo.lock`, `crates/core/src/vault/mod.rs` (`mod process; pub use process::{core_dump_limit, harden_process};`), `docs/decisions/0010-vault-format-and-behaviour.md`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/plan.md` (tick 1.10)
- Test: `crates/cli/tests/vault_cli.rs`, `crates/cli/tests/version.rs`; since the review of tasks 1.10 to 1.11b also a unit test in `crates/cli/src/vault_cmd.rs`

**Interfaces:**
- Consumes: the whole public vault interface; `vault::calibrate` (1.2); `Passphrase::generate` (1.1b); `backup::describe_backup` (1.8a); `RestoreReport::needs_recover` (1.8b, since the review of tasks 1.1b to 1.9); `rotate::RotateFailed` (1.9).
- Produces (stage 2 builds on `Common`, `CliError`, `open_vault` and the test helper):
```rust
// crates/core/src/vault/process.rs — each function carries #[allow(unsafe_code)] and a SAFETY line (the struct is a local, fully initialised value)
pub fn harden_process() -> Result<()>;     // Unix: libc::setrlimit(RLIMIT_CORE, &rlimit { rlim_cur: 0, rlim_max: 0 }); failure -> Error::Io { op: "setrlimit", kind }; elsewhere Ok(())
pub fn core_dump_limit() -> Option<u64>;   // Unix: the soft limit from libc::getrlimit(RLIMIT_CORE); None elsewhere or when the call fails
// crates/cli/src/vault_cmd.rs
#[derive(clap::Args)] pub struct Common { #[arg(long)] pub dir: PathBuf, #[arg(long)] pub passphrase_stdin: bool }
#[derive(clap::Subcommand)] pub enum VaultCommand { /* one variant per command below; each but SelfCheck has #[command(flatten)] common: Common and its own flags */ }
pub enum CliError { PassphraseStdinRealVault, RecoveryKeyNeedsTerminal, NotAvailableForRealVault, PassphrasesDiffer, InputEnded, NoTerminal, Core(croesus_core::error::Error) }
impl std::fmt::Display for CliError { /* the code alone: "cli.passphrase_stdin_real_vault", "cli.recovery_key_needs_terminal", "cli.not_available_for_real_vault",
    "cli.passphrases_differ", "cli.input_ended", "cli.no_terminal"; Core(e) prints e's Display */ }
pub struct Input { /* where secrets come from: lines of standard input, or the terminal */ }  impl Input { pub fn new(passphrase_stdin: bool) -> Self; }
pub fn open_vault(common: &Common, input: &mut Input) -> std::result::Result<VaultSession, CliError>;   // peek, the real-vault rules, read the passphrase, unlock
pub fn run(command: VaultCommand) -> std::result::Result<(), CliError>;
// crates/cli/tests/common/mod.rs — `mod common;` in vault_cli.rs and vault_leak.rs; the file starts with #![allow(dead_code)]
pub const P1: &str = "invented fixture passphrase only";  pub const P2: &str = "second invented passphrase here";
pub struct Run { pub code: i32, pub out: String, pub err: String }   // code is -1 when a signal ended the process
impl Run { pub fn ok(&self) -> bool { self.code == 0 } }
pub fn run(args: &[&str], stdin_lines: &[&str]) -> Run;   // run_with(|_| {}, args, stdin_lines)
pub fn run_with(setup: impl FnOnce(&mut std::process::Command), args: &[&str], stdin_lines: &[&str]) -> Run;
// run_with: Command::new(env!("CARGO_BIN_EXE_croesus")) with all three streams piped; `setup` may change it; writes each line and "\n" to standard input, then closes it
```
The commands. Secrets are never taken as arguments.
```text
croesus vault create            --dir <folder> [--invented] [--generate] [--passphrase-stdin]
croesus vault verify            --dir <folder> [--passphrase-stdin]
croesus vault change-passphrase --dir <folder> [--generate] [--passphrase-stdin]
croesus vault recover           --dir <folder> [--generate] [--passphrase-stdin]
croesus vault test-recovery     --dir <folder> [--passphrase-stdin]
croesus vault rotate            --dir <folder> [--passphrase-stdin]
croesus vault backup            --dir <folder> --to <folder> [--passphrase-stdin]
croesus vault restore           --dir <folder> --from <backup folder> [--recovery-key [--generate]] [--passphrase-stdin]
croesus vault self-check        --limits | --panic        (debug builds only: the variant carries #[cfg(debug_assertions)])

secrets, in this order: the present passphrase or the recovery key, then the new passphrase (not with --generate; restore asks for one only with --recovery-key)
  without --passphrase-stdin:
    a passphrase   rpassword::prompt_password, kept in zeroize::Zeroizing: "Passphrase: "  "New passphrase: "  "New passphrase again: ";  no terminal -> "cli.no_terminal"
    a recovery key the text "Recovery key: " on standard error, then one visible line from standard input
  with --passphrase-stdin: one secret per line of standard input, no "again" line; the line end is removed, nothing else; no prompt text is printed anywhere
  standard input ends before a line that is needed -> "cli.input_ended"
standard output, one item per line:
  create            "vault created" / "passphrase: <six words>" (only with --generate) / "recovery key: <77 characters>"
  verify            "vault ok" / "documents: <n>" / "key generation: <n>" / "header: previous copy used" (only when it was)
  change-passphrase "passphrase changed" / "passphrase: <six words>" (only with --generate) / EARLIER_COPIES_WARNING
  recover           "vault recovered" / "passphrase: <six words>" (only with --generate) / "recovery key: <77 characters>" / RECOVERY_WARNING (security review, findings F1 and F35)
  test-recovery     "recovery key ok"
  rotate            "keys rotated" / "key generation: <n>" / "recovery key: <77 characters>" / "delete old backup: <path>" per stale backup
  backup            "backup written: <path>"
  restore           "vault restored" / "previous vault backed up: <path>" or "previous vault set aside: <path>";
                    with --recovery-key then, as recover: "vault recovered" / "passphrase: <six words>" (only with --generate) / "recovery key: <77 characters>" / RECOVERY_WARNING;
                    if that recovery fails: "recovery not finished: … run croesus vault recover", then the error (finding F23)
  self-check        --limits: the core-file limit as a number, or "none";  --panic: panics with the message "self-check CANARY-7QX2M9KA"
exit status: 0 on success; 1 with "error: <the CliError's Display>" on standard error; 2 for arguments clap refuses, with clap's own text on standard error (since the security review, findings F10 and F34: help as clap writes it; any other error as the fixed line "error: cli.usage kind=<clap's ErrorKind>", the usage clap makes from the definitions and "For more information, try '--help'.", never anything typed)
rules checked in this order before any secret is read or anything is changed (kind comes from vault::peek; for restore from backup::describe_backup,
  and the rules are checked again for the vault at --dir when vault::peek reads one there: the same secret opens both; every command but create
  checks them once more for the vault in <dir>.old when vault::peek reads one there: a swap cut short leaves the vault it was replacing there,
  and the core's repair moves it back before an unlock or a restore tries the secret, added by the review of tasks 1.10 to 1.11b; when the root
  holds no vault but <dir>.old does, the rules for that vault alone decide and the command goes on, so that its unlock finishes the repair, added by
  the security review, findings F13 and F20):
  1 --passphrase-stdin with a vault that is not invented, or create --passphrase-stdin without --invented    -> "cli.passphrase_stdin_real_vault"
  2 create (not --invented), recover, rotate or restore --recovery-key on a real vault while standard output is not a terminal,
    or recover or restore --recovery-key on a real vault while standard input is not a terminal              -> "cli.recovery_key_needs_terminal"
  3 change-passphrase or test-recovery on a real vault                                                       -> "cli.not_available_for_real_vault"
  4 in a debug build, any other command on a real vault, so that a debug build asks for no secret of a real vault
    (added by the security review, finding F22; last, so that rules 1 to 3 answer as in a release build)     -> "vault.real_vault_in_dev_build"
  and, after both have been read: the two new passphrases differ                                             -> "cli.passphrases_differ"
restore --recovery-key reads every secret, and checks the new passphrase with Passphrase::check_strength, before it restores anything
```
- [x] **Step 1: Write the failing test.** Add this task's dependencies to the manifests and write `common/mod.rs` in full now (the tests need both). In `vault_cli.rs`, `d`, `d2` and `b` are paths in a new temporary folder; "the real header" is an invented vault (or backup) whose `vault.json` has `"kind"` edited to `"real"`. In `version.rs` replace the last assertion of `unknown_argument_exits_2_with_usage_on_stderr` by the two lines shown, and the last assertion of `argument_that_is_not_text_exits_2_without_echoing_it` (stage 0) by the one shown: `clap` would echo such an argument with its bytes replaced, so `main` keeps stage 0's check in front of `clap` (step 3).
```rust
// crates/cli/tests/vault_cli.rs
mod common; use common::{run, run_with, P1, P2};
#[test] fn create_verify_round_trip() { let c = run(&["vault", "create", "--invented", "--passphrase-stdin", "--dir", d], &[P1]);
    assert!(c.ok()); assert!(c.err.is_empty()); assert_eq!(c.out.lines().next(), Some("vault created"));
    let key = c.out.lines().find_map(|l| l.strip_prefix("recovery key: ")).unwrap(); assert_eq!(key.len(), 77);
    let v = run(&["vault", "verify", "--passphrase-stdin", "--dir", d], &[P1]); assert_eq!(v.out, "vault ok\ndocuments: 0\nkey generation: 1\n");
    assert!(run(&["vault", "test-recovery", "--passphrase-stdin", "--dir", d], &[key]).out.starts_with("recovery key ok"));
    let w = run(&["vault", "verify", "--passphrase-stdin", "--dir", d], &[P2]); assert_eq!((w.code, w.err.trim()), (1, "error: vault.wrong_passphrase")); }
#[test] fn generated_passphrase_is_printed_and_unlocks() { /* create --invented --generate --passphrase-stdin with no input lines: the "passphrase: " line has six words
       and verify accepts it */ }
#[test] fn stdin_passphrase_is_refused_for_a_real_vault() {
    assert_eq!(run(&["vault", "create", "--passphrase-stdin", "--dir", d], &[P1]).err.trim(), "error: cli.passphrase_stdin_real_vault"); assert!(!Path::new(d).exists());
    /* with the real header: verify, rotate, backup, recover and restore --from it, each with --passphrase-stdin, give the same error, and so
       does restore --dir <the real vault> --from <a backup made of it before its header was edited, still invented> (added in task 1.10) */ }
#[test] fn real_vault_limits() { assert_eq!(run(&["vault", "create", "--dir", d], &[]).err.trim(), "error: cli.recovery_key_needs_terminal");   // standard output is a pipe here
    /* with the real header and no --passphrase-stdin: change-passphrase and test-recovery give "error: cli.not_available_for_real_vault"; recover and rotate give
       "error: cli.recovery_key_needs_terminal"; restore --recovery-key --dir d2 --from <a backup with the real header> gives that error too, and d2 does not
       exist afterwards. Standard output is a pipe in every run, so rule 2 refuses whatever standard input is: its half about standard input is pinned by the
       unit test in vault_cmd.rs below (corrected by the review of tasks 1.10 to 1.11b, which added rotate) */ }
// Added by the review of tasks 1.10 to 1.11b: without the check a debug build is stopped only by the core (vault.real_vault_in_dev_build), and a release
// build tried the line from standard input on the real vault.
#[test] fn rules_hold_for_a_vault_left_beside_by_an_interrupted_swap() { /* each run with --passphrase-stdin and the lines [P1, P2] must give exit status 1,
       "error: cli.passphrase_stdin_real_vault" and nothing on standard output. (1) An invented vault v, a backup of it, its header made real, v renamed to
       v.old: restore --dir v --from <that backup>, with and without --recovery-key, verify --dir v and rotate --dir v (security review, F13 and F20);
       v is absent and v.old/vault.json present afterwards. (2) An invented vault x holding the file COMPLETE, and a second vault with the real header renamed
       to x.old: verify, change-passphrase, recover, test-recovery, rotate, backup --to <new folder>, restore --from <the backup of (1)> with and without
       --recovery-key; x/vault.json unchanged, x/COMPLETE and x.old/vault.json present, the backup folder absent afterwards */ }
// Added by the security review (findings F13 and F20); debug builds only, as it arms a failure point in the test process.
#[test] fn a_vault_left_in_dir_old_is_put_back_by_the_next_command() { /* verify --passphrase-stdin [P1] gives exit 0, "key generation: 1" and leaves no
       .old, .rotating or .trash: (1) after a rotation through the core with "swap.old_renamed" armed (no v, v.old, v.rotating with COMPLETE); (2) w
       renamed to w.old and an empty w made; then (3) x renamed to x.old: backup --to <new folder> exits 0, and y renamed to y.old: rotate exits 0,
       each leaving the root holding vault.json and no .old */ }
#[test] fn change_passphrase_prints_the_warning() { /* lines [P1, P2]: output holds EARLIER_COPIES_WARNING; verify with P2 is ok, with P1 fails */ }
#[test] fn recover_then_old_passphrase_fails() { /* lines [key, P2]: a new 77-character key is printed and no "passphrase: " line; verify with P1 fails;
       test-recovery with the old key gives "error: vault.wrong_recovery_key" */ }
#[test] fn recover_with_a_generated_passphrase_prints_it() { /* recover --generate --passphrase-stdin with the one line [key]: the output is "vault recovered", then
       "passphrase: <six words>", then "recovery key: <77 characters>"; verify with the printed passphrase is ok */ }
#[test] fn mistyped_recovery_key_names_the_group() { /* key with its 8th character changed: "error: vault.recovery_key_groups groups=2" */ }
#[test] fn rotate_prints_new_recovery_key_and_old_backups() { /* backup --to b; rotate: "key generation: 2", a new key, and "delete old backup: <b>/Croesus-backup-…" */ }
// Added by the security review (findings F15 and F28).
#[test] fn rotate_names_a_vault_folder_a_restore_set_aside() { /* backup through the core; change-passphrase [P1, P2]; restore --from it with
    [P1] prints "previous vault set aside: <path>"; rotate [P1] prints "delete old copy: <path>" */ }
#[test] fn rotate_after_restoring_a_first_backup_lists_it() { /* backup --to b prints "backup written: <w>"; restore --from <w> with [P1];
    rotate [P1] prints "delete old backup: <w>" (it did not: the destination was stored after the backup's copy of the database was taken) */ }
// Added by the security review (finding F18, reopened).
#[test] fn rotate_refuses_a_vault_folder_holding_other_files() { /* "notes.txt" in the vault folder; rotate with [P1] exits 1, prints exactly
    "error: vault.folder_holds_other_files" on standard error and the line "keys not rotated: … then run croesus vault rotate again" on standard
    output (it exited 0 and the file was gone); the file and vault.json are unchanged, no <dir>.rotating, .old or .trash; test-recovery with the
    old key is ok; once the file is moved out, rotate succeeds at key generation 2 */ }
// Added by the security review (findings F19 and F26).
#[cfg(unix)] #[test] fn rotate_through_a_link_is_refused() { /* a vault at <tmp>/elsewhere/target and the link <tmp>/link to it: rotate --dir <link> with [P1]
    exits 1 with "error: vault.folder_unusable reason=link" and prints nothing (it printed "error: io.failed op=remove_dir kind=NotADirectory");
    the link is still a link, the target's vault.json unchanged, and verify --dir <target> gives key generation 1 */ }
// Added by the security review (findings F25 and F30).
#[test] fn a_folder_given_as_dot_is_refused() { /* run inside the vault's folder: verify, rotate and restore --from <a backup>, each with
    --passphrase-stdin --dir . and [P1], exit 1 with "error: vault.folder_unusable reason=name" and print nothing; the names in the folder
    are unchanged (verify succeeded before and left "..swap.lock"; rotate and restore failed with io.failed op=rename kind=ResourceBusy) */ }
#[test] fn backup_then_restore_round_trip() { /* backup --to b; restore --dir d2 --from <that folder>: "vault restored"; verify --dir d2 is ok */ }
// Added by the review of tasks 1.1b to 1.9 (problem 19).
#[test] fn restore_with_the_recovery_key_recovers() { /* backup --to b; restore --dir d2 --from <that folder> --recovery-key --passphrase-stdin with the
       lines [key, P2]: the output is "vault restored", then "vault recovered", then "recovery key: <77 characters>" with a new key; verify --dir d2 with P2
       is ok and with P1 fails; test-recovery --dir d2 with the old key gives "error: vault.wrong_recovery_key". With the lines [key, "olive kettle dragon"]
       into a new d3: "error: vault.passphrase_too_weak" and d3 does not exist */ }
#[test] fn relative_dir_works() { /* every call through run_with(|c| { c.current_dir(&tmp); }, ..) with "--dir", "v": create --invented, rotate and verify succeed,
       and <tmp>/v/vault.json exists */ }
#[test] fn input_that_ends_early_is_reported() { /* verify --passphrase-stdin with no lines: exit status 1, "error: cli.input_ended", standard output empty */ }
#[test] fn second_process_gets_in_use() { /* this test holds croesus_core::vault::unlock_at(..) open and has written a file vault.json.new into the folder:
       verify gives exit status 1 and "error: vault.in_use", and vault.json.new still has its bytes */ }
#[test] fn output_never_contains_a_marker_or_a_typed_passphrase() { /* vault seeded through the core with "CANARY-7QX2M9KA" in settings and a document:
       verify, backup, rotate: neither output stream contains "CANARY" or P1 */ }
// Added in task 1.10: a backup destination typed as a relative path is stored absolute (step 3).
#[test] fn a_relative_backup_destination_is_stored_absolute() { /* backup --dir v --to b run in <tmp>; rotate --dir ../v run in <tmp>/elsewhere lists
       the backup written ("delete old backup: …", compared after fs::canonicalize) */ }
// self-check exists in debug builds only, and so do the next three tests: each also carries #[cfg(debug_assertions)].
#[cfg(unix)] #[test] fn memory_dumps_are_off() { assert_eq!(run(&["vault", "self-check", "--limits"], &[]).out, "0\n"); }   // the binary itself, after its own start-up
// Added in task 1.10: where the soft limit is already 0 (the cloud machine), the test above passes without harden_process.
#[cfg(unix)] #[test] fn memory_dumps_are_off_when_the_start_allows_them() { /* sh -c 'ulimit -c "$(ulimit -H -c)" && ulimit -c && exec "$0" vault
       self-check --limits' <the binary>: the line after the raised limit is "0" */ }
#[test] fn a_crash_prints_only_a_code_location() { let c = run(&["vault", "self-check", "--panic"], &[]); assert!(!c.ok()); assert!(c.out.is_empty());
    let line = c.err.strip_suffix('\n').unwrap(); assert!(!line.contains('\n')); assert!(!line.contains("CANARY"));
    let place = line.strip_prefix("internal error at ").unwrap(); let (file, number) = place.rsplit_once(':').unwrap();
    assert!(file.ends_with(".rs")); assert!(number.parse::<u32>().is_ok()); }
// crates/cli/src/vault_cmd.rs (added by the review of tasks 1.10 to 1.11b): the rules are decided by
// fn rules(action, kind, passphrase_stdin, terminals: Terminals { stdin: bool, stdout: bool }, dev_build: bool), which reads nothing; check_rules passes this
// process's terminals and cfg!(debug_assertions) (dev_build added by the security review, finding F22)
#[test] fn each_rule_for_a_real_vault_holds_whatever_the_terminals() { /* for each Action, a real vault without --passphrase-stdin, with the terminals
       (stdin, stdout) = (yes, yes), (yes, no), (no, yes), (no, no): Create and Rotate "ok", needs_terminal, "ok", needs_terminal; Recover and
       RestoreWithRecoveryKey "ok", then needs_terminal three times; Open and RestoreWithPassphrase "ok" four times; ChangePassphrase and TestRecovery
       not_available four times. With --passphrase-stdin every one is "cli.passphrase_stdin_real_vault"; an invented vault is "ok" either way. That is
       with dev_build false; with dev_build true each "ok" for a real vault is "vault.real_vault_in_dev_build" and the rest is the same */ }
#[cfg(debug_assertions)] #[test] fn a_debug_build_refuses_a_real_vault_before_any_secret_is_read() { /* added by the security review, finding F22:
       check_rules(Open or RestoreWithPassphrase, Real, false) is "vault.real_vault_in_dev_build" whatever the terminals; Invented is "ok" */ }
// crates/cli/tests/version.rs — unknown_argument_exits_2_with_usage_on_stderr now ends:
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.starts_with("error: unexpected argument '--frobnicate' found")); assert!(err.contains("Usage: croesus <COMMAND>"));
// crates/cli/tests/version.rs — argument_that_is_not_text_exits_2_without_echoing_it now ends:
    assert_eq!(out.stderr, b"error: invalid UTF-8 was detected in one or more arguments\n\nFor more information, try '--help'.\n");
// Changed by the security review, findings F10 and F34: both tests expect the fixed line exactly,
// "error: cli.usage kind=UnknownArgument" (and "kind=InvalidUtf8"), then "\n\nUsage: croesus <COMMAND>\n\nFor more information, try '--help'.\n"; and:
#[test] fn a_usage_error_repeats_nothing_typed() { /* croesus vault verify with a stray word, with --passphrase-stdin=<text>; croesus vault restore with a word after
       --recovery-key (a switch); a stray subcommand; an unknown flag: exit status 2, nothing on standard output, standard error starts "error: cli.usage kind=",
       holds "Usage: croesus", and holds none of the typed words */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-cli --no-fail-fast` fails: every test of `vault_cli` and the two changed tests of `version` fail, because the stage 0 binary answers any argument but `--version` with `usage: croesus --version` and exit status 2. (Without `--no-fail-fast` Cargo stops after `vault_cli` and never runs `version`.)
- [x] **Step 3: Implement `process.rs`, `vault_cmd.rs` and the new `main`.**
  1. `main`, in order: set a panic hook that prints only `internal error at <file>:<line>` (from `PanicHookInfo::location()`; never the message); `harden_process()` (a failure prints `error: io.failed op=setrlimit …` and exits with status 1 before anything else); if the arguments are exactly `--version`, answer as stage 0 does; if any argument is not text, `clap::Error::new(ErrorKind::InvalidUtf8).with_cmd(&Cli::command())`, which does not echo it (stage 0's rule; `clap` alone prints it with its bytes replaced); otherwise `Cli::try_parse()`. On a parse error call the error's `print()` and exit with its `exit_code()` (since the security review, findings F10 and F34, `print_parse_error`: `print()` only for help; any other error prints the fixed line `error: cli.usage kind=<ErrorKind>`, the usage from the error's context, or the top command's, and the pointer to `--help`, never what was typed).
  2. The parser is `#[derive(clap::Parser)] #[command(name = "croesus", disable_version_flag = true, disable_help_subcommand = true)] struct Cli { #[command(subcommand)] command: Command }` with `enum Command { #[command(subcommand)] Vault(VaultCommand) }`. `clap` turns the variant `ChangePassphrase` into `change-passphrase` and the field `passphrase_stdin` into `--passphrase-stdin` (seen with 4.6.10, with the error text the `version` test expects).
  3. `create` checks the new passphrase's strength, then uses `vault::calibrate()`. `backup` stores `--to`, made absolute with `std::path::absolute` (a relative path would name another folder to a later run started elsewhere), with `settings::set_backup_destination` before `backup::create`, so that the backup's copy of the database holds it and a vault restored from a first backup still lists that backup at rotation (changed by the security review, finding F28; it was stored after the backup succeeded). `change-passphrase` unlocks and uses `reauth`; `rotate` unlocks and passes the passphrase itself, and prints `RotateFailed.error` on failure; for `vault.folder_holds_other_files` it first prints the line `keys not rotated: the vault folder holds files that are not the vault's own; move them out of the vault folder, then run croesus vault rotate again` on standard output (added by the security review, finding F18, reopened). `restore` with a passphrase does not unlock afterwards. With `--recovery-key` the report's `needs_recover` is true, and `restore` goes on to `vault::recover` with the same key and the new passphrase read before the restore (or a generated one), so the key typed opens nothing in the vault folder afterwards (design 9.2; added by the review of tasks 1.1b to 1.9, problem 19). The backup restored and the copy of the vault kept in `<dir>.snapshots` still open with it and with the old passphrase, which `RECOVERY_WARNING` says (corrected by the security review, findings F1 and F35); an error from `recover` is printed as it is, the vault is then restored, and `croesus vault recover` finishes the change. Before that error the line `recovery not finished: …` (ending `run croesus vault recover`) says so in plain words, since the key typed still opens the restored vault (added by the security review, finding F23). `--dir` is passed on as typed; a relative folder works because the core uses `fsutil::parent_of`. A folder whose last part is not a name (`--dir .`, `--dir ..`) is refused by the core with `vault.folder_unusable reason=name` (security review, findings F25 and F30).
  4. Whether a stream is a terminal comes from `std::io::IsTerminal`, read by `check_rules` and passed to `rules`, which reads nothing itself (since the review of tasks 1.10 to 1.11b). `check_rules` passes `cfg!(debug_assertions)` as `dev_build` for rule 4 (security review, finding F22): before it, a debug build read a real vault's passphrase or recovery key, and `create` without `--invented` read a new passphrase and calibrated, before the core refused. A passphrase line and a recovery-key line are held in `zeroize::Zeroizing<String>`.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-cli`
- [x] **Step 5: Commit** — `git add Cargo.toml Cargo.lock crates/cli crates/core docs/decisions docs/plan.md docs/plans` then `git commit -m "Add croesus vault commands"`

### Task 1.11a: Leak test and the fault matrix
**Files:**
- Create: `crates/cli/tests/vault_leak.rs`, `crates/core/tests/vault_interruption.rs`
- Modify: `docs/decisions/0010-vault-format-and-behaviour.md`
- Test: the same two files

**Interfaces:**
- Consumes: the `croesus` binary and `common::{run_with, P1}` (1.10); the public vault interface; `croesus_core::vault::fault::{arm, ALL_POINTS}`.
- Produces: nothing for later code. The leak test lives beside the command-line tool because Cargo gives the path of a binary (`CARGO_BIN_EXE_croesus`) only to tests of the package that builds it.
- [x] **Step 1: Write the failing test**
```rust
// crates/cli/tests/vault_leak.rs
mod common; use common::{run_with, P1};
const MARKERS: [&str; 4] = ["CANARY-7QX2M9KA", "CANARY-K3W8ZP5T", "CANARY-R6N1YD4H", "CANARY-B9F2XJ7C"];
fn needles() -> Vec<Vec<u8>> { /* each marker, P1 and "SQLite format 3": as UTF-8, UTF-16LE and UTF-16BE */ }
fn hits(root: &Path) -> Vec<PathBuf> { /* every regular file under root, read whole, that contains any needle */ }
#[test] fn seed_child() {   // runs only as a child of the test below
    let Some(dir) = std::env::var_os("CROESUS_LEAK_SEED_DIR") else { return };
    /* unlock_at(dir, P1, T0); INSERT INTO settings VALUES ('note', MARKERS[0]); INSERT INTO log(at, code, rows) VALUES ('2026-12-01T00:00:00Z', MARKERS[1], '[1]');
       documents().put(MARKERS[2] bytes) and put(MARKERS[3] bytes); lock */ }
#[test] fn the_search_finds_a_planted_marker() { /* write MARKERS[0] as UTF-16LE into a temp file: hits(dir).len() == 1 */ }
#[test] fn no_marker_reaches_disk_in_plain_form() {
    /* three fresh temp folders: work, tmp, home. Every child below gets env_clear() and TMPDIR=tmp, HOME=home (through run_with's `setup`), passphrases on standard input:
       1 croesus vault create --invented --passphrase-stdin --dir work/v
       2 this test executable with ["--exact", "seed_child", "--nocapture", "--test-threads=1"] and CROESUS_LEAK_SEED_DIR=work/v
       3 croesus vault backup --dir work/v --to work/b                4 croesus vault rotate --dir work/v
       5 croesus vault restore --dir work/v --from work/b/<the folder from 3>      6 croesus vault verify --dir work/v   (prints "documents: 2") */
    assert!(every_child_succeeded); for root in [&work, &tmp, &home] { assert_eq!(hits(root), Vec::<PathBuf>::new()); }
    /* and the data is really there: unlock work/v in this process: settings 'note' == MARKERS[0], one log row with code MARKERS[1], both documents read back */ }
// crates/core/tests/vault_interruption.rs
#![cfg(debug_assertions)]
#[test] fn every_fault_point_leaves_a_vault_that_opens() { for point in fault::ALL_POINTS {
        /* fresh invented vault with one settings row and two documents, and one backup of it, all at T0. Run the operation that owns the point
           at T0 + 1 minute (at T0 backup::create would meet the set-up's backup folder and stop at backup.already_exists before any backup.* point):
           header.* -> change_passphrase(P2); create.* -> create_at on a second root; document.* -> put; backup.* -> backup::create; restore.* -> backup::restore;
           rotate.* -> rotate::rotate (its error is RotateFailed.error); swap.* -> once under each of create_at, backup::restore and rotate::rotate;
           migrate.* -> `continue`: an upgrade needs a longer list of files than this test can pass (unlock_with is private to the crate), so its vault-level
           test is 1.8b interrupted_upgrade_opens_in_the_old_state.
           A point with no arm here must panic!("no scenario for {point}"). The armed call must be Err with code "test.injected_fault". */
        /* afterwards, with no fault armed: the vault opens with P1 or P2; verify() is Ok; the settings row and both documents are intact (create scenarios:
           the second root is absent or holds a vault that opens with P1); nothing named *.rotating, *.old, *.trash, COMPLETE, vault.json.new or *.partial
           is left beside or inside the root */ }
    assert_eq!(fault::ALL_POINTS.len(), 17); }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-cli --test vault_leak && cargo test -p croesus-core --test vault_interruption`: before the files exist Cargo reports `no test target named`; once written, they must pass without changes to the vault code. If one fails, the vault code is wrong: fix it in the task that owns it, with a dated line in note `0010`.
- [x] **Step 3: Implement the helpers** (`needles`, `hits`, the scenario table). No new vault code.
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-cli --test vault_leak && cargo test -p croesus-core --test vault_interruption`, then plant a failure once to prove the leak test bites: make step 2 of the test also write `MARKERS[0]` to `tmp/note.txt`, see `no_marker_reaches_disk_in_plain_form` fail naming that file, and remove the line.
- [x] **Step 5: Commit** — `git add crates/cli/tests crates/core/tests docs/decisions docs/plans` then `git commit -m "Add marker search over a full vault cycle and the fault matrix"`

### Task 1.11b: Cross-machine fixture, pinned versions, source check, Mac workflow
**Files:**
- Create: `crates/fixturegen/src/vault_fixture.rs`, `crates/fixturegen/tests/vault_fixture.rs`, `crates/core/tests/vault_fixture.rs`, `crates/core/tests/vault_versions.rs`, `fixtures/vault-v1/` (`vault.json`, `croesus.db`, `vault/*.age`), `fixtures/vault-v1.recovery-key.txt`, `docs/decisions/0012-vault-fixture.md`
- Modify: `main.rs`, `manifest.rs`, `tree.rs` and `readme.md` under `crates/fixturegen/src/`, `crates/fixturegen/tests/determinism.rs` (the usage line), `crates/fixturegen/Cargo.toml` (`croesus-core`, `time`; `tempfile` as a dev-dependency), `Cargo.lock`, `justfile`, `fixtures/manifest.json` and `fixtures/README.md` (regenerated), `.github/workflows/mac-build.yml`, `docs/decisions/0011-stage-1-dependencies.md`, `docs/progress.md`, `docs/plan.md` (tick 1.11; section 5.2 gains `just db-source-check`)
- Test: the three new test files; a unit test in `tree.rs`; `just fixtures-check`; `just db-source-check`

**Interfaces:**
- Consumes: `vault::{create_at, unlock_at, test_recovery_key}`, `DocumentStore::put`, `RecoveryKey::to_display` (the core's public interface); `croesus vault verify` (1.10); stage 0's `manifest::{sha256_hex, render}`, `tree::{generate, write_tree}` and the `fixtures`, `fixtures-check` recipes.
- Produces:
```rust
// crates/fixturegen/src/vault_fixture.rs
pub const PASSPHRASE: &str = "invented fixture passphrase only";
pub fn make(out: &Path) -> Result<(), String>;   // Err is one line for standard error (exit status 1): "<out> already exists", or the core error's code
// crates/fixturegen/src/manifest.rs
pub struct Entry { pub path: String, pub sha256: String, pub source: &'static str }
pub fn render_entries(entries: &[Entry]) -> String;   // sorts by the bytes of `path`; the line form is stage 0's; render(files) now calls it with source "generator"
// crates/fixturegen/src/tree.rs
pub const KEPT: [&str; 2] = ["vault-v1", "vault-v1.recovery-key.txt"];
pub const VAULT_FIXTURE_MADE_ON: &str = "<the date the fixture was made, as YYYY-MM-DD>";
pub fn kept_entries(out: &Path) -> std::io::Result<Vec<Entry>>;   // every regular file at or under a KEPT path in `out`: path below `out` with "/", hash of the bytes on disk, source "vault-fixture"
```
The mechanism (a vault cannot be made twice with the same bytes: its keys, salts and nonces are random):
1. `croesus-fixturegen vault-fixture --out <folder>` calls `make`. `main` still reads its arguments by hand: exactly `["--out", <folder>]` or `["vault-fixture", "--out", <folder>]`; anything else prints `usage: croesus-fixturegen [vault-fixture] --out <folder>` to standard error, exit 2.
2. `make`, in order: `<out>` or `<out>.recovery-key.txt` exists → `Err`; `create_at` with `PASSPHRASE`, `VaultKind::Invented`, `KdfParams::FLOOR` and `OffsetDateTime::from_unix_timestamp(1_796_083_200)` (T0, also used below); `INSERT INTO settings VALUES ('fixture_note', 'CANARY-V1FXT001')` through `conn()`; `put(b"CANARY-V1DOC001 invented receipt one")` then `put(b"CANARY-V1DOC002 invented receipt two")`; `lock()`; remove `<out>/vault.lock` and `<out>.swap.lock`; write the recovery key's display form and a newline to `<out>.recovery-key.txt`.
3. `write_tree(out)` writes every generated file as before and then `manifest.json` from the generated files plus `kept_entries(out)`. It never writes, changes or deletes anything at a `KEPT` path. So `just fixtures` keeps the committed vault and lists it by the hash of the bytes on disk.
4. The generated `README.md` changes in two places.
   - Its first point becomes: "- `croesus-fixturegen` writes every file here from a fixed seed (`just fixtures`), except the vault in the last point. Do not edit a file by hand: `just fixtures-check` regenerates the folder and fails on any difference."
   - A new last point reads: "- `vault-v1/` and `vault-v1.recovery-key.txt` are an invented vault in format 1, made once on Linux on " + `VAULT_FIXTURE_MADE_ON` + " with `croesus-fixturegen vault-fixture`. Its passphrase is `invented fixture passphrase only`. A vault cannot be made twice with the same bytes, so it is never regenerated: `manifest.json` lists its files by the hash of the bytes on disk, and `crates/core/tests/vault_fixture.rs` proves that it opens."
5. The `fixtures-check` recipe in the `justfile` becomes the one below. A changed, added or removed vault file then shows as a difference in `manifest.json`.
```just
fixtures-check:
    #!/usr/bin/env bash
    set -euo pipefail
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    if [ -e fixtures/vault-v1 ]; then cp -R fixtures/vault-v1 fixtures/vault-v1.recovery-key.txt "$tmp"/; fi
    cargo run --locked --quiet --package croesus-fixturegen -- --out "$tmp"
    diff -r "$tmp" fixtures

# Rebuild the bundled database source from the upstream tag and compare it with the locked crate's copy. Needs the network; not part of `just ci`.
db-source-check:
    #!/usr/bin/env bash
    set -euo pipefail
    want=355d4db92d3404e71faa8088d071a71d767807f4
    crate="$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/sqlcipher-src-420.0.0+* | head -n 1)"
    (cd "$crate/sqlcipher" && sha256sum -c --quiet SHA256SUMS)
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    git -C "$tmp" init -q
    git -C "$tmp" fetch -q --depth 1 https://github.com/sqlcipher/sqlcipher.git refs/tags/v4.20.0:refs/tags/v4.20.0
    test "$(git -C "$tmp" rev-parse 'v4.20.0^{commit}')" = "$want"
    mkdir "$tmp/src"
    git -C "$tmp" archive "$want" | tar -x -C "$tmp/src"
    (cd "$tmp/src" && ./configure > configure.log && make sqlite3.c > make.log)
    cmp "$tmp/src/sqlite3.c" "$crate/sqlcipher/sqlcipher.c"
    cmp "$tmp/src/sqlite3.h" "$crate/sqlcipher/sqlite3.h"
    cmp "$tmp/src/sqlite3ext.h" "$crate/sqlcipher/sqlite3ext.h"
    echo "db-source-check: identical to upstream v4.20.0; sqlcipher.c sha256 $(sha256sum "$crate/sqlcipher/sqlcipher.c" | cut -d' ' -f1)"
```
- [x] **Step 1: Write the failing test**
```rust
// crates/core/tests/vault_fixture.rs — the committed folder is never opened in place: copy_of(dir) copies it to <a new temporary folder>/vault-v1 and returns
// the temporary folder (deleted when dropped) and that path (unlocking writes a lock file inside the folder and one beside it); t0() is 2026-12-01T00:00:00Z
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vault-v1");
#[test] fn linux_made_vault_v1_opens_here() { let (_tmp, root) = copy_of(FIXTURE);
    let s = unlock_at(&VaultPaths::new(&root), &Passphrase::new("invented fixture passphrase only"), t0()).unwrap();
    assert_eq!((s.kind(), s.key_generation()), (VaultKind::Invented, 1));
    assert_eq!(s.conn().query_row("SELECT value FROM settings WHERE key = 'fixture_note'", [], |r| r.get::<_, String>(0)).unwrap(), "CANARY-V1FXT001");
    assert_eq!(s.documents().get(DocumentId(1)).unwrap().as_slice(), b"CANARY-V1DOC001 invented receipt one");
    assert_eq!(s.documents().get(DocumentId(2)).unwrap().as_slice(), b"CANARY-V1DOC002 invented receipt two"); assert_eq!(s.verify().unwrap().documents, 2); }
#[test] fn fixture_recovery_key_is_accepted() { let key = RecoveryKey::parse(include_str!("../../../fixtures/vault-v1.recovery-key.txt")).unwrap();
    let (_tmp, root) = copy_of(FIXTURE); test_recovery_key(&VaultPaths::new(&root), &key).unwrap(); }
#[test] fn fixture_header_is_format_1_at_the_floor() { /* vault.json parsed as JSON: format 1, kind "invented", kdf memory_kib 65536, passes 3, lanes 4,
       created_at "2026-12-01T00:00:00Z" */ }
// crates/core/tests/vault_versions.rs
#[test] fn database_versions_are_pinned() {   // a failure here means rusqlite or its bundled source changed: stop, run `just db-source-check`, write a decision note, then update these values
    let text = |sql: &str| s.conn().query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();   /* s: a new invented vault */
    assert!(text("PRAGMA cipher_version").starts_with("4.20.0")); assert_eq!(text("SELECT sqlite_version()"), "3.54.1");
    assert_eq!(text("PRAGMA cipher_provider"), if cfg!(target_os = "macos") { "commoncrypto" } else { "openssl" });
    println!("cipher_provider_version: {}", text("PRAGMA cipher_provider_version")); }
#[test] fn number_of_upgrade_files_is_pinned() {   // the one test that pins PRAGMA user_version: a stage that adds an upgrade file raises the number here
    /* new invented vault */ assert_eq!(s.conn().query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1); }
// crates/fixturegen/src/tree.rs
#[test] fn kept_vault_files_are_listed_and_left_alone() {
    /* a new temporary folder `out` holding vault-v1/vault.json = "abc", vault-v1/vault/x.age = "" and vault-v1.recovery-key.txt = "abc" */ write_tree(&out).unwrap();
    let manifest = std::fs::read_to_string(out.join("manifest.json")).unwrap();
    let paths: Vec<&str> = manifest.lines().filter_map(|l| l.strip_prefix("    {\"path\": \"")).map(|l| l.split('"').next().unwrap()).collect();
    assert_eq!(paths, ["README.md", "names/sample.txt", "vault-v1.recovery-key.txt", "vault-v1/vault.json", "vault-v1/vault/x.age"]);
    assert!(manifest.contains("    {\"path\": \"vault-v1/vault.json\", \"sha256\": \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\", \"source\": \"vault-fixture\"},\n"));
    assert!(manifest.contains("    {\"path\": \"vault-v1/vault/x.age\", \"sha256\": \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\", \"source\": \"vault-fixture\"}\n"));
    assert_eq!(std::fs::read(out.join("vault-v1/vault.json")).unwrap(), b"abc");
    /* a second write_tree leaves manifest.json byte for byte the same; in a folder with no KEPT path the manifest lists the two generated files only */ }
// crates/fixturegen/tests/vault_fixture.rs
#[test] fn the_subcommand_makes_a_vault_that_opens() { /* run the binary with ["vault-fixture", "--out", <tmp>/v]: exit status 0. Then: <tmp>/v.recovery-key.txt is 78 bytes
       and RecoveryKey::parse accepts it; neither <tmp>/v/vault.lock nor <tmp>/v.swap.lock exists; unlock_at(<tmp>/v, PASSPHRASE, T0) is Ok and verify() counts
       2 documents; peek gives kind Invented and created_at T0. A second run on the same folder exits 1 and changes no file */ }
#[test] fn usage_names_the_subcommand() { /* ["vault-fixture"] alone: exit status 2 and standard error "usage: croesus-fixturegen [vault-fixture] --out <folder>\n" */ }
```
- [x] **Step 2: Run it and see it fail** — `cargo test -p croesus-core --test vault_fixture` does not compile: `couldn't read …/fixtures/vault-v1.recovery-key.txt` (from `include_str!`). `cargo test -p croesus-fixturegen --no-fail-fast` (with the three dependencies added to its manifest; without the flag Cargo stops after the unit tests fail) fails: `kept_vault_files_are_listed_and_left_alone` at its first assertion, because the manifest lists two paths, and both tests of `tests/vault_fixture.rs`, because the stage 0 binary prints its old usage line and exits with status 2. `just db-source-check` prints `error: Justfile does not contain recipe `db-source-check``.
- [x] **Step 3: Implement, in this order**
  1. The Produces list, mechanism points 1 to 4 and both recipes. This task adds the target `db-source-check`: add the row "`just db-source-check` | Rebuilds the bundled database source from its upstream tag and compares it with the locked crate's copy (needs the network; not part of `just ci`)" to `docs/plan.md` section 5.2. Three stage 0 tests pin what this changes: `argument_that_is_not_text_exits_2_without_echoing_it` and `empty_out_folder_exits_2_and_writes_nothing` in `crates/fixturegen/tests/determinism.rs` now expect the new usage line, and `readme_ends_with_exactly_one_line_feed` in `tree.rs` the README's new last point (it ends `proves that it opens.`).
  2. Make the fixture once, on Linux: `cargo run --locked --quiet --package croesus-fixturegen -- vault-fixture --out fixtures/vault-v1`; set `VAULT_FIXTURE_MADE_ON`; then `just fixtures`. Git does not keep the files' private modes; unlocking does not depend on them.
  3. Write `docs/decisions/0012-vault-fixture.md` from the decisions tagged `[0012, 1.11b]`.
  4. The database source (design 9.8). The source is the crate `sqlcipher-src` (`libsqlite3-sys` 0.40.0 requires exactly `=420.0.0`), not a folder inside `libsqlite3-sys`. Read `upgrade.sh` in the crate's own repository, `https://github.com/LucaCappelletti94/sqlcipher-src` at commit `617c0cc9673cadddd1beefda6db47aa732d5a7ab`, to see how its authors make `sqlcipher.c`; do not run it.
     `just db-source-check` does the comparison with github.com and the crate registry only; it needs `git`, `tar`, `make` and a C compiler (on Ubuntu the package `build-essential`). Ran on 2026-12-11 on the cloud machine: identical, in 13 seconds; `configure` prints two lines about Tcl that do not matter.
     Record in note `0011` the crate's version and checksum line from `Cargo.lock` (`420.0.0+sqlcipher-4.20.0-sqlite-3.54.1-libtomcrypt-1.18.2`, `fd6b5280ed2593d07b2816ec531821c15c306903bcca224716f1fbcc2bbfedfe`) and one of three results:
     - Identical: the line the target printed (`sqlcipher.c` is `8cd2347d18886fee4651153fabeeeffb7cec008700987dab1c00261febc4220f`; all 430 files match the crate's own list).
     - Different: the two file sizes and the number of differing bytes (`cmp -l … | wc -l`). Then stop and tell the owner in plain words; do not start task 1.12.
     - Could not be run: the command that failed and its message. Task 1.12 then carries it as an open finding of high severity, and the stage is not closed until the owner has decided.
  5. The Mac workflow. In `.github/workflows/mac-build.yml` add the two steps below to the job `build`, after its existing `Test` step (that step now also opens `fixtures/vault-v1` on the Mac and runs the marker search; do not add a second test step), and add the second job. `upload-artifact` keeps the pin already in the file. `download-artifact` is new: confirm its hash with `git ls-remote https://github.com/actions/download-artifact refs/tags/v8.0.2` (seen: `9000827ccba6bdab643e8b6fd33ac0654aef8333`, released 2026-10-07) and record it in note `0012`.
```yaml
      - name: Make a vault on this Mac
        run: cargo run --locked --quiet --package croesus-fixturegen -- vault-fixture --out "$RUNNER_TEMP/mac-vault"
      - name: Keep the Mac-made vault
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with: { name: mac-vault, path: "${{ runner.temp }}/mac-vault", if-no-files-found: error, retention-days: 7 }

  linux-opens-mac-vault:
    needs: build
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with: { persist-credentials: false }
      - name: Install the Rust toolchain named in rust-toolchain.toml
        run: |
          rustup toolchain install \
            || rustup toolchain install "$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)" --profile minimal --component rustfmt,clippy
      - name: Install pnpm
        run: npm install --global pnpm@10.28.0
      - name: Prepare the machine
        run: bash scripts/setup-linux.sh
      - name: Install locked dependencies
        run: just setup
      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with: { name: mac-vault, path: mac-vault }
      - name: Open the Mac-made vault on Linux
        run: printf '%s\n' 'invented fixture passphrase only' | cargo run --locked --quiet --package croesus-cli -- vault verify --dir mac-vault --passphrase-stdin
```
     The toolchain step is the one in `ci.yml`: `scripts/setup-linux.sh` does not install Rust (note 0012). The workflow file already limits permissions to `contents: read`. An artifact does not keep file modes; `verify` does not need them. Starting the workflow is Step 4, on the Mac (moved there by the review of tasks 1.10 to 1.11b).
- [x] **Step 4: Run it and see it pass** — `cargo test -p croesus-core --test vault_fixture && cargo test -p croesus-core --test vault_versions -- --nocapture && cargo test -p croesus-fixturegen`, then `just fixtures-check`, `just db-source-check` and `just ci`. Record in note `0011` the provider name and version printed on Linux.
- [ ] **Step 4, on the Mac** (after the push; split from Step 4 on 2026-12-16, note 0010): start the workflow the way task 0.8 did (`docs/progress.md` records how). If that needs the owner, ask once: "On github.com open this repository, choose Actions, then the Mac build, then Run workflow. Tell me when both jobs show a green tick, or the name of the step with a red cross." Both workflow jobs pass; record the run in `docs/progress.md`, and in note `0011` the provider name and version printed on the Mac. If the Mac reports another provider name than `commoncrypto` (taken from the source, not yet run), correct the test and say so in note `0012`. Then tick 1.11 in `docs/plan.md`.
- [x] **Step 5: Commit** — `git add Cargo.lock justfile crates/fixturegen crates/core/tests fixtures .github/workflows docs/decisions docs/progress.md docs/plan.md docs/plans` then `git commit -m "Add Linux-made vault fixture, pinned database versions and cross-machine checks"`

### Task 1.12: Security review and close
**Files:**
- Create: `docs/decisions/0013-stage-1-security-review.md`
- Modify: `docs/progress.md`, `docs/plan.md` (tick 1.12), `README.md` (status line), any file a finding touches
- Test: `just ci`; for every fix, a test that fails before it

**Interfaces:**
- Consumes: the finished stage. The reviewer must not be the author: a person, or a fresh AI session given only the repository and this task.
- Produces: the review record, with one row per item below: result (pass, fail, not checked), evidence (file and line, or the command and its output), and for a fail its severity and the commit that fixed it or the reason it stays.
- [ ] **Step 1: The reviewer runs `just ci`, then checks each item against the code**
  1. The data key is 32 bytes from the operating system and is never derived from a passphrase. `git grep -nE "thread_rng|rand::rng\(|StdRng|SmallRng|ThreadRng" crates/core/src crates/cli/src` prints nothing.
  2. Argon2id never runs with library defaults (`git grep -nE "Params::default|Argon2::default" crates` prints nothing), and the floor and ceiling are checked before hashing on every path that reads a header: unlock, recover, test_recovery_key, reauth, restore, rotate.
  3. Both wraps bind format, vault id, kind, wrap type, hashing settings and salt; every wrap gets a fresh random nonce; the known answers of 1.3a pass.
  4. `header_check` is verified after every unwrap and before the database is opened, with a constant-time comparison; no field of `vault.json` can change unnoticed (1.6b `any_changed_header_field_makes_unlock_fail` covers all 30 leaves).
  5. After a passphrase change, a recovery or a recovery-key replacement, no file in the vault folder still unwraps with the old secret.
  6. The database key exists only in wiped buffers; every setting in design 9.2 is set explicitly, read back and recorded in the header (the four SQLCipher 4's format fixes are read back only: decision 15, problem 20); `Connection::open` appears only in `vault/db.rs`; no code path creates an unencrypted database.
  7. Every type that holds key material is wiped on drop (its `ZeroizeOnDrop` derived, never written by hand), has no `Clone` and prints nothing in `Debug`; after `lock` no `static`, `OnceLock` or thread-local in the vault module holds a key or passphrase. The `zeroize` features of `argon2`, `blake2`, `chacha20poly1305`, `hmac`, `poly1305` and `sha2` are on (`cargo tree -e features -i zeroize`; since the review also the test `zeroize_features_are_on` in `crates/core/tests/vault_versions.rs`), and each residue note 0010 lists as left by a library (stack copies inside `argon2`, `hmac` and `poly1305`, the normalising iterator, `zxcvbn`) is accepted or fixed.
  8. No plaintext on disk (design 9.3): list every `File::create`, `OpenOptions`, `fs::write`, `fs::copy` and `write_private_file` call in `crates/core/src` and `crates/cli/src` and show that each writes ciphertext, the header, a manifest, a lock or the marker file; `temp_store` is `MEMORY`; `tempfile` is used only in tests.
  9. Private files: after create, backup, restore and rotate on an invented vault, `find <folder> -perm /077` (GNU `find`, on Linux) prints nothing for the vault, its backups and its snapshots folder.
  10. Unsafe code: `git grep -n "allow(unsafe_code)" crates` prints exactly the three functions named under "Unsafe code", each with its `SAFETY` line; `git grep -n "allow(deprecated)" crates` prints nothing (one line in `documents.rs` until the security review, finding F4).
  11. Errors and logs carry codes, field names and row numbers only (`Error` fields; `log` rows; command-line output; the panic hook).
  12. Interruption (plan section 6, item 3): the repair table in 1.6a matches `swap.rs`; every point in `fault::ALL_POINTS` has a scenario; by hand, stop the `croesus` process abruptly (signal 9) during `rotate`, `backup` and `restore` on an invented vault three times each and confirm `croesus vault verify` passes afterwards.
  13. Typing the secret differently (section 6, item 4): by hand, try five mistyped recovery keys and both accent forms through the command-line tool.
  14. Recovery: a well-formed wrong key fails at unwrap; `recover` always sets a new passphrase and returns a new key, also after a restore with the recovery key (`needs_recover`, and `croesus vault restore --recovery-key`); `test_recovery_key` writes nothing.
  15. Rotation: afterwards nothing under the vault folder opens with the old data key, old document key or old recovery key, and older backups are listed.
  16. Backup and restore: the manifest is verified before restore changes anything; the state before a restore is always kept, also when the present vault is damaged; `delete` removes only a folder proven to be a Croesus backup of this vault; no backup is written into, or restored from, the vault folder or a folder a swap discards; a vault too damaged to sign is copied whole before an upgrade.
  17. Command-line tool (design 9.7): a real vault takes its passphrase only from the prompt and its recovery key only from a terminal, also when it is the vault a restore would replace or the one a swap cut short left in `<dir>.old`; secrets never appear in arguments; the limits on real vaults hold; nothing prints amounts, descriptions or secrets.
  18. Two programs at once: a program refused with `vault.in_use` has changed nothing inside the vault folder (read `unlock_with`, `restore` and `repair_interrupted` against the order given in 1.6a and 1.6b).
  19. Debug builds refuse real vaults before touching them; the fault hook and `self-check` compile to nothing in a release build (read `fault.rs`; `cargo build --release -p croesus-cli` succeeds and `croesus vault self-check --limits` is refused with exit status 2).
  20. Dependencies: every crate this stage added is in note `0011` with version, publication date (14 days or older when locked, or a line in `young-versions.txt` naming the advisory) and reason; `eff-wordlist` is absent from `Cargo.lock`; `deny.toml` has no `ignore` entry and one licence exception; `just audit` passes; the source check of 1.11b is recorded as identical, or is listed here as an open finding.
- [ ] **Step 2: The builder fixes each finding, or records in the review file why it stays**, each fix with a test that fails before it. The reviewer re-checks the fixed items.
- [ ] **Step 3: Close the stage.** `just ci` passes. Tick 1.12. Append to `docs/progress.md`: what was built, the review result, open findings, how long the stage took, every dependency added (those used by key-handling code called out), and what the owner must do. End that entry with a report for the owner of at most fifteen plain sentences: what the vault now does, what was tested (including on the Mac build service), what the reviewer found and what was done about it, what is still open, and that nothing can be seen yet because there is no window until stage 3.
- [ ] **Step 4: Commit** — `git add docs README.md` then `git commit -m "Record stage 1 security review and close the stage"`

## Decisions made in this plan

Each line names, in brackets, the note it goes into and the task whose commit carries it; copy it there with that day's date.

1. **[0010, 1.1a] Three notes for the stage**: vault format and behaviour (`0010`), dependencies and licences (`0011`), the fixture exception (`0012`). Reason: `docs/decisions/README.md` asks for a page each.
2. **[0010, 1.1a] Time is passed in.** Every function that needs the time takes `now`; the names in plan 5.3 and 5.4 (`create`, `unlock`, `recover`, `reauth`, `log::record`) are one-line wrappers that read the system clock and call `create_at`, `unlock_at`, `recover_at`, `reauth_at`, `record_at`. Reason: tests and the fixture need fixed times; section 5 may not be changed silently.
3. **[0010, 1.1a] The error type is created in this stage** with every variant the stage needs. `Display` is the code and field names; an `ErrorKind` prints as its Rust name; `Database` carries SQLite's extended result code, or -1, -2, -3 for "not from SQLite", "a setting differs" and "integrity check"; a failure inside the Argon2 library is `vault.kdf_failed`.
4. **[0010, 1.1a] The strength floor applies to typed passphrases only**, and is 15.0 (`zxcvbn` `guesses_log10`), the planner's choice; the owner may change it. A generated passphrase carries 77 bits by construction and is exempt; only a generated one can be read back (`reveal_generated`).
5. **[0011, 1.1a] Versions live in `[workspace.dependencies]`.** New against plan section 4: `hmac`, `serde_json`, `libc`, each chosen under the 14-day rule; every crate of the stage is listed in the note with its publication time.
6. **[0010, 1.1b] The word list is vendored and comes from the owner by hand, or from the EFF's site once the owner allows `www.eff.org` on the build machine (as on 2026-12-16)**; it is accepted only with the pinned size and SHA-256. `eff-wordlist` is not used: its licence is AGPL-3.0 and it depends on `rand` 0.8 (read in the crate's source, 2026-12-11).
7. **[0010, 1.1b] Words are chosen by rejection sampling** on 16-bit draws (values of 62,208 and above are discarded). Reason: exact uniformity with no floating point.
8. **[0010, 1.2] Test builds optimise `argon2` and `blake2`.** Reason: tests hash at the real floor; 0.13 s instead of 1.8 s per hash.
9. **[0010, 1.2] Unsafe code is allowed in exactly three functions** (`physical_memory_kib`, `harden_process`, `core_dump_limit`), each a single `libc` call with a `SAFETY` line; the workspace lint stays `deny`.
10. **[0010, 1.3a] Exact byte layouts** for the wrap associated data, the header's canonical bytes and the manifest's canonical bytes are the `lp` sequences in tasks 1.3a, 1.3b and 1.8a. Reason: no dependence on JSON formatting.
11. **[0010, 1.3b] Header fallback and retirement.** `vault.json.prev` is used only when `vault.json` is missing, unreadable or damaged; never after a wrong passphrase, and never in place of a header with a later format or out-of-range hashing settings. An unlock from the previous copy writes the header back. After a passphrase change, recovery or recovery-key replacement the previous copy is overwritten. Reason: otherwise the old passphrase would still open the vault from the kept copy.
12. **[0010, 1.3b] Failure points for tests exist only in debug builds** (`cfg(debug_assertions)`), which also never open a real vault. Reason: integration tests need them without a feature flag; release builds carry none.
13. **[0011, 1.3b] `serde_json` is locked at 1.0.157 although younger than 14 days**: a security fix (RUSTSEC-2026-0649, -0650, -0659); the older versions are refused by `just audit`.
14. **[0010, 1.4] Recovery key check character** is a GF(32) checksum over the group number and the group's four values. Reason: it catches every single wrong character, every swap of neighbours, and a group typed in the wrong place; a hash would only catch them with probability 31/32. Parsing reports every wrong group, and the padding bits must be zero. `RecoveryKey::generate` returns `Result`, because the operating system's randomness can fail and the core must not panic.
15. **[0010, 1.5a] Database files are created private before SQLite sees them**, the log level and memory wiping are set before the key, and `cipher_use_hmac` is read back, not set (since the security review, finding F9, so are `fast_kdf_iter`, `cipher_hmac_salt_mask` and `cipher_hmac_pgno`; SQLCipher 4's format fixes all four, and the header does not record them). Reason: SQLite creates files readable by others; the first two settings must already hold when the key arrives.
16. **[0011, 1.5a] One licence exception**: `sqlcipher-src` may carry `blessing` and `WTFPL` (SQLite's public-domain text; libtomcrypt files that are not compiled). The general allow list is unchanged.
17. **[0010, 1.6a] Staged swap with roll-back.** Create, restore and rotation build `<root>.rotating` and swap it in under a second lock, `<root>.swap.lock`; an interruption before the commit rename rolls back to the old folder, after it only cleanup remains. Repair runs in two passes: beside the vault under the swap lock, inside it only under the vault's own lock; a debug build reads the vault's kind before either. Reason: one mechanism, one repair table; a program that is refused has changed nothing.
18. **[0010, 1.6a] What counts as empty and as a vault.** A folder holding nothing but `vault.lock` and `.DS_Store` is empty; a folder holding `vault.json`, `vault.json.prev` or `croesus.db` holds a vault. Unlocking a folder without a vault creates nothing in or beside it.
19. **[0011, 1.6b] `age` is locked at 0.13.0, not 0.12.1**, which `just audit` refuses; with it `p521` 0.14.1, a security fix younger than 14 days. Documents stay X25519 files: `Identity::generate` is marked deprecated in favour of `age::pq`, and the one call carries `#[allow(deprecated)]` (since the security review, finding F4, nothing calls it: the core draws the key and writes its text).
20. **[0010, 1.6c] `replace_recovery_key` is added.** Reason: design 9.2 lists replacing the recovery key among the actions that need the passphrase again, and no roadmap task names it.
21. **[0010, 1.7] Document ids** come from `AUTOINCREMENT` and are reserved inside the transaction before the file is written; the document key is read from the database per operation; `put` opens its own transaction and must be called with none open. Reason: the id must be inside the file before the row exists; nothing extra to wipe at lock.
22. **[0010, 1.8a] A backup is verified after its final rename**; a failed verification deletes the folder. Two backups in the same second: the second is refused. No backup is written inside the vault folder or the folders a swap uses (`<root>`, `.rotating`, `.old`, `.trash`), which rotation and restore discard whole, and restore refuses a backup found there (added by the review of tasks 1.1b to 1.9).
23. **[0010, 1.8b] Local safety copies go to `<root>.snapshots/`**: the backup before a database upgrade, the backup before a restore, and a set-aside folder. Reason: the chosen destination may be an unplugged drive; these must never block.
24. **[0010, 1.8b] Restore keeps the present vault in one of two ways**: a full backup when the credential opens it and the backup succeeds; in every other case (another passphrase, a damaged header or database, a missing document) the folder is set aside whole. Reason: a damaged vault is the usual reason to restore, and a signed backup cannot be made of it.
25. **[0010, 1.8b] An upgrade never runs without its snapshot.** A failing snapshot gives `vault.upgrade_needs_backup`; a verified snapshot of this vault and key generation already taken in the same second counts as taken; a retry later takes another. When the vault's own content stops a signed snapshot (a document file missing or altered, a database copy that fails its check), the snapshot is a whole copy of the folder, `<root>.snapshots/Croesus-copy-<time>`, and the upgrade goes ahead; only a failure of that copy or of `<root>.snapshots` itself refuses it (changed by the review of tasks 1.1b to 1.9: one damaged document locked the owner out after any update that adds a migration).
26. **[0010, 1.9] Rotation keeps** the vault id, hashing settings, `created_at` and `passphrase_set_at`, raises `key_generation`, gives every document a new file name, and takes the passphrase itself instead of a `Reauth`. A wrong passphrase hands the session back (`RotateFailed`), so a typing mistake does not lock the vault. A vault folder holding a file or folder that is not the vault's own is refused (`vault.folder_holds_other_files`) before the passphrase is hashed, and the session handed back: the old folder is discarded whole (added by the security review, finding F18, reopened).
27. **[0010, 1.10] `croesus` reads its arguments with `clap`**; stage 0's test for an unknown argument now expects `clap`'s text (since the security review, findings F10 and F34, a fixed line naming the kind of error, then the usage: an argument in the wrong place may be a secret). `croesus vault self-check` exists in debug builds only, so that the crash output and the core-file limit are tested through the real binary.
28. **[0010, 1.10] `harden_process` and `core_dump_limit` live in the core** (`vault/process.rs`); the first sets the core-file size limit to zero and is called at the start of `main`. Reason: task 3.3 needs the same call for the app.
29. **[0010, 1.10] Command-line limits on a real vault**: `change-passphrase` and `test-recovery` are refused (design 9.7's list); `create` is allowed but prints the recovery key only to a terminal; a recovery key is typed visibly and, for a real vault, only at a terminal. Reason: design 9.7 wins over the roadmap's longer list; a hidden 65-character entry cannot be typed reliably. A restore with the recovery key goes on to `recover` in the same run, so the key typed opens nothing in the vault folder afterwards (design 9.2; added by the review of tasks 1.1b to 1.9, problem 19); earlier copies, the backup restored and the copy in `<dir>.snapshots` among them, still open with it, and the command says so with `RECOVERY_WARNING` (corrected by the security review, findings F1 and F35). The rules hold for every vault the secret read can reach: the one named (for `restore`, the backup), the one a restore would replace, and the one a swap cut short left in `<dir>.old`, which the core's repair moves back before it tries the secret (added by the review of tasks 1.10 to 1.11b).
30. **[0010, 1.11a] The leak test lives in `crates/cli/tests/`** and seeds its markers by re-running its own test executable as a child. Reason: Cargo exposes the binary's path only there; the seeding must happen in a process whose temporary and home folders are searched.
31. **[0012, 1.11b] The vault fixture is not reproducible.** It is made once, kept by the generator, listed with source `vault-fixture` by the hash of its bytes, and its recovery key (of an invented vault) is committed beside it; `just fixtures-check` copies it before comparing. The generator now depends on `croesus-core` and `time`, which replaces stage 0's decision that it depends on nothing but `sha2`. Reason: random keys, salts and nonces; the check is "opens and holds the expected rows".
32. **[0011, 1.11b] `just db-source-check`** compares the bundled database source with the upstream tag `v4.20.0` (commit `355d4db92d3404e71faa8088d071a71d767807f4`); result on the day it is run.
33. **[0012, 1.11b] The Mac workflow** makes a vault on the Mac and a Linux job opens it; `actions/download-artifact` is pinned at v8.0.2.

## Problems found in the design or roadmap

1. **No time parameter in plan 5.3 and 5.4.** `create`, `recover`, `reauth` and `log::record` take no time, yet the header stores `created_at` and `passphrase_set_at`, a `Reauth` expires and log rows carry a time. Followed as written (decision 2); section 5 should gain `now` parameters.
2. **Plan section 4: "Ran here: 64 MiB, 3 passes, 4 lanes took about 0.15 s"** is true only of an optimised build; the default test build took 1.83 s here (decision 8).
3. **Missing: where the word list comes from.** Plan section 3 says only "the passphrase word list". The crate that carries it, `eff-wordlist` 1.0.3, is AGPL-3.0 and depends on `rand` 0.8, and the EFF's site is not a host the builder may use. The owner must supply the file (task 1.1b, decision 6). On 2026-12-16 the owner allowed `www.eff.org` on the build machine instead, and the file was downloaded from there.
4. **Design 9.9: "Every file under `fixtures/` must be reproducible by the generator script or listed in a manifest written by the layout-sample tool."** and **plan 5.1 on `croesus-fixturegen`: "Deterministic; no clock, no system randomness"**. A vault has random keys, salts and nonces, so the fixture of task 1.11 can satisfy neither, and the generator gains a subcommand that uses system randomness (decision 31).
5. **Roadmap 1.11 names `crates/core/tests/`** for the marker search, but a test there cannot find the `croesus` binary; the search lives in `crates/cli/tests/` (decision 30).
6. **Design 9.7: "only import, backup, restore, recover, rotate and verify are available"** against a real vault, while roadmap 1.10 lists `create`, `change-passphrase` and `test-recovery` as well. The design is followed, except that `create` is allowed because a real vault has to come from somewhere before stage 3 (decision 29). The owner should confirm.
7. **Design 9.2: "show or replace the recovery key".** The key is stored nowhere (only a wrap made with it), so it cannot be shown again. Replacing is possible, but no roadmap task names it (decision 20).
8. **Design 9.3: "the previous version is kept"** (of `vault.json`). Kept as written, an old passphrase would still open the vault through the kept copy after a passphrase change (decision 11).
9. **Design 9.6: "Restoring first snapshots the current state"** cannot be a signed backup when the present vault cannot be opened (an owner who forgot a new passphrase restores an older backup) or is damaged (the usual reason to restore). The folder is then kept whole instead (decision 24). The same holds for the backup "before every database upgrade": a vault with one damaged document cannot be signed, and refusing the upgrade would lock the owner out after any update that adds a migration, so it is copied whole instead (decision 25; found by the review of tasks 1.1b to 1.9).
10. **Plan 5.4: "Every sensitive operation in design 9.2 takes a `&Reauth` parameter"**. Rotation and restore take the passphrase or recovery key itself, because they need it to make or open wraps (decision 26).
11. **Plan section 4, "Database noise"**: confirmed, with two additions. On a Mac SQLCipher's default log target is the system log, not standard error, so the capture test proves nothing there; reading `cipher_log_level` back does. (Since task 1.5a the test points the log at a file, which works on both.) And `sqlcipher_export` does not copy `user_version`, which upgrade tracking depends on (task 1.9 sets it by hand). A third, found by the security review (finding F14): a page whose check fails is read as zeros with no error (SQLCipher 4.20.0 `sqlite3Codec`), and the connection then refuses writes (`database.failed code=8`); only `cipher_integrity_check`, which reads the file's pages itself, reports it. A backup therefore checks its source first (task 1.8a, step 1).
12. **Missing from plan section 4: the crate `sqlcipher-src`**, which holds the bundled database source (design 10: "The bundled source package is new and has a single owner."). Its licence text needs an exception (decision 16), and the design 9.8 check "against the upstream release" needs it named; the comparison was run while this plan was written and the files were identical (task 1.11b). On Linux the provider is the system's OpenSSL, a library no lock file pins; the Mac uses the system's CommonCrypto.
13. **`rusqlite`'s `backup` feature** is locked in plan section 4 but nothing in this stage uses it: the copy method is `VACUUM INTO` (roadmap 1.8). Left as locked.
14. **The strength measure is rough.** `zxcvbn` 3.1.1 scores "correct horse battery staple" 19.27 and a random 15-character string 14.48, so the floor of 15.0 passes some famous phrases and refuses some strong short ones. The owner should know before relying on it (decision 4).
15. **Plan section 4 locks `age` at =0.12.1, which `just audit` refuses**: RUSTSEC-2026-0387 and RUSTSEC-2026-0620 sit in its dependencies and have no fix inside the versions it accepts. 0.13.0 (2026-12-01) passes, but marks X25519 key generation as deprecated in favour of a post-quantum key type. This plan stays with X25519 (decision 19); whether documents should move to `age::pq` is a design question for the owner.
16. **Not covered by either document: a crash between the commit of a rotation, a recovery, a recovery-key replacement or a first creation and the new recovery key reaching the owner** leaves a working vault whose recovery key nobody saw. (An error after the commit of a header change is not returned, task 1.6c; `create_at` still returns one when reopening the new vault fails, as its step list says.) The passphrase still opens it and `replace_recovery_key` issues a new key. Stage 3 should make the owner confirm each new key and offer a replacement when a run was cut short.
17. **Plan section 4 lacks `hmac`, `libc` and `serde_json`**, which this stage needs, and its last rule would pick `serde_json` 1.0.154, which `just audit` refuses (decisions 5 and 13).
18. **Plan section 5.2 has no target for the design 9.8 source check.** Task 1.11b adds `just db-source-check` (decision 32).
19. **Design 9.2: "Using it forces a new passphrase and issues a new recovery key"** does not say what a restore opened with the recovery key does. The restored header opens with the same key, so without a step after the restore the key typed would go on working. `RestoreReport::needs_recover` tells every caller (task 1.8b), `croesus vault restore --recovery-key` goes on to `recover` (task 1.10, decision 29), and stage 3's restore must do the same (found by the review of tasks 1.1b to 1.9).
20. **Design 9.2: "Every database encryption setting is set explicitly and recorded in the header; none is left to library defaults."** Four settings that SQLCipher 4's format fixes (`cipher_use_hmac`, `fast_kdf_iter`, `cipher_hmac_salt_mask`, `cipher_hmac_pgno`) are not chosen by the vault: setting three of them is deprecated and one is shared by the whole process. Since the security review (finding F9) they are read back at every open and not recorded in the header (decision 15; note 0010). The owner may want the design's sentence to say so.

## Self-review

| Requirement (design section) | Task |
|---|---|
| 9.1 data folder is ciphertext apart from the header; the key exists only while unlocked | 1.3b, 1.5a, 1.6b, 1.7, 1.11a; the FileVault and automatic-login checks at setup: stage 3, task 3.4 |
| 9.2 random data key; sub-keys by label | 1.3a |
| 9.2 passphrase: six generated words, strength minimum, NFC | 1.1a, 1.1b |
| 9.2 Argon2id: calibration, floor, ceiling, checked at every unlock, never defaults | 1.2, 1.3b, 1.6b |
| 9.2 recovery key: 256 bits, copying check, test action; using it forces a new passphrase and a new key | 1.4, 1.6c; after a restore with it, 1.8b (`needs_recover`) and 1.10; typing it back at setup: stage 3, task 3.4 |
| 9.2 header integrity; vault identifier also in the database | 1.3a, 1.3b, 1.5a, 1.6b |
| 9.2 raw database key; every setting explicit and recorded in the header | 1.5a, 1.3b |
| 9.2 locking ends the session and drops the keys; idle default 5 minutes, maximum 30 | 1.5b, 1.6b; interface teardown, the timer and the triggers (idle, sleep, screen lock): stage 3, task 3.4; timer held during a bank link: stage 4, task 4.6 |
| 9.2 passphrase asked again to change it, replace the recovery key, rotate, restore or delete a backup, lengthen the idle time | 1.6b, 1.6c, 1.8b, 1.9; for export: stage 2, task 2.13; for a bank link: stage 4, task 4.7 |
| 9.2 rotation: new data key, document key and recovery key; older backups listed | 1.9 |
| 9.2 a passphrase change does not protect earlier copies, and the app says so | 1.6c, 1.10 |
| 9.3 `vault.json`: contents, no financial data, written atomically, previous kept | 1.3b |
| 9.3 `croesus.db` encrypted, logs included; temporary data in memory; data folder readable by the owner only | 1.3b, 1.5a, 1.5b, 1.6b; file modes also in 1.7, 1.8a, 1.8b, 1.9 |
| 9.3 `vault/`: one encrypted file per document, random name, established format, tied to its record, document key in the database | 1.6b, 1.7 |
| 9.3 crash output is a code location; memory dumps off | 1.10, both through the real binary; the app: stage 3, task 3.3 |
| 9.3 marker-string search | 1.11a; over an import-and-view cycle: stage 3, task 3.11 |
| 9.3 interface storage, window restoration, demo vault, inbox, text recognition | later: stage 3, tasks 3.3 and 3.11; stage 7, tasks 7.1 and 7.3 |
| 9.6 backup: self-contained with header, chosen destination, verified, copy method tested; taken before every database upgrade | 1.8a, 1.5a, 1.8b; daily scheduling and the age shown: stage 3, task 3.12 (`backup_due` and `last_backup_at` are ready in 1.8a and 1.5b); export: stage 2, task 2.13 |
| 9.6 restore snapshots the current state and says which passphrase the backup needs | 1.8b; `describe_backup` in 1.8a |
| 9.7 command-line tool rules | 1.10; `import`: stage 2, task 2.15; networking: none exists before stage 4 |
| 9.8 bundled database source checked on every version change; a vault made on Linux opens on the Mac and the reverse | 1.11b |
| 14 storage row (key wrapping, wrong passphrase, tampered header, recovery key, rotation, lock, upgrade, backup and restore); no plaintext on disk | 1.3a, 1.6b, 1.6c, 1.9, 1.5a, 1.8a, 1.8b; 1.11a |
| Plan 6 item 3, interruption | 1.3b, 1.5a, 1.6a, 1.6b, 1.6c, 1.7, 1.8a, 1.8b, 1.9, 1.11a |
| Plan 6 item 4, typing the secret differently | 1.1a, 1.4, 1.6b, 1.10 |

- Forbidden phrases found: none (the file was searched for each phrase the plan format forbids).
- Names checked against `docs/plan.md` section 5: `Error`, `Result`, `code()`, `log::record`, `VaultKind`, `VaultPaths::{new, header, database, documents}`, `Passphrase::new`, `RecoveryKey::{generate, parse, to_display}`, `create`, `unlock`, `recover`, `VaultSession::{conn, conn_mut, kind, reauth, documents, lock}`, `Reauth`, `DocumentStore`, `DocumentId(i64)`, migration `0001` tracked by `PRAGMA user_version`: all as written there. Additions are listed in each task's Produces; the conflicts are problems 1 and 10.
- Each Review Focus test is present in its task: all twenty-five names checked by search.
- Run while planning, on Linux, in a throwaway project with the locked versions: every known answer, the database statements and their order, file modes, the folder renames, `clap`'s parsing and error text, `just guards` and `just audit` on the full lock, the source check. Not run: anything on a Mac (flushing a folder, the provider name `commoncrypto`, the workflow), and the tests as a whole, which no one has compiled together.
- Line count: 1715. That is above the 1,200 the format asks for: the earlier version met the limit with lines of up to 1,241 characters and procedures written as single paragraphs, and the review asked for those to be opened up and for more to be specified.
