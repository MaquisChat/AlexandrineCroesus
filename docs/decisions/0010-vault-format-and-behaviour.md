# 0010 — Vault format and behaviour

- **Date:** 2026-12-16
- **Stage and task:** 1.1a; every later stage 1 task adds its dated lines
- **Status:** decided

## What was decided

The lines tagged `[0010, …]` under "Decisions made in this plan" in
`docs/plans/stage-1-vault.md`, each copied here, dated, by the task whose
commit carries it.

- **2026-12-16, task 1.1a. Three notes for the stage**: vault format and
  behaviour (`0010`), dependencies and licences (`0011`), the fixture
  exception (`0012`). Reason: `docs/decisions/README.md` asks for a page each.
- **2026-12-16, task 1.1a. Time is passed in.** Every function that needs the
  time takes `now`; the names in plan 5.3 and 5.4 (`create`, `unlock`,
  `recover`, `reauth`, `log::record`) are one-line wrappers that read the
  system clock and call `create_at`, `unlock_at`, `recover_at`, `reauth_at`,
  `record_at`. Reason: tests and the fixture need fixed times; section 5 may
  not be changed silently.
- **2026-12-16, task 1.1a. The error type is created in this stage** with
  every variant the stage needs. `Display` is the code and field names; an
  `ErrorKind` prints as its Rust name; `Database` carries SQLite's extended
  result code, or -1, -2, -3 for "not from SQLite", "a setting differs" and
  "integrity check"; a failure inside the Argon2 library is
  `vault.kdf_failed`.
- **2026-12-16, task 1.1a. The strength floor applies to typed passphrases
  only**, and is 15.0 (`zxcvbn` `guesses_log10`), the planner's choice; the
  owner may change it. A generated passphrase carries 77 bits by construction
  and is exempt; only a generated one can be read back (`reveal_generated`).
- **2026-12-16, task 1.1b. The word list is vendored and comes from the
  owner by hand, or from the EFF's site once the owner allows `www.eff.org`
  on the build machine (as on 2026-12-16)**; it is accepted only with the
  pinned size and SHA-256. `eff-wordlist` is not used: its licence is
  AGPL-3.0 and it depends on `rand` 0.8 (read in the crate's source,
  2026-12-11).
- **2026-12-16, task 1.1b. Words are chosen by rejection sampling** on 16-bit
  draws (values of 62,208 and above are discarded). Reason: exact uniformity
  with no floating point.
- **2026-12-16, task 1.2. Test builds optimise `argon2` and `blake2`.**
  Reason: tests hash at the real floor; 0.13 s instead of 1.8 s per hash.
- **2026-12-16, task 1.2. Unsafe code is allowed in exactly three functions**
  (`physical_memory_kib`, `harden_process`, `core_dump_limit`), each a single
  `libc` call with a `SAFETY` line; the workspace lint stays `deny`.
- **2026-12-16, task 1.3a. Exact byte layouts** for the wrap associated
  data, the header's canonical bytes and the manifest's canonical bytes are
  the `lp` sequences in tasks 1.3a, 1.3b and 1.8a. Reason: no dependence on
  JSON formatting.
- **2026-12-16, task 1.3b. Header fallback and retirement.** `vault.json.prev`
  is used only when `vault.json` is missing, unreadable or damaged; never
  after a wrong passphrase, and never in place of a header with a later
  format or out-of-range hashing settings. An unlock from the previous copy
  writes the header back. After a passphrase change, recovery or
  recovery-key replacement the previous copy is overwritten. Reason:
  otherwise the old passphrase would still open the vault from the kept copy.
- **2026-12-16, task 1.3b. Failure points for tests exist only in debug
  builds** (`cfg(debug_assertions)`), which also never open a real vault.
  Reason: integration tests need them without a feature flag; release builds
  carry none.
- **2026-12-16, task 1.4. Recovery key check character** is a GF(32)
  checksum over the group number and the group's four values. Reason: it
  catches every single wrong character, every swap of neighbours, and a group
  typed in the wrong place; a hash would only catch them with probability
  31/32. Parsing reports every wrong group, and the padding bits must be zero.
  `RecoveryKey::generate` returns `Result`, because the operating system's
  randomness can fail and the core must not panic.
- **2026-12-16, task 1.5a. Database files are created private before SQLite
  sees them**, the log level and memory wiping are set before the key, and
  `cipher_use_hmac` is read back, not set. Reason: SQLite creates files
  readable by others; the first two settings must already hold when the key
  arrives. (Since the stage 1 security review, finding F9, `fast_kdf_iter`,
  `cipher_hmac_salt_mask` and `cipher_hmac_pgno` are read back too, and
  none of the four is recorded in the header; see the dated line for F9.)
- **2026-12-16, task 1.6a. Staged swap with roll-back.** Create, restore and
  rotation build `<root>.rotating` and swap it in under a second lock,
  `<root>.swap.lock`; an interruption before the commit rename rolls back to
  the old folder, after it only cleanup remains. Repair runs in two passes:
  beside the vault under the swap lock, inside it only under the vault's own
  lock; a debug build reads the vault's kind before either. Reason: one
  mechanism, one repair table; a program that is refused has changed nothing.
- **2026-12-16, task 1.6a. What counts as empty and as a vault.** A folder
  holding nothing but `vault.lock` and `.DS_Store` is empty; a folder holding
  `vault.json`, `vault.json.prev` or `croesus.db` holds a vault. Unlocking a
  folder without a vault creates nothing in or beside it.
- **2026-12-16, task 1.6c. `replace_recovery_key` is added.** Reason: design
  9.2 lists replacing the recovery key among the actions that need the
  passphrase again, and no roadmap task names it.
- **2026-12-16, task 1.7. Document ids** come from `AUTOINCREMENT` and are
  reserved inside the transaction before the file is written; the document
  key is read from the database per operation; `put` opens its own
  transaction and must be called with none open. Reason: the id must be
  inside the file before the row exists; nothing extra to wipe at lock.
- **2026-12-16, task 1.8a. A backup is verified after its final rename**; a
  failed verification deletes the folder. Two backups in the same second: the
  second is refused. (Extended by the review of tasks 1.1b to 1.9: no backup
  is written inside the vault folder or the folders a swap uses, and restore
  refuses one found there; see the dated lines.)
- **2026-12-16, task 1.8b. Local safety copies go to `<root>.snapshots/`**:
  the backup before a database upgrade, the backup before a restore, and a
  set-aside folder. Reason: the chosen destination may be an unplugged drive;
  these must never block.
- **2026-12-16, task 1.8b. Restore keeps the present vault in one of two
  ways**: a full backup when the credential opens it and the backup
  succeeds; in every other case (another passphrase, a damaged header or
  database, a missing document) the folder is set aside whole. Reason: a
  damaged vault is the usual reason to restore, and a signed backup cannot be
  made of it.
- **2026-12-16, task 1.8b. An upgrade never runs without its snapshot.** A
  failing snapshot gives `vault.upgrade_needs_backup`; a verified snapshot of
  this vault and key generation already taken in the same second counts as
  taken; a retry later takes another. (Changed by the review of tasks 1.1b
  to 1.9: a vault whose own content cannot be signed is copied whole instead,
  and the upgrade goes ahead; see the dated lines.)
- **2026-12-16, task 1.9. Rotation keeps** the vault id, hashing settings,
  `created_at` and `passphrase_set_at`, raises `key_generation`, gives every
  document a new file name, and takes the passphrase itself instead of a
  `Reauth`. A wrong passphrase hands the session back (`RotateFailed`), so a
  typing mistake does not lock the vault.
- **2026-12-16, task 1.10. `croesus` reads its arguments with `clap`**; stage
  0's test for an unknown argument now expects `clap`'s text. `croesus vault
  self-check` exists in debug builds only, so that the crash output and the
  core-file limit are tested through the real binary. (Since the stage 1
  security review, findings F10 and F34, a usage error is a fixed line
  naming the kind of error, then the usage, never `clap`'s text: see the
  dated line for F10 and F34.)
- **2026-12-16, task 1.10. `harden_process` and `core_dump_limit` live in the
  core** (`vault/process.rs`); the first sets the core-file size limit to zero
  and is called at the start of `main`. Reason: task 3.3 needs the same call
  for the app.
- **2026-12-16, task 1.10. Command-line limits on a real vault**:
  `change-passphrase` and `test-recovery` are refused (design 9.7's list);
  `create` is allowed but prints the recovery key only to a terminal; a
  recovery key is typed visibly and, for a real vault, only at a terminal.
  Reason: design 9.7 wins over the roadmap's longer list; a hidden
  65-character entry cannot be typed reliably. A restore with the recovery
  key goes on to `recover` in the same run, so the key typed opens nothing
  in the vault folder afterwards (design 9.2; added by the review of tasks
  1.1b to 1.9, problem 19); earlier copies, the backup restored and the
  copy in `<dir>.snapshots` among them, still open with it, and the command
  says so (corrected by the security review, findings F1 and F35). The rules hold for every vault the secret read can reach: the one
  named (for `restore`, the backup), the one a restore would replace, and
  the one a swap cut short left in `<dir>.old`, which the core's repair
  moves back before it tries the secret (added by the review of tasks 1.10
  to 1.11b).
- **2026-12-16, task 1.11a. The leak test lives in `crates/cli/tests/`** and
  seeds its markers by re-running its own test executable as a child. Reason:
  Cargo exposes the binary's path only there; the seeding must happen in a
  process whose temporary and home folders are searched.

## Why

Each line above carries its reason. Checked for 1.1a with `zxcvbn` 3.1.1 on
2026-12-16: `"password"` 0.48, `"hunter2hunter2"` 4.21, `"Tr0ub4dor&3"`
11.00, `"olive kettle dragon"` 13.12, the three test passphrases and
`"crème brûlée façade naïve"` 19.27, the values the plan recorded.

## What else was considered

- A hand-written `Display` instead of `thiserror`: section 5.3 names
  `thiserror`; a test checks that every message starts with its code.
- A floor on length alone: design 9.2 asks for a strength estimate.
- Task 1.5a, for the standard-error test: an exception in
  `scripts/check-net-boundary.sh` for a test that runs its own executable
  (rejected: it loosens a guard to let a test pass); moving the test to an
  integration test (it cannot reach `db::open`, which is crate-private);
  keeping it among the parallel tests behind a lock (another test's `open`
  could still read the raised level back, unless every later test that
  opens a database took the lock too).

## What changes because of it

`crates/core/src/error.rs` and `crates/core/src/vault/` (`mod.rs`,
`secret.rs`, `passphrase.rs`, `testkit.rs`; the generator in `passphrase.rs`
and `data/wordlists/` from task 1.1b; `kdf.rs` from task 1.2; `wrap.rs`
and `VaultKind`, `VaultId`, `FORMAT` from task 1.3a; `header.rs`, `fsutil.rs`,
`fault.rs`, `testdata/header-k.json` and `VaultPaths` from task 1.3b;
`recovery.rs` from task 1.4; `db.rs`, `crates/core/migrations/0001_vault.sql`
and the `test` target of the `justfile` from task 1.5a;
`testkit::up_to_date_conn` from task 1.5b; `lockfile.rs`, `swap.rs`,
`fsutil::remove_tree_marker_last` and the four `swap.*` failure points from
task 1.6a; `session.rs`, `documents.rs` (the document key only),
`create`, `unlock`, `peek` and `UnverifiedDescription` in `mod.rs`,
`testkit::new_vault` and the point `create.staged_built` from task 1.6b;
`recover`, `recover_at`, `test_recovery_key` and the second half of
`unlock_with`'s step 9 in `mod.rs`, and `change_passphrase`,
`replace_recovery_key`, `replace_header`, `PassphraseChanged` and
`EARLIER_COPIES_WARNING` in `session.rs` from task 1.6c; the document store
in `documents.rs` (`DocumentId`, `DocumentStore`, `MAGIC`, `seal_document`,
`open_document`), `VaultSession::documents`, `verify` and `VerifyReport` in
`session.rs`, step 10 of `unlock_with` and the sweep in `recover_at` in
`mod.rs`, and the point `document.file_written` from task 1.7;
`backup.rs`, `db::snapshot_into`, `db::pragma_rows` (moved from
`session.rs`), `VaultSession::header` and `VaultSession::data_key` (both
`pub(super)`), `documents::is_document_file_name` made `pub(super)`, and the
three `backup.*` failure points from task 1.8a; `restore`, `delete`,
`Credential`, `Previous` and `RestoreReport` in `backup.rs`, the snapshot
before an upgrade (`snapshot_before_upgrade`, step 8 of `unlock_with`, also
run by `recover_at`) and the log row `database.upgraded` in `mod.rs`, the
point `restore.staged_built`, and `OldFolder::KeepAs` used outside tests
from task 1.8b; `rotate.rs`, `db::export_rekeyed`,
`VaultSession::close_keeping_lock` (which `lock` now calls),
`documents::new_file_name` and `documents::sha256_hex` (`pub(super)`, shared
with `put`) and the three `rotate.*` failure points from task 1.9;
`fsutil::create_private_dir_flushed`, `backup::copy_whole`,
`RestoreReport::needs_recover`, the refusal `backup.invalid
reason=inside_vault` (and `reason=path`) and `swap::TRASH` made `pub(crate)`
from the review of tasks 1.1b to 1.9; `process.rs` and its two lines in
`mod.rs` from task 1.10, with `crates/cli/src/main.rs` and
`crates/cli/src/vault_cmd.rs`, the program the owner may run on a real vault),
and `crates/core/src/settings.rs`
and `crates/core/src/log.rs` (task 1.5b); the two
`[profile.dev.package.*]` tables in the root `Cargo.toml`; since the review
of tasks 1.1a to 1.4, the `zeroize` features in the root `Cargo.toml` and in
`crates/core/Cargo.toml`. The owner sees nothing yet.

## Dated lines

- 2026-12-16, task 1.1a: the plan's Step 2 named the compiler error for the
  missing `SecretBytes` as E0412; Rust 1.97 reports "cannot find type
  `SecretBytes` in this scope" as E0425. The plan text now says E0425.
- 2026-12-16, task 1.1a: `secret.rs` (whole module) and `Passphrase::expose`
  carry `expect(dead_code)` outside test builds, because nothing outside the
  tests uses them until tasks 1.1b to 1.3b. When the last of them is used,
  clippy reports the expectation as unfulfilled; remove the attribute then.
- 2026-12-16, task 1.1a, for the review (1.12 item 7): `zxcvbn` copies the
  typed passphrase into buffers of its own (it reads at most the first 100
  characters) and does not wipe them. The check runs only when a passphrase
  is being set. `Passphrase` sizes its own buffer before normalising, so that
  buffer never grows. Corrected by the review of tasks 1.1a to 1.4 (an earlier
  version said it "leaves no unwiped copy", which is not so): the normalising
  iterator of `unicode-normalization` 0.1.26 runs twice over the text and
  keeps the characters it is reordering in a buffer of its own
  (`TinyVec<[(u8, char); 4]>`, `src/decompose.rs` line 35, and another in
  `src/recompose.rs`): inline, and on the heap once more than four characters
  wait, as after a run of combining marks. It drops them unwiped.
- 2026-12-16, task 1.2: `kdf.rs` uses `Passphrase::expose`, so its
  `expect(dead_code)` is gone; the one on `secret.rs` stays (`random`,
  `random_array`, `to_hex` and `from_hex` are still used only by tests).
  Measured on the cloud machine: one hash at the floor 0.135 s in a test
  build; `calibrate()` chose 262,144 KiB, 3 passes, 4 lanes (cap 1,048,576 KiB
  of 16,473,156 KiB physical) in 1.07 s.
- 2026-12-16, task 1.2, for the review (1.12 item 7): `argon2` 0.6.0 as
  locked (its default features, no `zeroize`) does not wipe its own state.
  Read in its source that day: without the `zeroize` feature the first hash of
  the inputs (64 bytes) and the XOR of the last blocks (1 KiB) stay on the
  stack; with or without it the memory blocks (`memory_kib` KiB) are freed
  unwiped. Any of the three gives key A without the passphrase. Not changed here, because the plan
  locks the line `argon2 = "=0.6.0"`; the review decides between turning on
  `zeroize` and hashing into memory the core wipes
  (`hash_password_into_with_memory`). The review of tasks 1.1a to 1.4 did
  both (see the last lines).
- 2026-12-16, task 1.3a: `wrap.rs` (whole module) carries `expect(dead_code)`
  outside test builds, and `FORMAT` in `mod.rs` in every build, because the
  header (1.3b) and the vault functions (1.6b) are their first users; remove
  each attribute when clippy reports it unfulfilled. `VaultId`'s display now
  uses `to_hex`; the one on `secret.rs` stays (`SecretBytes::random` and
  `from_hex` are still used only by tests). All eight known answers of the
  task (two associated-data hashes, three sub-keys, key B, two wraps)
  matched on the first run.
- 2026-12-16, task 1.3a, for the review (1.12 item 7): `chacha20poly1305`
  0.11.0 and `hkdf` 0.13.0 as locked (default features, so `zeroize` is off
  in `chacha20poly1305`, `chacha20` and `hmac`) do not wipe their own state.
  Read in their source that day: the cipher copies the wrapping key (key A or
  key B) into itself and drops it unwiped, and so do the ChaCha20 state and
  the one-time Poly1305 key; `Hkdf::new` drops the pseudo-random key unwiped
  and keeps an HMAC state keyed with it, also dropped unwiped (`hkdf` has no
  `zeroize` feature, `hmac` has one). Any of these gives key A, key B or a
  sub-key. Not changed here, because the plan locks the lines
  `chacha20poly1305 = "=0.11.0"` and `hkdf = "=0.13.0"`; the review decides
  together with the `argon2` finding above. The library's buffer holding the
  opened data key goes into `Zeroizing` (which wipes the whole allocation),
  and the cipher checks the tag before it decrypts, so a failed unwrap leaves
  no plain key behind. Corrected by the review of tasks 1.1a to 1.4 (an
  earlier version said "what the core itself holds is wiped", which was not
  so): the key was then copied out of a wiped buffer by value
  (`SecretBytes::from_array(*out)`), a temporary that is not wiped; `kdf.rs`
  did the same for key A and `hkdf_sha256` for key B and the sub-keys. The
  review fixed both findings (see the last lines).
- 2026-12-16, task 1.3b: the plan's Step 2 quoted the compiler error for
  the missing `Header` as "failed to resolve: use of undeclared type
  `Header`" (E0433); Rust 1.97 prints "cannot find type `Header` in this
  scope" (E0433) with the label "use of undeclared type `Header`". The plan
  text now says so. Two clarifications were added to the plan text at the
  same time: times are converted to UTC before they are written (a time with
  another offset would be written in a form `from_json` refuses), and the
  point `header.prev_copied` is passed only when the copy was made.
- 2026-12-16, task 1.3b: `header.rs` (whole module) and
  `fsutil::create_private_dir` and `fsutil::parent_of` carry
  `expect(dead_code)` outside test builds, because the vault functions of
  tasks 1.6a to 1.6c are their first users; `FORMAT`'s attribute is now also
  limited to builds that are not tests, because the header's tests use it.
  Remove each when clippy reports it unfulfilled; the ones on `wrap.rs` and
  `secret.rs` stay. `wrap.rs` now exports `KDF_ALGORITHM`, `ARGON2_VERSION`
  and `RECOVERY_ALGORITHM`, so the header and the associated data name the
  algorithms from one place (the known answers are unchanged).
  `VaultKind` gained its header text (`"real"`, `"invented"`); `VaultPaths`
  and `Header` derive `Debug`, `Clone`, `PartialEq` and `Eq`. Two tests were
  added to the plan's list: `retire_previous_overwrites_the_kept_copy` and
  `testkit` `t0_is_the_time_of_the_known_set`. All the task's known answers
  (492 canonical bytes, the header check of K) matched on the first run and
  were also reproduced by an independent script.
- 2026-12-16, task 1.3b, for the review (1.12 item 7): `hmac` 0.13.0 as
  locked (default features, so its `zeroize` feature is off) does not wipe
  its own state. Read in its source that day: `new_from_slice` leaves the
  padded key (the header-check sub-key XOR the outer pad, 64 bytes) on the
  stack, and the inner and outer hash states keyed with it are dropped
  unwiped. The padded key gives the header-check sub-key, and the keyed
  states alone are enough to forge a header check; neither opens the data
  key. Not changed here, because the plan locks the line
  `hmac = "=0.13.0"`; the review decides together with the findings above.
  The sub-key itself is held in `SecretBytes` and wiped. The review of tasks
  1.1a to 1.4 turned on the features that wipe the hash states; the padded
  key stays (see the last lines).
- 2026-12-16, task 1.4: the plan's Step 2 quoted the compiler error for the
  missing `RecoveryKey` as "failed to resolve: use of undeclared type
  `RecoveryKey`" (E0433); Rust 1.97 prints "cannot find type `RecoveryKey` in
  this scope" (E0433) with the label "use of undeclared type `RecoveryKey`".
  The plan text now says so. The form's parse rule now also says what the
  code does where the plan left it open: line ends are `\n` and `\r`, and
  only ASCII letters are made upper case; any other character is kept and
  counts as outside the alphabet, so no case mapping can turn one typed
  character into two, or a letter from another script into a key character.
- 2026-12-16, task 1.4: `RecoveryKey::expose` carries `expect(dead_code)`
  outside test builds, because tasks 1.6b and 1.6c are its first users;
  remove it when clippy reports it unfulfilled. `RecoveryKey::generate` now
  uses `SecretBytes::random` outside tests; the expectation on `secret.rs`
  stays, because `random_array` and `from_hex` are still used only from
  `wrap.rs` and `header.rs`, which are themselves unused outside tests. All
  six tests of the task, the three known displays included, passed on the
  first run.
- 2026-12-16, task 1.4, for the review (1.12 item 7): `to_display` returns a
  plain `String`, as plan 5.4 names it. It is built at its final size, so it
  never moves and leaves no copy behind, but the core does not wipe it: each
  caller that holds it (tasks 1.6b, 1.10, the app) should wrap it in
  `Zeroizing`. Inside the core the typed characters, the 52 five-bit values
  and the assembled key are held in `Zeroizing`; the assembled key is moved by
  value into `SecretBytes::from_array` (the same pattern as `kdf.rs`), which
  may leave a copy on the stack, and the text passed to `parse` belongs to the
  caller. Since the review of tasks 1.1a to 1.4 the key is copied with
  `SecretBytes::from_slice` instead.
- 2026-12-16, review of tasks 1.1a to 1.4, library state (the lines for 1.2,
  1.3a and 1.3b above). Design 9.2 asks that no running process still hold a
  key after a lock, and the libraries dropped key A, key B, sub-keys and the
  first hash of the passphrase unwiped. Now: `argon2`, `chacha20poly1305`
  (and with it `chacha20`) and `hmac` (and with it `digest` and
  `block-buffer`) are locked with their feature `zeroize`; the core manifest
  gives `sha2` its `zeroize` (the SHA-256 states inside HMAC are keyed with
  the HMAC key); `blake2` has a direct line only to turn on its `zeroize`,
  which `argon2`'s does not, because the BLAKE2b state keeps the first hash of
  the passphrase, from which key A follows. `derive_key_a` hashes with
  `hash_password_into_with_memory` into a `Zeroizing<Vec<argon2::Block>>` it
  reserves itself (`try_reserve_exact`; a failure is `vault.kdf_failed`), so
  the 64 MiB or more of blocks are wiped, not freed as they are; it never
  calls `hash_password_into`. HKDF-SHA256 is two HMAC-SHA256 calls in
  `wrap.rs` (one output block is all the vault needs), each result copied
  into `SecretBytes`, because `hkdf` 0.13.0 drops the pseudo-random key and
  the output block unwiped and has no feature for it; `hkdf` is no longer a
  dependency. All known answers of tasks 1.2 and 1.3a are unchanged. The new
  test `hkdf_matches_rfc_5869_test_case_1` (first 32 bytes of RFC 5869's
  test case 1) passed against `hkdf` before it was removed and matches
  Python's `hmac` module; `hashing_state_is_wiped` and
  `wrapping_and_mac_state_is_wiped_on_drop` do not compile without the
  features. One hash at the floor now takes about 0.15 s in a test build
  (one test run, process start included; 0.135 s before), because the blocks
  are written once when reserved and once when wiped.
- 2026-12-16, review of tasks 1.1a to 1.4, what still stays behind, for the
  review of task 1.12 (item 7). (Corrected by the stage 1 security review,
  finding F6: this line said "None of it is on the heap", which is not so
  for the normalising iterator and `zxcvbn`, as the lines for 1.1a say; see
  the dated line for F6. Corrected by finding F7: a feature of `poly1305`
  does reach its state, and is now on; and the `argon2`, `hmac` and SHA-256
  copies give keys that open the vault; see the dated line for F7.) Stack
  copies inside library code that no feature reaches, overwritten by later
  calls but not wiped: in `argon2`, the output copy in `blake2b_long` (for
  the last hash, key A itself) and the hashes of the first two blocks of
  each lane; in `hmac`, the padded key that `new_from_slice` leaves (for
  HKDF's second call the pseudo-random key, for the header check its
  sub-key); in `poly1305`, the one-time key of one nonce, which gives neither
  key A, key B nor the data key (`chacha20poly1305`'s feature does not turn
  on `poly1305`'s); the working variables of the SHA-256, BLAKE2b and
  ChaCha20 functions; the normalising iterator and `zxcvbn` (lines for 1.1a
  above). And moves: a `SecretBytes` returned from a function is moved, and
  Rust does not wipe the place it moved from; the core creates each key in
  its final wiped buffer (`random`, `from_slice`) and moves it only on return.
- 2026-12-16, review of tasks 1.1a to 1.4, wiping is derived. `SecretBytes`,
  `Passphrase` and `RecoveryKey` derive `Zeroize` and `ZeroizeOnDrop`; the
  hand-written `Drop` and markers are gone, so `secret_types_are_wiped_on_drop`
  (which now also names `RecoveryKey`) fails if the wiping is removed. New
  tests in `secret.rs`: `wiping_clears_every_secret_type` (1.4) and
  `from_slice_takes_exactly_n_bytes` (1.1a). `SecretBytes::from_slice` copies
  a key from a wiped buffer straight into its own; `unwrap`, `hkdf_sha256`,
  `derive_key_a` and `RecoveryKey::parse` use it, so no key is passed by
  value. `RecoveryKey::from_bytes` (by value) is now used only by tests and
  carries `expect(dead_code)` outside them.
- 2026-12-16, review of tasks 1.1a to 1.4, `database.cipher_version`. It was
  the one header text without a bound, and `lp` panics on a field of 4 GiB or
  more, so a header that large would have panicked in `canonical_bytes`
  instead of being refused. `from_json` now refuses anything but 1 to 64
  printable ASCII characters (space to `~`) with
  `vault.header_corrupt field=database.cipher_version`; plan 1.3b's step 4
  says so, and the test `cipher_version_is_short_printable_text` was added.
- 2026-12-16, review of tasks 1.1a to 1.4, the plan. Roadmap 1.3 in
  `docs/plan.md` is unticked: its proof "changing any header field makes
  unlock fail" is task 1.6b's `any_changed_header_field_makes_unlock_fail`,
  so 1.6b's Files block now ticks 1.3 and 1.3b's no longer does. Every
  commit step's `git add` now names `docs/plans` (each task ticks its steps
  there), and those of 1.3a and 1.5a name `docs/plan.md` (each records its
  crates in section 4). Plan texts of 1.1a, 1.2, 1.3a, 1.3b and 1.4 describe
  the changes above; `hmac` is now first used by 1.3a. Note 0011 gained the
  two sections the format asks for.
- 2026-12-16, task 1.5a, the plan's test `wrong_key_prints_nothing_to_standard_error`
  could not work as written. It ran its own test executable as a child
  (`std::process::Command`) to capture standard error, and
  `scripts/check-net-boundary.sh`, made stricter by the stage 0 review after
  this plan was written, refuses starting a program anywhere under
  `crates/*/src/` (note 0006); `just guards` failed on exactly that line.
  The guard is not loosened. The test now points SQLCipher's own log at a
  file (`PRAGMA cipher_log = '<file>'`) and raises the level to `WARN`, the
  level a new process starts with, then opens with a wrong key and expects
  the file empty. Left without the first pragma (and its read-back), it fails
  with the same three `ERROR CORE …` lines the child printed to standard
  error. It also proves something on a Mac, where the default target is the
  system log. SQLCipher buffers a log file, so the test reads it only after
  pointing the log back at its default target, which closes it. Both settings
  hold for the whole process, and another test's `open` reading the level
  back while it is raised would fail with `database.failed code=-2`, so the
  test is `#[ignore]` with that reason and `just test` runs it alone in its
  own process (a new line in the `justfile`). The test `wrong_key_child` is
  gone. The plan's Step 1 to 5 text, its Files block and problem 11 say so.
- 2026-12-16, task 1.5a, three other corrections to the plan, each seen when
  the tests first ran. A wrong key fails already at `PRAGMA journal_mode =
  DELETE`, the first statement after the key that reads the file (then
  `synchronous` and the first read), not at the first read: `open` treats
  extended code 26 from any statement after the key as
  `vault.header_database_mismatch`. `rusqlite` 0.43.0 reports a statement
  that SQLite refuses at a known place in its text (`CREATE TABLE` of a table
  that exists, as in `failed_migration_rolls_back`) as `SqlInputError`, not
  `SqliteFailure`: `map_sqlite` gives both SQLite's extended code (the test
  expects code 1). A new temporary folder has mode `0o755` here (`tempfile`
  3.27.0 uses the default mode), so `database_file_is_private` failed on the
  folder, not the file: the tests put each database in a folder made with
  `create_private_dir`. One test was added to the plan's list:
  `every_migration_file_is_listed_in_order` (the files in
  `crates/core/migrations/` are exactly `MIGRATIONS`, numbered from 1, named
  `<number>_<name>.sql`, with the same text), which is also the one reader of
  `Migration::name`.
- 2026-12-16, task 1.5a: `db.rs` (whole module) carries `expect(dead_code)`
  outside test builds, because the settings, the log (1.5b) and the vault
  functions (1.6b) are its first users, and `INTEGRITY` carries it in test
  builds too until `verify` (1.7). Remove each when clippy reports it
  unfulfilled. The one on `secret.rs` stays (`db.rs` uses `to_hex`, but is
  itself unused outside tests). Measured that day: SQLCipher 4.20.0
  community, SQLite 3.54.1, provider `openssl` (OpenSSL 3.0.13) on the cloud
  machine.
- 2026-12-16, task 1.5a, for the review (1.12 item 7). `rusqlite` 0.43.0 and
  `libsqlite3-sys` 0.40.0 have no feature that wipes anything (read in their
  manifests that day). SQLCipher's own `cipher_memory_security`, turned on
  before the key, makes every allocation of the database library be
  overwritten (with random bytes, not zeros) and unlocked when it is freed:
  the copies of the SQL text, the parsed key, the page cache with decrypted
  pages. It holds for the whole process and cannot be turned off again. The
  key statement is written into a `Zeroizing<String>` of its final size, and
  `rusqlite` hands it to SQLite as a pointer and length without copying it.
  What stays: SQLCipher keeps the key and the keys it derives from it in its
  own locked, wiped memory for as long as the connection is open, which is
  what an unlocked vault is. `rusqlite` copies the SQL text into the
  `SqlInputError` it returns when SQLite refuses a statement at a known
  place; for the key statement that copy would be the key in hex, dropped
  unwiped by `map_sqlite`. The fixed key statement is never refused that way:
  its text cannot fail to parse, and when the `key` pragma itself fails its
  message names no place in the text (read in the bundled source that day),
  so `rusqlite` returns `SqliteFailure`, which holds no SQL. A note, not a
  finding. OpenSSL's state under SQLCipher was not read. Two more points
  for the review: `Connection::open` lets SQLite read a path starting with
  `file:` as a URI (rusqlite's default flags include `SQLITE_OPEN_URI`); the
  core passes the path its caller chose. And the bundled build compiles
  SQLite with `SQLITE_ENABLE_LOAD_EXTENSION=1`; `rusqlite`'s
  `load_extension` feature is off and SQLite keeps extension loading off on
  every connection unless it is switched on, which nothing does.
- 2026-12-16, task 1.5b: the tests in `settings.rs` and `log.rs` could not
  open a database as the plan assumed. `SecretBytes` is private to `vault`
  (`mod secret`), and both files sit outside it, so they cannot make the key
  `db::open` takes. `testkit` gains `up_to_date_conn()`: a new temporary
  folder and a database in it, opened with the key `[7; 32]` and brought up to
  date with `db::MIGRATIONS` (the `conn` of the test conventions). The plan's
  Files block, Interfaces, Step 1 and test conventions say so. The plan's
  Step 2 said `LogCode` gives "the same kind of error" as the missing
  functions (E0425); Rust 1.97 prints "cannot find type `LogCode` in this
  scope" (E0433), and the missing helper `unresolved import` (E0432). The plan
  text now says so.
- 2026-12-16, task 1.5b, choices the plan left open, each pinned by a test
  added to the plan's list. A stored `idle_lock_seconds` that is not a whole
  number from 60 to 1800 is `settings.out_of_range key=idle_lock_seconds`: it
  is neither clamped nor replaced by the default, because the idle lock is a
  security setting and a value nothing in the program could have written
  means something is wrong. A stored `last_backup_at` that is not RFC 3339 is
  `settings.out_of_range key=last_backup_at`. `last_backup_at` and log rows
  are written in UTC to the whole second, the form of the header
  (`time_text` in `settings.rs`, which `log.rs` uses too); a time with no
  RFC 3339 form (before the year 0) is `io.failed op=time kind=InvalidInput`,
  the same shape as a path that is not UTF-8, so the core does not panic. A
  log row's numbers are written as `[1,2]` by hand, not through `serde_json`,
  so writing them cannot fail. Tests added: `settings`
  `stored_values_that_do_not_fit_are_refused` and
  `destination_that_is_not_utf8_is_refused`; `log` `codes_are_stable_text`,
  `record_writes_the_present_time_to_the_second` and
  `time_before_the_year_0_is_refused`. Removing the range check makes the
  first fail.
- 2026-12-16, task 1.5b: `settings::set_last_backup_at` carries
  `expect(dead_code)` outside test builds, because backups (task 1.8a) are its
  first user; remove it when clippy reports it unfulfilled. `db::map_sqlite`
  is now used outside tests; the expectation on `db.rs` stays, because
  `open`, `migrate` and the identity functions are first used by task 1.6b.
  No dependency changed.
- 2026-12-16, task 1.6a: the plan's Step 2 said the missing `VaultLock`,
  `SwapLock` and the repair functions give "the same kind of error" as
  `install` (E0425). Rust 1.97 gives E0425 for the functions, "cannot find
  type … in this scope" (E0433) for `VaultLock`, `SwapLock`, `OldFolder` and
  `Repair`, and `unresolved imports` (E0432) for the `pub use` line and the
  tests' imports. The plan text now says so.
- 2026-12-16, task 1.6a: `refuse_real_in_debug` reads the header of the root
  and the header of `<root>.old`, and refuses if either loads and says
  `Real`. The plan read `<root>.old` only when the root's header failed to
  load. Then an invented vault staged in place of a real one and not yet
  committed (root holding `COMPLETE`, the real vault in `<root>.old`) would
  pass, and the repair would roll back: delete the staged folder and rename
  the real vault back into place, which a debug build must never touch. The
  test `a_debug_build_repairs_nothing_in_a_real_vault` gained that case, and
  checks in all three cases that no `<root>.swap.lock` is made; with the
  plan's rule the new case fails. The release build is skipped with
  `if !cfg!(debug_assertions)`, not `#[cfg]`, so the same functions are used
  in both builds and the dead-code expectations hold in both.
- 2026-12-16, task 1.6a, choices the plan left open. A lock file is created
  with mode `0o600`; one that was already there is given `0o600` only once
  its lock is held, so a refused program changes nothing (the test
  `lock_file_is_kept_and_made_private_once_held` was added to the plan's
  list). A missing folder is `vault.not_found` for `VaultLock` as for
  `SwapLock`. `is_empty_or_absent` says "not empty" for a file at the root,
  so `create` there is `vault.folder_not_empty` and the repair's row 4 is
  `vault.repair_unclear`. `remove_tree_marker_last` deletes links themselves,
  never what they point to, flushes the folder before it deletes the marker,
  and flushes the parent at the end; it is also how the repair deletes the
  trash folder and a staged folder, and how row 3 removes a root that holds
  only ignored names. The repair flushes the parent after each rename and
  the root after each file it removes inside it.
- 2026-12-16, task 1.6a: `FORMAT` and `fsutil::parent_of` lost their
  `expect(dead_code)`: `repair_interrupted` is public and reaches
  `header::load` and `parent_of`. `swap::install` and `OldFolder` carry
  `expect(dead_code)` outside test builds until create (task 1.6b) uses them,
  and so does `fsutil::create_private_dir`, now used only by `install` (its
  reason now names 1.6b). The module-wide expectations on `header.rs`,
  `db.rs`, `wrap.rs` and `secret.rs` stay. Not run on a Mac: flushing a
  folder (`File::open` on the folder, then `sync_all`) and `File::try_lock`
  there; the Mac workflow of task 1.11b is the first place they run. No
  dependency changed.
- 2026-12-16, task 1.6b: the plan's Step 2 named only E0425 (`new_vault`,
  `unlock_at`, `create_at`, `peek`). Rust 1.97 gives exactly that, because
  the tests import `crate::vault::*` and `crate::vault::testkit::*` (a glob
  import cannot fail on a missing name), and also `unresolved imports`
  (E0432) for the `pub use session::…` line. The plan text now says so.
- 2026-12-16, task 1.6b, choices the plan left open, each in the plan's text
  now and pinned by a test added to its list. `create_at` checks `now` with
  `settings::time_text` in step 1, so a time with no RFC 3339 form is
  `io.failed op=time` before anything is touched, never the panic in
  `header::time_text`. The new header's bytes are read back with
  `Header::from_json` and `verify_check` before they are written, so a
  header that would not load (for example a `cipher_version` SQLCipher
  reported outside the header's rule) is never installed; the session keeps
  the header read back, whose times are to the whole second as in the file.
  `unlock` of a folder whose `vault.json` is there but whose `croesus.db` is
  missing is `vault.header_database_mismatch` (the code it would have given
  anyway) and makes no empty database in its place: `db::open` creates a
  missing file, which is right for `create` and wrong for `unlock`
  (`unlock_with_a_missing_database_creates_nothing`). A stored idle lock
  that cannot be read counts as shorter than any new value, so replacing it
  needs a fresh `Reauth`, and the owner can always repair it by typing the
  passphrase (`an_unreadable_idle_lock_is_replaced_only_with_reauth`); other
  errors are returned. A `Reauth` of another vault is `vault.reauth_expired`,
  as the plan says (`reauth_from_another_vault_is_refused`). `lock` ignores
  an error from closing the database: dropping the connection that comes
  back closes it again, and the keys are wiped and the lock file freed
  regardless. `VaultSession` and `Reauth` have a `Debug` that prints no key.
  The test `documents` `document_key_is_an_age_identity` pins the form the
  plan records. Removing the database check, the idle-lock rule, the vault
  comparison in `Reauth::check`, the header check or the `NotFound` before
  the swap lock each makes one of the tests fail (checked).
- 2026-12-16, task 1.6b, dead-code expectations. Removed, because create
  now uses them: those on `swap::install` and `OldFolder` (the variant
  `KeepAs` keeps one, outside tests, until restore in task 1.8b),
  `fsutil::create_private_dir` and `RecoveryKey::expose`. The module-wide
  ones on `db.rs`, `wrap.rs` and `secret.rs` named task 1.6b (or earlier
  tasks) as their last first user; clippy did not report them unfulfilled,
  but with each removed clippy names only these, which now carry their own:
  `Migration::name` (outside tests; only the test
  `every_migration_file_is_listed_in_order` reads it), `INTEGRITY` (in every
  build until task 1.7) and `Purpose::Backup` (outside tests until task
  1.8a). Nothing in `secret.rs` is unused any more. The module-wide one on
  `header.rs` stays (`retire_previous`, task 1.6c). `swap::NEW`, `swap::OLD`
  and `swap::exists` and `settings::IDLE_LOCK_SECONDS_KEY` became
  `pub(crate)`, so `mod.rs` and `session.rs` name the folders and the setting
  from one place. Clippy is clean with and without test targets and for the
  core in release.
- 2026-12-16, task 1.6b, for the review (1.12 item 7). The session holds the
  data key in `SecretBytes` for as long as it is open, and `lock` wipes it
  after closing the database; key A, key B and the database sub-key are
  `SecretBytes` dropped inside `create_at`, `unlock_with` and `reauth_at`.
  The document key: `age` 0.13.0 generates the X25519 identity into
  `x25519-dalek`'s `StaticSecret` (its `zeroize` feature is on, so it is
  wiped on drop), encodes it in a `SecretString` (wiped on drop) and wipes
  its own intermediate copies; `new_document_key` copies the text from
  there into a `Zeroizing<String>` of its exact size, and SQLite copies the
  bound bytes into its own memory, which `cipher_memory_security` wipes.
  What stays: `bech32` 0.12.0's `encode_lower` builds the lower-case text in
  a `String` that grows from empty, so the smaller buffers it outgrows
  (beginnings of the encoded document key) are freed unwiped, once per key
  generated (read in its source that day). Also: `Identity::generate` draws
  from the operating system through `UnwrapErr(SysRng)`, which panics if
  the randomness fails, where the core's own draws return
  `system.random_unavailable`; the plan's signature returns no `Result`, so
  this is left for the review. (Corrected by the stage 1 security review,
  findings F4 and F12: `new_document_key` no longer calls `age` and returns
  a `Result`, so neither the panic nor the `bech32` residue of this line
  remains; see the dated line for F4 and F12.) Not run on a Mac: nothing
  new beyond the
  locks and folder flushes of task 1.6a, which create and unlock now use.
- 2026-12-16, task 1.6c: the plan's Step 2 named E0425 for all four missing
  names. Rust 1.97 gives E0425 for `recover_at` and `test_recovery_key`, "no
  method named `change_passphrase` found for struct `session::VaultSession`"
  (E0599) for the two methods, and `unresolved imports` (E0432) for
  `EARLIER_COPIES_WARNING` and `PassphraseChanged` in the `pub use
  session::…` line. The plan text now says so.
- 2026-12-16, task 1.6c, choices the plan left open, each in the plan's text
  now; the first, third and fourth are pinned by a test added to its list
  (removing each rule makes its test fail; checked). The second has no test,
  because no test can change the file between the write and the read-back
  without a new failure point; nor has the fifth (an unreadable kept copy).
  All three changes check `now` with
  `settings::time_text` before anything is written, as `create_at` does: the
  header's own time formatting panics on a time with no RFC 3339 form, and
  `replace_recovery_key` would otherwise write its header and only then fail
  at the log row (`a_time_with_no_rfc_3339_form_changes_nothing`; since the
  review of tasks 1.5a to 1.6c the log row comes first). Step 3
  of the pattern reads `vault.json` itself, not through `header::load`, whose
  fallback would read the old copy; it opens each changed wrap with the key A
  or key B made in step 1 (no second hash) and runs `verify_check`, as an
  unlock would; a wrap that does not open is `vault.header_tampered`. When a
  change fails, the file may hold the old header or the new one (after the
  rename, a failed flush, read-back or retirement leaves the new one;
  corrected by the review of tasks 1.5a to 1.6c: now only a failed read-back
  or an injected fault does, see the last lines), so the
  session takes what `header::load` gives if it fits the session's data key:
  otherwise the session would still accept the old passphrase for `reauth`
  while the next unlock asks for the new one
  (`after_a_failed_change_the_session_follows_the_header_on_disk`). A
  recovery's session reports the `HeaderSource` its header was first loaded
  from, as `unlock` does. Step 9's second half reads both header files at
  every unlock from `vault.json`; a missing kept copy needs nothing, one that
  cannot be read is `io.failed op=read_header` and the unlock fails, where
  before this task an unreadable kept copy was never read (not a state this
  code makes). `unlock_with`'s steps are now the functions `open_folder`,
  `open_database` and `header_upkeep`, which `recover_at` shares (since the
  review of tasks 1.5a to 1.6c it no longer runs `header_upkeep`, see the
  last lines).
- 2026-12-16, task 1.6c: one more test, `a_damaged_header_does_not_bring_back_the_old_secrets`,
  pins decision 11 at the moment each change returns. The plan's tests
  compare `vault.json.prev` with `vault.json` only after a later unlock,
  whose step 9 now retires the kept copy as well, so they passed with step 4's
  `retire_previous` removed; the new test damages `vault.json` right after
  each change and fails without it. It also checks the folder is still
  private (`assert_private`) after all three changes.
- 2026-12-16, task 1.6c: `header.rs` lost its module-wide
  `expect(dead_code)`, because `retire_previous` was its last item unused
  outside tests. No other expectation changed. Clippy is clean with and
  without test targets and for the core in release. No dependency changed.
- 2026-12-16, task 1.6c, for the review (1.12 item 7). Key A of the new
  passphrase, key B of the new recovery key, key B of the recovery key typed
  for `recover_at` and `test_recovery_key`, and the data keys unwrapped in
  step 3 are each `SecretBytes`, wiped when dropped inside the function; the
  new `RecoveryKey` is wiped on drop and handed to the caller; the header
  copies hold no secret. Nothing new stays unwiped beyond what the lines above
  record for `zxcvbn` (the new passphrase's strength check) and the stack
  copies inside `argon2`, `hmac` and `chacha20poly1305`. Not run on a Mac:
  nothing new beyond the header write and folder flush of task 1.3b.
- 2026-12-16, review of tasks 1.5a to 1.6c, header changes (task 1.6c).
  `replace_recovery_key` could return an error after its new header was in
  place: the log row came after the rename, so a database that could not be
  written (a full disk; in the test a read-only connection) left the old
  recovery key refused and the new one dropped. `change_passphrase` and
  `recover_at` had the same shape. `replace_header` now writes the log row
  first, before any file changes, and returns an error only while
  `vault.json` holds no header that opens with the new secrets. When
  `write_atomic` fails, its proof decides: if the new header opens, only the
  folder flush after the rename failed and the change goes on, otherwise the
  write's own error is returned. A failure to retire the kept copy is not
  returned; the next unlock retires it, as after an interruption there.
  `recover_at` no longer runs step 9 of `unlock_with` after its change: the
  pattern already retired the kept copy, and run there it would have
  returned a failed retirement after the commit; the plan's task 1.7 now says
  the same of step 10 in `recover_at`. An
  injected fault is returned as it is, since it stands for the program
  stopping at its point (and task 1.11a expects that error at every point).
  A log row for a change that then fails records an attempt, which is
  harmless. New tests: `a_log_row_that_cannot_be_written_stops_the_change_before_the_header`
  (failed before the fix: the header had changed) and
  `a_header_write_that_fails_before_its_rename_keeps_the_old_secrets` (pins
  that an error before the rename is not taken for a done change). No test
  makes the flush or the retirement fail without a new failure point. Problem
  16 now names a recovery-key replacement too and says that only an
  interruption reaches it for header changes; `create_at` still returns an
  error when reopening the vault fails after its commit, as its step list
  says, which is left for the review of task 1.12.
- 2026-12-16, review of tasks 1.5a to 1.6c, `create_at` in a debug build
  (task 1.6b). It took the swap lock and ran `swap::repair_siblings` without
  `swap::refuse_real_in_debug`, against decision 17: with a real vault in
  `<root>.old` (root absent, or holding an invented vault staged and not
  committed), the repair renamed the real vault into place and create then
  said `vault.already_exists`. Step 1 now calls `refuse_real_in_debug`. The
  test `debug_build_refuses_real_vaults` gained both cases (nothing moved, no
  `<root>.swap.lock`); both failed before the fix.
- 2026-12-16, review of tasks 1.5a to 1.6c, unlocking a folder without a
  vault (task 1.6b). An empty folder got `vault.not_found` but left
  `<root>.swap.lock` beside it, against decision 18. Step 2 of `unlock_with`
  is now "R holds no vault and neither O nor N exists → `NotFound`", before
  any lock; where O or N shows an interrupted swap, the unlock still repairs
  under the swap lock first (decision 17), and that lock's file stays. A
  lone `<root>.trash` is not looked at, as before. The test
  `unlock_of_a_missing_or_empty_folder_creates_nothing` now also checks the
  empty folder for the sibling lock file; it failed before the fix.
- 2026-12-16, review of tasks 1.5a to 1.6c, `swap.rs` tests in a release
  build (task 1.6a). The imports of `Header`, `k_header` and `VaultKind` and
  the helper `both` serve only the tests that need a debug build, so
  `cargo clippy --locked -p croesus-core --all-targets --release -- -D warnings`
  failed on four unused items; they now carry `#[cfg(debug_assertions)]`.
  That command, and the core's unit tests in a release build, pass. `just
  lint` does not build the tests in release; earlier lines that say clippy is
  clean "for the core in release" meant without test targets.
- 2026-12-16, review of tasks 1.5a to 1.6c, the `justfile` (task 1.5a). The
  line that runs the ignored test alone passed with `0 passed … filtered
  out` when the name matched nothing, so a renamed or moved test would have
  left `just test` silently. Its output now goes through `awk`, which prints
  it and fails the target unless it holds `test result: ok. 1 passed;`.
  Checked through `just` with a wrong name (fails, "the ignored test did not
  run") and with the right one (passes). No dependency changed.
- 2026-12-16, task 1.1b, step 0: the word list came from the EFF's site
  through the owner's network permission, not by hand. The owner allowed
  `www.eff.org` on the build machine that day instead of downloading the
  file themselves; it was downloaded from
  `https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt` (the link on
  `https://www.eff.org/dice`) and copied byte for byte to
  `data/wordlists/eff_large_wordlist.txt`. The copy matched the pinned size
  and hash: 108,800 bytes, SHA-256
  `addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e`; it
  has 7,776 lines, each five digits from 1 to 6, one tab and one word, the
  groups run from `11111` to `66666` in rising order with none missing, and
  it holds line feeds only. Decision 6 (copied above) and problem 3 of the
  plan now name this route.
- 2026-12-16, task 1.1b, step 0: the plan's licence line was "CC BY 3.0 US".
  Read on the EFF's pages that day: neither the dice page nor the article
  it links ("EFF's New Wordlists for Random Passphrases", 2016-07-19) states
  a licence for the list, and the file carries none; both link at their
  foot, as "Copyright (CC BY)", to the copyright policy
  (`https://www.eff.org/copyright`), which says "Any and all original
  material on the EFF website may be freely distributed at will under the
  Creative Commons Attribution 4.0 International License (CC-BY), unless
  otherwise noted." Only the badge beside that sentence links to CC BY 3.0
  US. `data/wordlists/README.md` quotes the policy and gives the line "Word
  list by the Electronic Frontier Foundation, licensed CC BY 4.0"; the
  plan's step 0 now says so (note 0011).
- 2026-12-16, task 1.1b: the plan's step 2 named `generate` among the
  "cannot find function" errors (E0425); Rust 1.97 reports "no associated
  function or constant named `generate` found for struct
  `passphrase::Passphrase`" (E0599). The test of the file needs a name for
  the embedded text: it is the constant `WORD_LIST`, a fourth missing name
  at step 2 (E0425). The plan's steps 1 to 3 now say so. No dependency
  changed and no `expect(dead_code)` was added or removed; clippy is clean
  with and without test targets and for the core in release.
- 2026-12-16, task 1.1b, for the review (1.12 item 7). `generate` builds
  the text in a `Zeroizing<String>` sized before the first word goes in, so
  it never grows, and `Passphrase` wipes it on drop. Two things stay
  unwiped, and each gives the words of the passphrase: every draw (the two
  bytes `random_array` returns by value and the `u16` made from them, on the
  stack), and the `Vec<&'static str>` that `pick_words` returns (six
  pointers into the word list, on the heap, freed unwiped). `&str` has no
  `Zeroize`, so wiping that list needs unsafe code or another interface
  (indices in a `Zeroizing<Vec<u16>>`); the review decides. The list of
  7,776 words is public and needs no wiping.
- 2026-12-16, task 1.7: the plan's Step 2 named E0599 for `documents` and
  "cannot find type `DocumentId` in this scope". Rust 1.97 gives E0599 ("no
  method named `documents` found for struct `session::VaultSession` in the
  current scope") for `documents` and `verify`, and `unresolved imports`
  (E0432) for `DocumentId`, `DocumentStore` and `VerifyReport` in the two
  `pub use` lines; a name whose import failed raises no second error in the
  tests, which import `crate::vault::*`. The plan text now says so.
- 2026-12-16, task 1.7, choices the plan left open, each in the plan's text
  now. `put` checks `now` with `settings::time_text` in step 1, as
  `create_at` does, so a time with no RFC 3339 form is `io.failed op=time`
  before any file is written (no test: the other checks of `now` are pinned
  in 1.6b and 1.6c). `get` and `verify_all` also refuse, as
  `document.corrupt`, a row whose `vault_file` is not 32 lower-case hex
  digits and `.age` (a row cannot make the store read a file outside
  `vault/`) or whose `byte_len` differs from the decrypted content; the
  test `a_row_that_does_not_fit_its_file_is_refused` is added to the plan's
  list, and removing either check makes it fail (checked). The swapped-files
  test stores two contents of the same length, so that only the id inside
  the file can refuse them; removing the id check makes it fail (checked). A
  `document-key` row that is missing, not a blob or not UTF-8 is
  `database.failed code=-3` (`INTEGRITY`), and so is a key `seal_document`
  cannot parse; `open_document` gives `document.corrupt` for it, as the plan
  says of any failure there. A failure inside `age` while sealing (it cannot
  happen with one X25519 recipient writing to memory) is `io.failed
  op=seal_document`. `sweep_orphans` leaves folders alone, and a missing
  `vault/` holds nothing to remove (`Ok(0)`), so a vault that lost its empty
  `vault/` still opens; `put` then fails with `io.failed op=open`.
  `verify` runs `PRAGMA cipher_integrity_check` first: seen with SQLCipher
  4.20.0, it names a page whose check fails in a row ("HMAC verification
  failed for page 13"), where `integrity_check`, the plan's first, stops at
  that page with SQLite's own code 11, so a damaged page came back as
  `database.failed code=11` and not `code=-3` as the plan intends. The test
  `verify_finds_a_damaged_page` is added; with the plan's order it fails
  (checked). Removing step 10 from `unlock_with` makes the two sweep tests
  fail (checked).
- 2026-12-16, task 1.7: `db::INTEGRITY` lost its `expect(dead_code)`, as
  `verify` uses it. The test helper `rows` serves only the test that arms a
  fault and carries `#[cfg(debug_assertions)]`, so the core's tests build in
  release too. `git grep -n "allow(deprecated)" crates` still prints one line:
  `Identity::to_public` returns the deprecated `x25519::Recipient` but names
  no deprecated item in our code, and gives no warning. Clippy is clean with
  and without test targets, in debug and in release. No dependency changed.
  `fault::ALL_POINTS` now holds 10 points. Not run on a Mac: nothing new
  beyond the file write and folder flush of tasks 1.3b and 1.6a.
- 2026-12-16, task 1.7, for the review (1.12 item 7). The document key is
  read from SQLite's own memory (wiped by `cipher_memory_security`) straight
  into a `Zeroizing<String>` of its exact size, parsed into an
  `x25519::Identity` (whose `StaticSecret` is wiped on drop, `x25519-dalek`'s
  `zeroize` feature being on), and both are dropped when the operation ends.
  `age` keeps the file key, the header MAC key and the payload key in wiped
  buffers, wipes each plaintext chunk it buffers, and its `ChaCha20Poly1305`
  is the one locked with `zeroize`. `open_document` reads the plaintext into
  a `Zeroizing<Vec<u8>>` the size of the ciphertext, which never moves, and
  takes the 16-byte prefix off in place; the caller gets it wiped on drop.
  What stays (read in the sources that day): `Identity::from_str` makes the
  key's 32 bytes as an array and passes it by value to `StaticSecret::from`,
  a stack copy that reveals the document key, once per operation; the scalar
  arithmetic inside `x25519-dalek` (`to_public`, the shared secret) leaves
  its own stack copies; `age` derives the per-file keys with `hkdf` 0.13.0,
  which has no `zeroize` feature, so the pseudo-random key of each
  derivation stays on the stack (each reveals at most one document's
  content). Also:
  `age` draws the file key, the nonce and the ephemeral key with
  `UnwrapErr(SysRng)`, which panics if the operating system's randomness
  fails, so `put` can panic where the core's own draws return
  `system.random_unavailable` (as recorded for `Identity::generate` in
  1.6b). The review decides. (The stage 1 security review, finding F12:
  this stays; see the dated line for F4 and F12.)
- 2026-12-16, task 1.8a: the plan's Step 2 is right once the tests name the
  vault items they use. With `use crate::vault::*`, as the earlier test
  modules have it, `create` resolves to the vault's own `create` (E0061,
  "this function takes 4 arguments but 3 arguments were supplied"), and once
  `backup::create` exists the two globs make `create` ambiguous. The tests
  import `VaultId`, `VaultKind` and `VaultSession` by name; Step 2 then gives
  E0425 for `create`, `verify`, `list`, `describe_backup`, `snapshot_into`,
  `backup_due` and `manifest_canonical_bytes`, and E0433 for `Manifest`. The
  plan text now says so.
- 2026-12-16, task 1.8a: the plan's Files list did not name `session.rs`,
  but `create` and `verify` need the session's header and data key, which
  are private to it. `VaultSession::header` and `VaultSession::data_key` are
  added, `pub(super)` (task 1.9 reads the same). `pragma_rows` moves from
  `session.rs` to `db.rs` so that the backup's page checks share it, and
  `documents::is_document_file_name` becomes `pub(super)` so that the
  backup and the manifest accept only the file names `put` gives, with one
  definition. The `expect(dead_code)` on `Purpose::Backup` and
  `settings::set_last_backup_at` are removed: both are used now. The plan's
  Files list and Interfaces now say so.
- 2026-12-16, task 1.8a, choices the plan left open, each in the plan's text
  now: `Manifest` holds the values and a private `ManifestFile` is the file,
  as for the header; what "parse strictly" refuses (including a list without
  `croesus.db` or `vault.json`, so `verify_with_key` never makes `db::open`
  create a file); `write` checks `now` before anything is touched, leaves an
  existing destination's mode alone, refuses a row whose file name is not of
  the form `put` gives or whose file is missing or not a regular file as
  `document.corrupt`, and returns the verification's error even when the
  folder cannot be deleted; `verify_with_key` follows no link, compares the
  size before it reads a file, allows the folder `vault` beside
  `manifest.json`, and maps every failure of step 5 to `"database"` and of
  step 6 to `"identity"`; `list` sorts by the manifest's time, then by path.
  The plan's test `interrupted_backup_leaves_no_final_folder` now creates
  again one second later: in the same second the new folder takes the name
  of the one left behind, so removing the step that deletes `*.partial`
  folders went unseen (checked). The known-answer test also checks that the
  example file round-trips byte for byte. Four tests are added
  (`list_gives_describable_backups_oldest_first`,
  `the_inside_of_a_backup_is_checked_too`, `more_damage_is_named`,
  `a_damaged_vault_gives_no_backup`); removing any one of the checks of
  `verify_with_key` (the manifest's identity, `hmac`, `missing_file`,
  `size`, `hash`, `extra_file` inside and beside `vault/`, the page checks,
  the row check), step 1, step 2, the missing-file check of step 5 or the
  deletion of step 8 makes at least one test fail (checked). Removing only
  `cipher_integrity_check` does not: on a damaged page `integrity_check`
  then fails with SQLite's code 11, which step 5 also reports as
  `"database"`.
- 2026-12-16, task 1.8a, left open for stage 3 (task 3.12): `backup_due` is
  as the plan writes it, so a `last_backup_at` in the future (written while
  the clock was wrong) makes no backup due until 24 hours after it. Step 1 of
  `write` deletes every `Croesus-backup-*.partial` folder in the destination,
  also one that another vault is writing into the same destination at that
  moment.
- 2026-12-16, task 1.8a: no dependency changed. `fault::ALL_POINTS` now holds
  13 points. Clippy is clean with and without test targets, in debug and in
  release; the core's tests also build and pass in release, without the one
  that arms a fault. Not run on a Mac: nothing new beyond the file writes,
  renames and folder flushes of tasks 1.3b and 1.6a, except `VACUUM INTO`,
  which no step of this stage runs on a Mac (the review, 1.12, may add one
  to the Mac workflow).
- 2026-12-16, task 1.8a, for the review (1.12 item 7). The backup handles no
  plaintext: it copies the encrypted database (`VACUUM INTO`, inside SQLCipher
  with `cipher_memory_security` on), the header and the `age` files as they
  are. Its own keys are the backup and database sub-keys, each in a
  `SecretBytes`, and the HMAC state keyed with the first, which the `hmac`
  and `sha2` `zeroize` features wipe; opening the copy goes through
  `db::open`, whose key statement is a wiped buffer. The session's data key
  is only borrowed. Nothing new stays unwiped.
- 2026-12-16, task 1.8b: the plan's Step 2 named E0425 for all four missing
  names. Rust 1.97 gives E0425 ("cannot find function") for `restore` and
  `delete`, and E0433 ("cannot find type `Credential` in this scope") for
  `Credential` and `Previous`, which the tests name as paths
  (`Credential::Passphrase`, `Previous::None`). The plan text now says so.
- 2026-12-16, task 1.8b: the plan's Files list did not name `swap.rs`. The
  `expect(dead_code)` on `OldFolder::KeepAs` is removed, because restore is
  its first user outside tests (as the attribute said). The plan's Files
  list now names it.
- 2026-12-16, task 1.8b, choices the plan left open, each in the plan's text
  now (the paragraph "Where the plan was silent" under task 1.8b).
  `restore` checks `now` before step 1 reads anything; a backup's
  `vault.json` that is not a regular file is `"missing_file"`, as in
  `verify_with_key`; the header `verify_with_key` reads must equal the one
  step 1 opened (`"manifest"`), so the header installed is the one the
  credential opened. `Credential::open` (private) unwraps and runs the header
  check in steps 3 and 4 alike, so a present vault whose header fails its
  check is set aside, not backed up. Step 4 lets `header::load` fall back to
  `vault.json.prev`, as an unlock does, and refuses a missing `croesus.db`
  before `db::open` could make an empty one in the folder that is kept; it
  deletes the `*.partial` folders only when `<root>.snapshots` exists. Both
  locks are freed after the swap, the vault's own first. `delete` refuses a
  path that is not a folder, or is a link, as `"manifest"`, and inside it a
  link or a folder other than `vault` as `"extra_file"`; a backup missing
  some listed files can be deleted; the folder goes with
  `fsutil::remove_tree_marker_last(backup, "manifest.json")`, so a deletion
  cut short leaves a folder `delete` accepts again; the signature is not
  checked, because a backup from before a rotation no longer verifies and
  those are the backups rotation asks the owner to delete. The hook is
  `snapshot_before_upgrade` in `mod.rs`; `recover_at` shares step 8 and so
  takes the same snapshot before an upgrade; an injected fault inside the
  hook's `write` is `vault.upgrade_needs_backup`, as "every other error"
  says.
- 2026-12-16, task 1.8b, tests. Five are added to the plan's list
  (`restore_refusals_before_the_key_touch_nothing`,
  `restore_keeps_what_it_cannot_back_up_as_it_is`,
  `a_fault_while_the_present_state_is_backed_up_is_returned`,
  `delete_removes_only_a_backup_it_recognises`,
  `only_a_verified_snapshot_of_this_vault_counts_as_taken`); small
  additions to the plan's own: the report's vault id, key generation and
  time after a restore into an empty folder, `BackedUp` after a restore with
  the recovery key, no folder beside the root after a refused restore, and
  the folders `delete` refused still there. Removing any one of these makes
  at least one test fail (checked): the time check, the debug refusal of a
  real backup, `FolderNotEmpty`, the vault's own lock in step 2, the header
  check in `Credential::open`, the missing-database check, the exception for
  an injected fault, the deletion of `*.partial` folders, `BackupExists` for
  a set-aside name, `KeepAs`, the snapshot, its `BackupExists` rule (taken as
  passed or as failed), the log row, and each check of `delete`. Three rules
  have no test, because each needs a file to change during the restore and
  there is no failure point between the reads: the comparison of the two
  headers, the size and hash check of each copy in N, and the order of
  `delete`'s removal (manifest last).
- 2026-12-16, task 1.8b: no dependency changed. `fault::ALL_POINTS` now holds
  14 points. Clippy is clean with and without test targets, in debug and in
  release. The 30 backup tests pass in debug, and 26 in release, where the
  four that arm a fault are left out. Not run on a Mac: nothing new beyond
  the renames, folder flushes and `VACUUM INTO` of tasks 1.6a and 1.8a.
- 2026-12-16, task 1.8b, for the review (1.12 item 7). Restore handles no
  plaintext: it copies the backup's encrypted files as they are, and opens
  the present database only to copy it with `VACUUM INTO`. Key A and key B
  in `Credential::open`, both data keys and the database sub-key are
  `SecretBytes`, dropped inside `restore`; the passphrase is hashed through
  `derive_key_a`, as at unlock (twice when the present vault is backed up).
  Nothing new stays unwiped.
- 2026-12-16, task 1.9: the plan's Step 2 named E0425 for `rotate` and "the
  same kind of error" for `Rotated`. Rust 1.97 gives E0425 ("cannot find
  function `rotate` in this scope") and, for `Rotated`, which the tests use
  as a pattern, E0422 ("cannot find struct, variant or union type `Rotated`
  in this scope"). The plan text now says so.
- 2026-12-16, task 1.9: the plan's signature
  `rotate(..) -> Result<Rotated, RotateFailed>` fails `just lint`: the
  session inside `RotateFailed` makes the error at least 520 bytes, and
  clippy's `result_large_err` (on by default) refuses it. The workspace has
  no clippy allowance anywhere, so the error is boxed instead of the lint
  silenced: `rotate` returns `Result<Rotated, Box<RotateFailed>>`, and the
  fields of `RotateFailed` are as the plan writes them. The plan's tests
  read the same with the box (`failed.error`, `failed.session.unwrap()`,
  and `{failed:?}` printing `RotateFailed(vault.wrong_passphrase)`). Task
  1.10 receives the box. The plan's Interfaces now say so.
- 2026-12-16, task 1.9: the plan's Files list did not name `session.rs` or
  `documents.rs`. Step 8 needs the old database closed and its keys wiped
  while `vault.lock` stays held, and the session's fields are private to
  `session.rs`: `VaultSession::close_keeping_lock` (`pub(super)`) does that
  and hands the lock back, and `lock` now calls it. Step 6 needs the names
  and hashes `put` gives: `documents::new_file_name` (taken out of `put`)
  and `documents::sha256_hex` are now `pub(super)`. The plan's Files list
  and Interfaces now say so.
- 2026-12-16, task 1.9, choices the plan left open, each in the plan's text
  now (the paragraph "Where the plan was silent" under task 1.9). `now` is
  checked first, then the passphrase with `VaultSession::reauth_at` (the
  same hash and unwrap as step 1; the proof is dropped), and either refusal
  hands the session back. N is deleted marker last, as the repair deletes
  it. The new header starts from a copy of the old one, so the format stays
  too, and it is read back and checked before it is written, as in
  `create_at`; `cipher_version` is read from the new database, as in
  `create_at`. `export_rekeyed` reads the source's `user_version` first and
  detaches also after a failure. Each document is read with
  `DocumentStore::get`, so every check of `get` applies and a damaged
  document stops the rotation; the new files are written straight into
  `N/vault`. The `document-key` row is replaced with an `UPDATE` that must
  change one row, else `database.failed code=-3`: a vault without its
  document key is damaged and is not rotated (inserting a new key would hide
  the damage). Step 9 takes the new root's lock before it frees the old
  lock and the swap lock. Step 10 returns no error, like the sweep after
  `recover_at`: the rotation is done and its new recovery key must reach the
  caller, so a setting or folder that cannot be read adds nothing to
  `stale_backups`. A `key_generation` that cannot go up by 1 is
  `vault.header_corrupt field=key_generation`.
- 2026-12-16, task 1.9, tests. Four are added to the plan's list in
  `rotate.rs` (`a_time_with_no_rfc_3339_form_hands_the_session_back`,
  `rotation_keeps_the_rest_and_logs_it`,
  `stale_backups_are_this_vaults_older_ones`,
  `a_vault_without_its_document_key_is_not_rotated`) and one in `db.rs`
  (`export_rekeyed_gives_a_copy_under_the_new_key_only`). Small additions
  to the plan's own: `vault.json` unchanged and no `<root>.rotating` after a
  refusal, no `<root>.snapshots` made, the fault disarmed after each case.
  `rotation_keeps_the_rest_and_logs_it` also confirms what the plan records
  as seen: `sqlcipher_export` copies the document id counter (a deleted
  row's id is not handed out again), and with `user_version` set by hand
  the next unlock applies no migration. Removing any one of these makes at
  least one test fail (checked): the time check, the passphrase check, the
  deletion of N, setting `user_version`, the new document key, the
  identity, the `UPDATE`'s one-row check, the log row, the new file names,
  the key generation going up by 1, each filter of step 10 (vault id, lower
  key generation) and the listing of `<root>.snapshots`, the new root's
  lock, and the `DETACH`. Three have no test: the read-back of the new
  header (as in `create_at`), the four cipher settings of
  `EXPORT_SETTINGS` (SQLCipher 4.20.0's defaults have the same values, so
  the copy reads back the same without them), and the folder flushes. The
  swap lock is pinned by the plan's own test.
- 2026-12-16, task 1.9: no dependency changed. `fault::ALL_POINTS` now holds
  17 points, the number task 1.11a expects. Clippy is clean with and without
  test targets, in debug and in release. The 10 rotation tests pass in
  debug and 9 in release, where the one that arms a fault is left out; all
  177 core unit tests pass in debug, plus the ignored test that runs alone.
  Not run on a Mac: `ATTACH … KEY` and `sqlcipher_export` are new there
  (with the system's CommonCrypto as the provider); the review (1.12) may
  add a rotation to the Mac workflow, as for `VACUUM INTO`.
- 2026-12-16, task 1.9, for the review (1.12 item 7) and stage 3. Keys:
  the new data key, the database sub-key, key A and key B are
  `SecretBytes`; the new document key is the `Zeroizing<String>` of
  `new_document_key`, bound as a blob (SQLite copies it into memory that
  `cipher_memory_security` wipes, as at `create_at`); the `x'…'` text of
  `export_rekeyed` is a `Zeroizing<String>` of its final size, bound the
  same way; the new recovery key is a `RecoveryKey`; the old data key is
  wiped by `close_keeping_lock`. Each document's content is in the
  `Zeroizing<Vec<u8>>` that `get` returns, dropped once sealed, one document
  at a time. Nothing new stays unwiped, but rotation passes every document
  through the stack copies recorded for task 1.7 twice: `get` parses the
  old document key and `seal_document` the new one, once per document each.
  Also for the review and stage 3: the old folder is deleted with ordinary
  file removal, so its files (ciphertext under the old keys, whose header
  still opens with the same passphrase) stay on the disk until overwritten;
  `stale_backups` lists `Croesus-backup-*` folders only, not the
  `Croesus-replaced-*` folders a restore set aside in `<root>.snapshots`,
  which are whole vaults under older keys; and step 10 swallows a folder it
  cannot read, so an unplugged or unreadable destination shows no stale
  backups.
- 2026-12-16, review of tasks 1.1b to 1.9, backups inside the vault (task
  1.8a, with 1.8b and 1.9). `write` took any destination, and rotation and
  restore discard the old root whole (`OldFolder::Discard`): a backup made
  into `<root>/Backups` was deleted by the next rotation, which then listed
  no stale backup because the destination was gone, and a restore from it
  deleted the backup it restored from and every older one beside it. `write`
  now refuses, before anything is touched, a destination that is the root or
  lies inside it or inside `<root>.rotating`, `.old` or `.trash`:
  `backup.invalid reason=inside_vault`. Paths are compared after
  `fs::canonicalize` of their longest part that exists, the rest appended,
  so a link to the root is found (on a Mac, where temporary folders under
  `/var` lead to `/private/var`, both sides are resolved alike). A rest that
  holds a `..` after a folder not yet made is `reason=path`: `create_dir_all`
  follows it back up (before the fix `<tmp>/missing/../vault/Backups` wrote
  into the vault), and where it leads cannot be checked before the folders
  exist. `create`, the snapshot before an upgrade and restore's snapshot all
  go through `write`. `restore` refuses a backup inside the same four
  folders the same way, after the time check and before anything is read:
  one put there by hand would go with the old folder once the present state
  was backed up, and one in `.rotating` or `.old` would be deleted or moved
  by the repair of step 2. The reasons are new texts of `BackupInvalid`, not
  a new error variant. New tests `no_backup_is_written_inside_the_vault` and
  `restore_refuses_a_backup_inside_the_vault`; both failed before the fix
  (the backup was written into the root; the restore succeeded with
  `BackedUp`), and each fails when `.rotating` is left out of the four
  folders or the `..` rule is removed (checked).
- 2026-12-16, review of tasks 1.1b to 1.9, the snapshot before an upgrade
  (task 1.8b; decision 25 changed, problem 9 extended). The hook turned every
  failure of `write` into `vault.upgrade_needs_backup`, and `write` refuses a
  vault with one document file missing (`document.corrupt`) or altered
  (`backup.invalid reason=identity`): after any update that adds a migration,
  one damaged receipt would have locked the owner out of the whole vault in
  the new program, against decision 24 and problem 9. The hook now takes
  `document.corrupt`, and `backup.invalid` with the reason `database` or
  `identity`, as the vault's own content, and makes `backup::copy_whole`:
  `<root>.snapshots/Croesus-copy-<time>`, built as `….partial` with a private
  copy of every regular file in the root but `vault.lock` and of every
  regular file in `vault/`, flushed, renamed, and the folder flushed; then the
  upgrade goes ahead. The database file is copied as it is: the hook runs
  with no transaction open and the journal mode is `DELETE`, so the file is
  whole (the test compares every byte of the copy with the vault before the
  unlock, and the copy opens at the old `user_version`). A copy of that name
  already there, or any failure of the copy, is still
  `vault.upgrade_needs_backup`; an unlock a second later takes its own. Every
  other failure of `write` (of `<root>.snapshots` itself, or of the signed
  backup's own files) still refuses the upgrade. The name is not restore's
  `Croesus-replaced-`: the folder is a copy, not a folder a restore replaced,
  and a restore in the same second would otherwise meet
  `backup.already_exists`. `remove_partial_folders` (step 1 of `write`, step 4
  of `restore`) now also deletes `Croesus-copy-*.partial`. `backup::create`
  and `rotate` still refuse a damaged vault, as their steps say: a backup or a
  rotation would carry the damage under a new signature or new keys, and
  `verify` names it. Like the set-aside folders, the copies are not shown by
  `list`, cannot be removed with `delete` (its name check) and are not among
  a rotation's `stale_backups`, although after a rotation they are whole
  vaults under older keys; stage 3 (task 3.12) shows and removes them. New
  test `upgrade_of_a_damaged_vault_copies_it_whole_first`; it failed before
  the fix (`UpgradeNeedsBackup`), and fails when the copy keeps `vault.lock`,
  leaves a `*.partial` folder or takes a copy already there for its own
  (checked).
- 2026-12-16, review of tasks 1.1b to 1.9, flushing a new destination (task
  1.8a). Step 1 of `write` made a missing destination with
  `create_private_dir`, which flushes no parent, and nothing later flushed the
  folder above it: power lost after an upgrade committed could lose the entry
  of a new `<root>.snapshots`, and the first backup into a new destination
  could vanish after `last_backup_at` was written. The new
  `fsutil::create_private_dir_flushed` makes the folder and its missing
  parents, then flushes each folder it made into the folder that holds it,
  outermost first; `write` and `copy_whole` use it. Its test
  (`each_new_folder_is_flushed_into_the_folder_that_holds_it`) checks the
  list of folders it flushes; the flush itself cannot be seen from a test, as
  for the other folder flushes. Restore's set-aside folder was already
  covered by `swap::install`. Not changed, for the review of task 1.12:
  `create_at` (task 1.6b) makes `<root>.rotating` with `create_private_dir`,
  so where the folders above the root were missing, their entries are not
  flushed either.
- 2026-12-16, review of tasks 1.1b to 1.9, restoring with the recovery key
  (task 1.8b, with 1.10; problem 19). `restore` installs the backup's
  `vault.json` unchanged, so the recovery key typed still opened the vault
  afterwards, and nothing in the report or in task 1.10's command led to
  `recover`, against design 9.2 ("using it forces a new passphrase and issues
  a new recovery key"). Both of the review's options are taken:
  `RestoreReport` gains `needs_recover` (true exactly when the credential was
  the recovery key), so that every caller sees it, stage 3's included; and
  task 1.10's `croesus vault restore --recovery-key` now reads the new
  passphrase (or takes `--generate`) and checks it before it restores, then
  goes on to `recover` and prints the new key, with a new test
  `restore_with_the_recovery_key_recovers`; its rule 2 also asks for a
  terminal on standard output for a real vault, because a new recovery key is
  printed. Decision 29 says so (task 1.10 copies it here). The core does not
  run `recover` inside `restore`: `Credential` would have to carry the new
  passphrase, and a failure after the swap would leave a restore whose report
  never reached the caller. `restore_with_a_recovery_key_then_recover` now
  checks `needs_recover`, and that after `recover_at` the old key and the old
  passphrase open nothing; it failed before the fix (no such field).
- 2026-12-16, review of tasks 1.1b to 1.9: no dependency changed, and no
  finding was reported for tasks 1.1b and 1.7. `fault::ALL_POINTS` is
  unchanged (17 points). Clippy is clean with and without test targets, in
  debug and in release. Not run on a Mac: nothing new beyond
  `fs::canonicalize` and the file copies, renames and folder flushes of tasks
  1.3b, 1.6a and 1.8a.
- 2026-12-16, task 1.10, corrections to the plan's text. (1) Stage 0's test
  `argument_that_is_not_text_exits_2_without_echoing_it` (added on
  2026-12-16, after the stage plan was written) was left out of the task:
  `clap` 4.6.10 alone answers the argument `--` 0xFF `x` with `error:
  unexpected argument '--\u{FFFD}x' found`, the argument echoed with its byte
  replaced. `main` keeps stage 0's check in front of `clap` and answers with
  `clap`'s own `ErrorKind::InvalidUtf8` error, which names no argument (exit
  status 2; since findings F10 and F34 printed as every usage error is, see
  the dated line for them); the test's last assertion now expects that text (Step 1 and
  Step 3 item 1 say so). (2) Step 2: `cargo test -p croesus-cli` stops once
  `vault_cli` fails and never runs `version`; the plan now says
  `--no-fail-fast`. (3) The three tests that run `self-check` carry
  `#[cfg(debug_assertions)]`, as the command does, so that a release test
  run passes too (`cargo test --release -p croesus-cli`: 16 and 4 tests).
- 2026-12-16, task 1.10, a test added: the soft core-file limit is already 0
  on the cloud machine (hard: unlimited), so `memory_dumps_are_off` passed
  with `harden_process` left out of `main` (checked). The new test
  `memory_dumps_are_off_when_the_start_allows_them` starts the binary from a
  shell that first raises the soft limit to the hard one; without
  `harden_process` it failed (`18446744073709551615`), with it it passes.
  Where the hard limit is 0 it shows nothing, and nothing can be dumped.
- 2026-12-16, task 1.10, two choices the plan left open, each pinned by a
  test that failed when the choice was undone (checked). `restore` checks the
  rules also for the vault at `--dir` when `vault::peek` reads one there: the
  same passphrase or recovery key opens it to back it up, so restoring over a
  real vault is "against a real vault" (design 9.7); a sixth case in
  `stdin_passphrase_is_refused_for_a_real_vault` (without the check a debug
  build answered `vault.real_vault_in_dev_build` from the core, and a release
  build would have tried the line from standard input on the real vault).
  `backup` stores `--to` made absolute with `std::path::absolute` (no link is
  resolved): a relative path stored in the vault would name another folder to
  a run started elsewhere, and rotation would then list no stale backup
  there; new test `a_relative_backup_destination_is_stored_absolute`.
- 2026-12-16, task 1.10, behaviour the plan's text does not spell out. A
  failing `harden_process` stops `croesus` with `error: io.failed
  op=setrlimit …` and status 1 before anything else, `--version` included.
  `create` checks the new passphrase's strength before it calibrates (which
  takes seconds). A recovery key is parsed as soon as it is read, so a
  mistyped group is named before the new passphrase is asked for. From
  `rpassword`, "unexpected end of file" (Ctrl-D at an empty prompt) is
  `cli.input_ended` and any other error (no `/dev/tty`) `cli.no_terminal`. A
  line of standard input that is not UTF-8 is `io.failed op=read_input
  kind=InvalidData`; standard output that cannot be written is `io.failed
  op=write_output`, and the vault commands do not panic on it. On failure, `rotate`
  drops the session `RotateFailed` hands back, which locks the vault.
- 2026-12-16, task 1.10, for the review (1.12 item 7): what `croesus` leaves
  unwiped. The standard library's buffer of standard input (8 KiB) keeps the
  last lines read until the process ends: passphrases given with
  `--passphrase-stdin` (invented vaults only) and a recovery key typed
  visibly (any vault). Each line is read into a `Zeroizing<String>` with
  1,024 bytes reserved; a longer line grows it and leaves the shorter buffer
  unwiped. The standard library's line buffer of standard output keeps the
  last line printed, which may be a new recovery key or a generated
  passphrase; such a line is written in parts, so no other string holds it,
  and `RecoveryKey::to_display` is wrapped in `Zeroizing` at once.
  `rpassword` 7.5.5 has no wiping feature. Read in its source
  (`src/lib.rs`, `src/unix.rs`, `src/feedback.rs`, `src/utf8.rs`, and
  `rtoolbox` 0.0.6 `src/safe_string.rs`): it reads one byte at a time from
  `/dev/tty` with no buffer of its own, in raw mode, and collects the
  characters in `rtoolbox`'s `SafeString`, which wipes its last buffer on
  drop; but that string starts empty and each time it grows while the
  passphrase is typed the old buffer is freed unwiped, a character of more
  than one byte passes through a small `Vec` that is not wiped, and Ctrl-W
  copies the text with `to_string`. The returned `String` is moved into a
  `Zeroizing` at once. The two entries of a new passphrase are compared as
  text, not in constant time: both come from the same person at the same
  moment. `clap` sees no secret: none is an argument. (Unless the owner
  types one in the wrong place; since findings F10 and F34 no usage error
  repeats what was typed.)
- 2026-12-16, task 1.10, for the review and stage 3. `croesus` reads the
  kind with `vault::peek` and repairs nothing before its rules are checked:
  a vault whose root folder is missing after an interrupted swap (only
  `<root>.old` and `<root>.rotating` beside it) is `vault.not_found` to
  `croesus` until a program that unlocks through the core repairs it.
  (Corrected by the review of tasks 1.10 to 1.11b: not so for `restore`,
  which repairs and goes on; see the dated lines.) The
  kind `peek` reads is unproven, but it is bound into both wraps: a real
  header edited to say "invented" lets `--passphrase-stdin` read a line,
  and the unlock then fails. `croesus --help` lists `self-check` in a debug
  build only.
- 2026-12-16, task 1.10: the vault code gains only `process.rs` and its two
  lines in `mod.rs`; the dependencies are in note 0011. Clippy is clean with
  and without test targets, in debug and in release; `vault_cli` (19 tests)
  and `version` (4) pass in debug, 16 and 4 in release. Not run on a Mac:
  the prompt on `/dev/tty` and `setrlimit` there; the Mac workflow's
  `just test` runs `vault_cli` at its next run.
- 2026-12-16, task 1.11a: `crates/cli/tests/vault_leak.rs` and
  `crates/core/tests/vault_interruption.rs` passed on their first run, with
  no change to the vault code. The fault matrix arms 16 points under 24
  operations (each `swap.*` point under `create_at`, `restore` and `rotate`)
  in about 12 seconds; the marker search runs the whole cycle in about 7
  seconds. Planting `MARKERS[0]` in `tmp/note.txt` from the seeding child
  made `no_marker_reaches_disk_in_plain_form` fail naming that file, as
  Step 4 asks; the line was removed. After the cycle the temporary and home
  folders were empty, and the work folder held the vault, the backup and the
  backup that restore kept in `<root>.snapshots/`, none with a needle.
- 2026-12-16, task 1.11a, corrections to the plan's text. The operation under
  test runs at T0 + 1 minute: the set-up's backup is made at T0, and
  `backup::create` at T0 would stop at `backup.already_exists` (the folder
  name is the second) before any `backup.*` point. Checks added to the plan's list, each
  stricter than the text: the marker search also finds the log row with
  `MARKERS[1]`, and the seeding child must report one passed test; the fault
  matrix accepts `P2` only after an interrupted passphrase change, requires
  the injected error to name the armed point, and requires `vault/` to hold
  exactly the two documents (the file an interrupted `put` wrote is swept).
  Not checked, as the plan says: an interrupted `backup::create` leaves its
  `*.partial` folder in the destination, outside the root, which the next
  backup there deletes (task 1.8a, `interrupted_backup_leaves_no_final_folder`).
- 2026-12-16, task 1.11b, corrections to the plan's text. (1) Stage 0's tests
  `argument_that_is_not_text_exits_2_without_echoing_it` and
  `empty_out_folder_exits_2_and_writes_nothing` (`crates/fixturegen/tests/determinism.rs`)
  and `readme_ends_with_exactly_one_line_feed` (`tree.rs`) were left out of
  the task: they pinned the old usage line and the README's old last point.
  They now expect `usage: croesus-fixturegen [vault-fixture] --out <folder>`
  and the README's new last point; the Files block names `determinism.rs` and
  `readme.md`, and Step 3 item 1 says so. (2) Step 2: `cargo test -p
  croesus-fixturegen` stops once the unit tests fail and never runs
  `tests/vault_fixture.rs`; the plan now says `--no-fail-fast`, as task 1.10
  found for `croesus-cli`. (3) `copy_of` in `crates/core/tests/vault_fixture.rs`
  returns the temporary folder with the path, so the folder lives until the
  test ends and is then deleted (a bare path would outlive its folder or
  leave it behind); the plan's Step 1 code now shows it. (4) The Linux job
  of the Mac workflow installs the Rust toolchain first, as `ci.yml` does
  (note 0012). (5) Step 4 is split: the runs on this machine, and the two
  workflow jobs, which the builder starts after the push.
- 2026-12-16, task 1.11b, choices the plan left open. `make`'s error line for
  a core error is its `Display` (the code and its field names, decision 3),
  and for its own file operations the same form (`io.failed op=remove_lock
  kind=…`); `main` prints either after `croesus-fixturegen: `. `make` takes
  the root as `VaultPaths` keeps it (no trailing separator), so
  `<out>.swap.lock` and `<out>.recovery-key.txt` are the names the core
  uses; it writes the key file with `create_new`. `vault-fixture --out ""`
  is refused with the usage line, like `--out ""`. `kept_entries` refuses a
  link, any other kind of file and a name the manifest cannot hold as it is
  (`"`, `\`, a control character, or not UTF-8), rather than leaving it out.
  `manifest::render` is compiled for tests only, because `write_tree` now
  renders the generated and the kept entries together.
- 2026-12-16, task 1.11b, checks added beyond the plan's list, each
  stricter: the generator test also requires the second run's standard
  error to be exactly `croesus-fixturegen: <out> already exists`, and `vault-fixture
  --out ""` to exit 2 with the usage line; `kept_vault_files_are_listed_and_left_alone`
  also checks that no generated path is at or under a `KEPT` path and that
  `x.age` and the key file are left as they were. `just fixtures-check`
  was seen to fail once on a vault file with one byte added and once on a
  stray `fixtures/vault-v1.swap.lock`; the fixture was then put back from a
  copy and compared equal to it, byte for byte. It was made once and not
  made again.
- 2026-12-16, task 1.11b: no vault code changed. The fixture was made with
  the core's public interface; its tests (`vault_fixture.rs`, 3 tests;
  `vault_versions.rs`, 2 tests) passed on their first run once it existed.
- 2026-12-16, review of tasks 1.10 to 1.11b, a real vault left in
  `<root>.old` by an interrupted swap (task 1.10; blocker). `croesus`
  checked the rules only for the kind `vault::peek` read at `--dir`. A swap
  cut short after `swap.old_renamed` leaves no root and the vault it was
  replacing in `<root>.old`; `restore` then checked no rule for it, and
  `backup::restore` repaired (moving it back) and tried the line read from
  standard input on it. Seen with the release binary on an invented vault
  whose header was edited to say "real": `printf … | croesus vault restore
  --passphrase-stdin --dir v --from <backup>` answered
  `cli.passphrase_stdin_real_vault` with `v` in place, and after `mv v
  v.old` restored and set the "real" vault aside, exit status 0; a debug
  build was stopped only by the core (`vault.real_vault_in_dev_build`). The
  review's finding named `restore`; the same gap was seen for the commands
  that unlock, in the other state a cut-short swap leaves (the new folder in
  place with `COMPLETE`, the old one in `<root>.old`): `peek` read the new,
  invented header, and the unlock's repair rolled back to the real vault
  before trying the line (release: `vault.wrong_passphrase` from the edited
  header). Every command but `create` now checks the rules once more for the
  vault in `<root>.old` when `peek` reads one there (`check_left_by_a_swap`
  in `vault_cmd.rs`; the name is the core's `swap::OLD`, the folder its
  debug-build guard also reads). `create` is left out: the vault it makes
  is new, and `create_at` stops at `vault.already_exists` once its repair
  has moved the old folder back, before the passphrase read opens or wraps
  anything (seen with the release binary). Where the root
  holds no vault, the commands other than `restore` still answer
  `vault.not_found` before reading a secret, as the line above says. New
  test `rules_hold_for_a_vault_left_beside_by_an_interrupted_swap` (both
  states; it failed before the fix with `vault.real_vault_in_dev_build`,
  and runs in release too, where only this check passes it); the plan's
  rule text, Step 1, decision 29 and review item 17 say the same. Seen
  after the fix with the release binary: both states refused with
  `cli.passphrase_stdin_real_vault`, nothing moved.
- 2026-12-16, review of tasks 1.10 to 1.11b, rule 2 was half tested (task
  1.10; major). Every test runs the binary with standard output on a pipe,
  so for `recover` and `restore --recovery-key` the half about standard
  output already refused and the half about standard input never decided a
  result, and no test ran `rotate` on a real vault without
  `--passphrase-stdin`. The rules are now decided by `rules(action, kind,
  passphrase_stdin, Terminals { stdin, stdout })`, which reads nothing;
  `check_rules` passes it this process's terminals. New unit test
  `each_rule_for_a_real_vault_holds_whatever_the_terminals` in
  `vault_cmd.rs` (every action, four terminal states, both kinds, with and
  without `--passphrase-stdin`); `real_vault_limits` also runs `rotate`
  (`cli.recovery_key_needs_terminal`; `cli.no_terminal` with `Rotate`
  taken out of the rule, checked), and its comment no longer says standard
  input decides the restore case. Taking the standard-input half out of the
  rule now fails the unit test (checked). A run with standard output on a
  pseudo-terminal (`script`) was not chosen: `script` takes other arguments
  on a Mac, where the same tests run. `vault_cli` has 20 tests in debug and
  17 in release; the binary's unit tests 1.
- 2026-12-16, review of tasks 1.10 to 1.11b, the plan's task 1.11b (minor).
  Step 3 was ticked, but its item 5 still said to start the Mac workflow,
  which has not been done. That sentence and the question for the owner
  moved into the unticked "Step 4, on the Mac".
- 2026-12-16, review of tasks 1.10 to 1.11b: no vault code and no
  dependency changed; only `crates/cli` and the documents. Clippy is clean
  with and without test targets.
- 2026-12-17, the second Mac run of task 1.11b (run 49937831987, commit
  f4d351b): `stdin_passphrase_is_refused_for_a_real_vault` failed once with
  `InUse` when `backup_of` unlocked a vault that `new_vault` had just
  locked. The first Mac run had passed it. The same failure appeared on
  Linux in 20 of 25 runs of `vault_cli` with 32 test threads, in several
  tests. Cause: while one test thread starts a program, the new process
  holds a copy of every open file of the test process until the program
  has started (Rust opens files close-on-exec, so the copy goes then). A
  vault lock that another test thread closes in that moment stays held by
  the copy, and an unlock right after it gets `vault.in_use`. The vault
  code is right: the lock is still held, only by a moment's copy. The
  tests now share a guard, `common::no_program_starting`. `run_with` holds
  it while it starts `croesus`, and `new_vault`, `backup_of` and the two
  tests that open a vault in the test process hold it around that work.
  With the guard: 0 failures in 25 runs at 32 threads, and 0 in 10 runs of
  `vault_leak` and the generator's tests at 16. The core starts no
  programs (the network guard refuses it outside `crates/core/src/net/`),
  so a real vault does not meet this. For stage 3: if the app ever starts
  another program from its own process while it locks a vault, unlocking
  again at once can give `vault.in_use` for a moment.
- 2026-12-17, stage 1 security review, finding F5 (item 7; major): a move
  left the key behind. `SecretBytes` held its bytes inline, so every move of
  a key, a `RecoveryKey` or a `VaultSession` (returned from `unlock_at`,
  passed by value to `rotate`, put in `Rotated` or in the command-line
  tool's tuple) left a copy of the 32 bytes in the place it moved from,
  which neither `lock` nor the drop wiped. The line above for the review of
  tasks 1.1a to 1.4 said keys move "only on return"; that was not so, and
  its last sentence no longer holds. `SecretBytes` now keeps its bytes in
  one heap buffer (`Box<[u8; N]>`) allocated holding zeros and filled in
  place by `random`, `from_slice` and `from_array` (which also wipes its own
  copy of the array it is given), so a move copies only the address and the
  derived drop wipes the one buffer. The buffer's `Zeroize` is written by
  hand (the array's own, on the boxed array; `zeroize` has none for
  `Box<[u8; N]>`); the `ZeroizeOnDrop` of `SecretBytes` is still derived.
  New test `moving_a_secret_copies_no_key_byte` in `secret.rs` (the type is
  one address wide; moving a key and a recovery key into a box keeps the
  address of their bytes); it failed before with `left: 32, right: 8`.
- 2026-12-17, stage 1 security review, findings F13 and F20 (item 12;
  major): a swap or a repair cut short between two renames (only
  `<root>.old`, with `<root>.rotating` or an empty root or nothing beside
  it) left an intact vault that every command but `restore` answered with
  `vault.not_found`, because `checked_paths` stopped at `vault::peek` of the
  root before the core's unlock, whose repair moves the vault back, was
  reached. The line above for task 1.10 said this would last until "a
  program that unlocks through the core repairs it"; in stage 1 `croesus`
  is the only such program, and plan item 12 asks that `croesus vault
  verify` pass after an abrupt stop. Now, when `peek` of the root says
  `vault.not_found` and `peek` of `<root>.old` reads a header, the rules for
  that vault alone decide and the command goes on to the core, which
  repairs before it tries the secret. `test-recovery` still answers
  `vault.not_found` there: `test_recovery_key` takes no lock and repairs
  nothing, and any other command puts the vault back first. New test
  `a_vault_left_in_dir_old_is_put_back_by_the_next_command` in
  `vault_cli.rs` (debug builds only: it arms `swap.old_renamed` in a
  rotation through the core; then an empty root beside `.old`, and `.old`
  alone with `backup` and `rotate`); it failed before with
  `error: vault.not_found`. `rules_hold_for_a_vault_left_beside_by_an_interrupted_swap`
  now expects `verify` and `rotate` there to be refused by the rules for the
  real vault in `.old` (`cli.passphrase_stdin_real_vault`) instead of
  `vault.not_found`.
- 2026-12-17, stage 1 security review, finding F14 (item 16; major): a
  damaged database page gave "verified" backups holding zeros. SQLCipher
  4.20.0 reads a page whose check fails as zeros, without an error, and
  then refuses writes on that connection (`database.failed code=8`);
  `VACUUM INTO` copied the zeros, and `write` checked only the copy, which
  is whole. So `backup::create` left a backup folder that `list` showed and
  that restored with the zeros, and a restore over the damaged vault took
  such a backup of it (`Previous::BackedUp`) and deleted the original,
  against decision 24 and plan item 16. `write` now runs
  `PRAGMA cipher_integrity_check` on the source connection after
  `refuse_inside_vault` and before anything is touched; a row is
  `BackupInvalid { reason: "database" }`. Restore then sets the folder
  aside whole, and the backup before an upgrade becomes the whole copy
  (`copy_whole`), as for any vault that cannot be signed. The check reads
  the file's pages itself (`sqlite3OsRead`), not through the connection's
  page cache, so it does not itself make the connection refuse writes. It
  reads the whole database once more per backup. New test
  `a_damaged_database_page_is_never_copied_into_a_backup` in `backup.rs` (a
  20,000-byte blob, one bit flipped in the last page, which it uses;
  `create` must fail with `"database"` and make no folder, and a restore
  must set the damaged folder aside with its bytes); it failed before with
  `Err(Database { code: 8 })`. The plan's task 1.8a step 1 and problem 11
  say the same.
- 2026-12-17, stage 1 security review, findings F15 and F28 (item 15;
  major): rotation listed only `Croesus-backup-*` folders. A vault folder a
  restore set aside (`Croesus-replaced-*`), a whole copy taken before an
  upgrade (`Croesus-copy-*`) and a backup stopped before its final rename
  (`….partial`) all hold a header and still open with the old passphrase or
  recovery key, yet were not listed, and `delete` refused their names. The
  lines above for task 1.9 and for the review of tasks 1.1b to 1.9 left
  them to stage 3 (task 3.12), which `docs/plan.md` did not say. New
  `backup::copies_in` lists every folder in a folder whose name this module
  gives (`CopyKind`: `Backup`, `Unfinished`, `SetAside`, `WholeCopy`) and
  whose header loads, oldest first by the time in its name; rotation's
  step 10 uses it, and `StaleBackup` gains `kind`. `delete` now accepts
  every such name: a backup as before; any other folder must hold a header
  of this vault and only a vault folder's own files (`"extra_file"`
  otherwise, so a file of the owner's is never deleted; a document file
  ending `.partial`, which an interrupted `put` leaves until the next
  unlock, and the Finder's `.DS_Store` are allowed), and is removed with
  the header file it loaded from last. `croesus vault rotate` prints
  "delete old copy: <path>" for those that are not backups. `list` is
  unchanged (backups only). F28 also showed that `croesus vault backup`
  stored `--to` as the destination only after the backup's copy of the
  database was taken, so a vault restored from its first backup did not
  know the destination and rotation did not look there: the destination is
  now stored first. `docs/plan.md` task 3.12 now says the app does the same
  and shows the list with a way to delete each. Still so: an unplugged
  destination lists nothing, and the folder a swap discards is deleted with
  ordinary file removal. New tests `every_older_copy_of_this_vault_is_listed`
  in `rotate.rs` (it failed before: only the backup was listed),
  `rotate_names_a_vault_folder_a_restore_set_aside` (it failed before: no
  line named the set-aside folder) and
  `rotate_after_restoring_a_first_backup_lists_it` (it failed before: only
  the snapshot was listed) in `vault_cli.rs`.
- 2026-12-17, stage 1 security review, findings F19 and F26 (major): a
  vault folder that is a symbolic link. The swap renames the root's own
  name, so `install` renamed the link to `<root>.old` and then to
  `<root>.trash`, and `remove_tree_marker_last` read through the link and
  emptied the folder it pointed to, then failed on the link with
  `io.failed op=remove_dir kind=NotADirectory`. This came after the
  commit: create and rotation returned that error instead of the new
  recovery key, and repair row 1 failed the same way at every later
  unlock until the link was deleted by hand. New `swap::refuse_links`:
  the root, `<root>.old`, `<root>.rotating` or `<root>.trash` that is a
  link is refused with the new code `vault.folder_unusable reason=link`
  (`Error::FolderUnusable`, the 33rd code), before anything is read
  through it or any lock taken. `create_at`, `unlock_with`, `recover_at`,
  `test_recovery_key`, `peek` (so the command-line tool refuses before it
  asks for a secret), `backup::restore` and `repair_interrupted` call it
  first. Refused, not resolved: resolving the link would make the session's
  paths differ from the caller's, and the app chooses the folder (stage 3,
  task 3.4, now says so). `remove_tree_marker_last` removes a `dir` that is
  itself a link as a link and never reads through it, so a vault already
  left in that state repairs. A link in a folder above the root changes
  nothing, as every rename is made beside the root. Not done: the finding
  also proposed treating failures in the clean-up after the commit as
  non-fatal; with links refused, no cause the review found remains, and
  problem 16 already records what such a failure leaves. New tests
  `a_root_that_is_a_link_is_refused_before_anything_is_touched` in
  `swap.rs` (it failed before: unlock through the link succeeded),
  `a_link_to_delete_is_removed_and_not_followed` in `fsutil.rs` (it failed
  before with `Io { op: "remove_dir", kind: NotADirectory }`) and
  `rotate_through_a_link_is_refused` in `vault_cli.rs` (it failed before
  with `error: io.failed op=remove_dir kind=NotADirectory`).
- 2026-12-17, stage 1 security review, findings F25 and F30 (minor): a
  root given as `.` (`croesus vault … --dir .` inside the vault's folder)
  or ending in `..`. `VaultPaths` keeps such a last part, and every name
  the swap makes beside the root is the root with a suffix, so they lay
  inside the vault: `..swap.lock` after a `verify`, a whole re-keyed
  `..rotating` after a `rotate` that then failed with `io.failed op=rename
  kind=ResourceBusy`, and `..snapshots` after a `restore`. `swap::refuse_links`
  is renamed `swap::refuse_unusable` and first refuses a root whose
  `file_name()` is `None` (`.`, `..`, `/`, an empty path) with
  `vault.folder_unusable reason=name`, before anything is read; the same
  seven functions call it first. Refused, not made absolute: a path ending
  in `..` cannot be shortened without reading links, and the app passes a
  folder it chose. New tests
  `a_root_without_a_name_is_refused_before_anything_is_touched` in
  `swap.rs` (it failed before: unlock through `<root>/sub/..` succeeded)
  and `a_folder_given_as_dot_is_refused` in `vault_cli.rs` (it failed
  before: `verify --dir .` printed `vault ok` and left `..swap.lock`).
- 2026-12-17, stage 1 security review, finding F29 (minor): the repair
  acted on any folder with one of the swap's names. A folder of the
  owner's named `<root>.trash` or `<root>.rotating` was deleted at the next
  unlock (row 1, row 5, and rotation's step 3), one named `<root>.old`
  beside an absent root was moved into its place (row 3), and a copy kept
  as `<root>.old` gave `vault.repair_unclear` with no hint (row 4). Now
  `repair_siblings` first checks each folder it would delete or move (T, N,
  O, and R when it holds `COMPLETE` beside an O) with
  `swap::holds_only_vault_files`, the check `backup::delete` used (moved
  from `backup.rs`): only a vault folder's own files, `vault/` with
  document files (also `….partial`) and the Finder's `.DS_Store`; a link
  or a file in the folder's place fails. The first that fails is
  `vault.repair_unclear folder=<trash|rotating|old|root>` (`RepairUnclear`
  gains the field), with nothing changed; row 4 names `old`. Rotation's
  step 3 does the same for a `<root>.rotating` that appears after the
  unlock. Not done: the finding's suggested record of the swap's own state
  beside the root, which would change every swap and the fault matrix for
  a minor finding. Still so, and accepted: an exact copy of the vault kept
  under `<root>.trash` or `<root>.rotating` holds only vault files and is
  deleted; and a swap interrupted while the vault folder held a file of
  the owner's now stops at the repair, naming the folder, until that file
  is moved (since finding F18, reopened, rotation refuses such a folder
  before it starts, so only a restore cut short can leave it so).
  `docs/plan.md` section 5.4 tells later stages to add any new
  file in the vault folder to the list. The swap tests `interrupted_swap_ends_old_or_new`
  and `repair_finishes_a_roll_back_that_was_cut_short` now put
  `croesus.db` where they put `g`, and `rotation_keeps_the_rest_and_logs_it`
  leaves a database and a document file in `<root>.rotating` where it left
  `stray`; their assertions are unchanged. New tests
  `repair_touches_no_folder_it_did_not_make` in `swap.rs` (it failed
  before: the owner's `<root>.trash` was deleted, `Ok(FinishedCleanup)`)
  and `rotation_deletes_no_staged_folder_it_did_not_make` in `rotate.rs`
  (it failed before: rotation succeeded and deleted the folder).
- 2026-12-17, stage 1 security review, finding F21 (minor):
  `swap::refuse_real_in_debug` read the headers of the root and
  `<root>.old` only. A create or a restore into an empty folder stopped
  before its rename leaves a vault in `<root>.rotating` alone; when it was
  real, a debug build's unlock, create, restore or repair took the swap
  lock and repair row 5 deleted it. Nothing committed was lost, but debug
  builds must refuse real vaults before touching them. The guard now reads
  the header of `<root>.rotating` as well. A staged folder whose header was
  not yet written is not refused: its database is encrypted, nothing in it
  was committed, and the root or `<root>.old`, when present, decides. New
  case in `a_debug_build_repairs_nothing_in_a_real_vault` (`swap.rs`): a
  real header alone in `<root>.rotating`; it failed before
  (`repair_interrupted` deleted the folder).
- 2026-12-17, stage 1 security review, finding F32 (minor):
  `swap::refuse_real_in_debug` let through a vault whose header did not
  load, so a debug build's restore set such a vault aside, and its unlock
  and repair took the locks and removed `vault.json.new` or `COMPLETE`
  inside it before the load failed. A real vault in that state cannot be
  told from an invented one. The guard now fails closed: when the root or
  `<root>.old` holds a vault (`holds_vault`), or `<root>.rotating` holds
  `vault.json` or `vault.json.prev`, and the header does not load, it
  returns that load's error unchanged (`HeaderCorrupt`, or `NotFound` for
  a database with no header) before anything is touched. The finding's
  `RealVaultInDevBuild` or a new code was not used: the vault is not known
  to be real, and the header's own code says what is wrong with it. A
  `<root>.rotating` with no header file is still let through, as F21
  recorded. Release builds are unchanged. New test
  `a_debug_build_touches_no_vault_whose_header_does_not_load`
  (`backup.rs`); it failed before (restore returned `Ok` with the vault set
  aside under `Croesus-replaced-…`).
- 2026-12-17, stage 1 security review, finding F22 (minor): a debug
  `croesus` applied only the design 9.7 rules, which let `verify`,
  `backup`, `rotate`, `recover`, `restore` and `create` without
  `--invented` go on for a real vault, so it read the passphrase or
  recovery key (and `create` read a new passphrase and calibrated) before
  the core's guard refused. Nothing was opened, but a development build
  should never take a real secret. `rules` in `crates/cli/src/vault_cmd.rs`
  gains a fourth rule: in a debug build (`check_rules` passes
  `cfg!(debug_assertions)`), any action on a real vault that rules 1 to 3
  let through is `vault.real_vault_in_dev_build`, before any secret is
  read. It comes last so that rules 1 to 3 give the same codes as in a
  release build, which the tests of the binary check. New test
  `a_debug_build_refuses_a_real_vault_before_any_secret_is_read`
  (`vault_cmd.rs`); it failed before (`ok` for `Open`).
  `each_rule_for_a_real_vault_holds_whatever_the_terminals` now checks
  both builds.
- 2026-12-17, stage 1 security review, finding F27 (major): the Mac's
  Finder leaves `.DS_Store` in a folder it has shown, and a backup holding
  one, in its root or in `vault/`, was refused as `extra_file` by verify,
  restore and delete, so a backup the owner had looked at on an external
  drive could be neither restored nor deleted. `holds_only_listed`
  (`backup.rs`) now accepts the regular file `.DS_Store`
  (`swap::FINDER_FILE`) in both folders. Restore copies only the files
  the manifest lists, so it never reaches the vault; delete removes it
  with the rest. AppleDouble `._` files, which the finding thought a Mac
  probably writes on a drive formatted FAT or exFAT, are still refused:
  which names appear there has not been seen on a Mac, so the owner checks
  it before task 3.12 (`docs/plan.md` section 8, check 18). New test
  `a_backup_the_finder_has_shown_restores_and_deletes` (`backup.rs`); it
  failed before (`BackupInvalid { reason: "extra_file" }` from `verify`).
- 2026-12-17, stage 1 security review, finding F18 (minor): a restore
  whose present vault opened with the credential backed it up and then
  deleted the folder whole, but a backup holds only the database, the
  header and the documents, so any other file in the vault folder was
  lost. Restore step 4 now keeps the folder whole
  (`Previous::SetAside`, `<root>.snapshots/Croesus-replaced-<time>`),
  without trying a backup, when it holds anything but a vault folder's
  own files (`swap::holds_only_vault_files`). An interruption between
  the swap's two renames still leaves `<root>.old` holding that file,
  which the repair refuses as `vault.repair_unclear` (finding F29), as
  it did before. Rotation still discards the old folder whole: its old
  keys must not survive, and `docs/plan.md` section 5 says the vault
  folder holds only the files stage 1 puts there. (Corrected by the stage
  1 security review, finding F18, reopened: neither reason holds, and
  rotation now refuses such a folder; see the dated line for F18,
  reopened.) New test
  `restore_keeps_a_file_that_is_not_the_vaults_own` (`backup.rs`); it
  failed before (`Previous::BackedUp`, and the file was gone).
- 2026-12-17, stage 1 security review, finding F31 (minor): restore never
  read the backup's `user_version`, so a backup written by a newer build,
  whose database is past this build's migrations, replaced the working
  vault, and the restored vault then answered `vault.database_too_new`;
  after `--recovery-key` the recovery step failed too, so the key typed
  kept opening it. Restore step 3 now reads the copy's `user_version`
  while it verifies it (`verify_fully`) and refuses with
  `vault.database_too_new` (`db::refuse_too_new`, which `db::migrate` now
  uses as well) before anything on disk changes. `verify` of such a backup
  still passes: it is whole. New test
  `restore_refuses_a_backup_this_build_cannot_open` (`backup.rs`); it
  failed before (`Ok`, with the present vault backed up and replaced).
- 2026-12-17, stage 1 security review, finding F36 (minor): `backup_due`
  was as task 1.8a left it open for stage 3: a `last_backup_at` written
  while the clock was ahead made no backup due until 24 hours after that
  future time, so design 9.6's daily backup would stop for as long as the
  clock had been wrong. A `last` later than `now` is now due; the backup
  then taken records `now`, so the next is due 24 hours later. This
  settles what the task 1.8a entry of 2026-12-16 left open, and task 3.12
  in `docs/plan.md` says the app follows `backup_due`. New test
  `a_last_backup_dated_in_the_future_is_due` (`backup.rs`); it failed
  before (`false` one second ahead).
- 2026-12-17, stage 1 security review, findings F1, F35 and F3 (minor):
  a recovery keeps the data key, as a passphrase change does, so every
  earlier header (a backup, the backup a restore with `--recovery-key`
  put in place, the copy of the vault that restore or an upgrade keeps in
  `<root>.snapshots`, a folder set aside) still opens with the old
  passphrase and with the recovery key just used, and with a database
  copied later it opens later data too. The claim "the key typed opens
  nothing afterwards" (decision 29 here and in the plan, the plan's task
  1.10 text, `vault_cmd.rs` and a test comment in `backup.rs`) now says
  "in the vault folder", and names the copies that still open. The new
  constant `RECOVERY_WARNING` (`session.rs`, exported with
  `EARLIER_COPIES_WARNING`) says so in plain words; `croesus vault
  recover` and `restore --recovery-key` print it after the new recovery
  key, and `docs/plan.md` (section 5.4 and task 3.4) asks the app to show
  it. `recover` keeps its section 5.4 signature, so the warning is a
  constant the caller shows, not a returned value. `EARLIER_COPIES_WARNING`
  gains a sentence: anyone with such a copy and the old passphrase can also
  open copies made later, until the keys are rotated. Design 9.2's
  sentence ("does not protect copies made earlier") has the same gap; the
  design is the owner's, so the stage report tells them rather than this
  change editing it. Whether a recovery should also replace the data key
  (a rotation) is a question for the owner; until answered, both warnings
  send the owner to Rotate keys. New test
  `an_earlier_header_opens_copies_made_later_and_the_warning_says_so`
  (`session.rs`; it failed before on the warning's text), and the tests
  `recover_then_old_passphrase_fails`,
  `recover_with_a_generated_passphrase_prints_it` and
  `restore_with_the_recovery_key_recovers` (`vault_cli.rs`) now expect the
  warning as the last line (they failed before: no such line);
  `restore_with_a_recovery_key_then_recover` (`backup.rs`) now shows the
  snapshot and the backup still opening with the key typed.
- 2026-12-17, stage 1 security review, finding F23 (minor): when the
  recovery that `croesus vault restore --recovery-key` runs after the
  restore failed (another program took the vault, the restored database
  could not be upgraded), the tool printed `vault restored` and then only
  `error: <code>`, although the key typed still opened the restored vault
  and `croesus vault recover` had still to be run. It now prints the line
  `recovery not finished: …` (it ends `run croesus vault recover`) before
  the error, and still exits 1. The core is unchanged: `RestoreReport`
  already says `needs_recover`, and task 3.12 in `docs/plan.md` now asks
  the app to say the same. New test
  `a_recovery_that_fails_after_a_restore_says_it_is_not_finished`
  (`vault_cli.rs`), which makes the recovery fail with a backup whose
  database says no migration was applied; it failed before (only
  `vault restored` on standard output).
- 2026-12-17, stage 1 security review, finding F24 (minor; a test gap,
  no wrong result): `test_recovery_key_changes_nothing` compared only the
  bytes of `vault.json`, so a later change that made `test_recovery_key`
  take the swap lock, rewrite `vault.json.prev` or remove a marker would
  have passed. It now compares every entry in the folder that holds the
  root, the siblings included (kind, mode, a hash of the bytes,
  modification and change times), after the right key and after a
  well-formed wrong key, with a session open and after it is locked;
  `<root>.swap.lock`, which `create` leaves, is removed first, so that
  taking the swap lock would make it. `a_well_formed_but_wrong_recovery_key_fails_at_unwrap`
  now checks that `recover_at` with that key changes no file's kind, mode
  or bytes (it takes the locks, so their times are not compared). Checked
  against the finding's mutation (`test_recovery_key` taking
  `SwapLock::acquire`): the new test failed, the old one passed. The code
  is unchanged.
- 2026-12-17, stage 1 security review, finding F2 (minor; a test gap, no
  wrong result): only unlock and a restore with the passphrase were tested
  against an edited header, so removing the header check from `recover_at`
  or `test_recovery_key` failed no test, and a recovery would then have
  re-sealed a header edited in a field its wrap does not bind. New test
  `recovery_paths_refuse_a_tampered_header` (`session.rs`): `created_at`
  or `kdf.passes` edited gives `HeaderTampered` from `test_recovery_key`,
  `recover_at` and `backup::restore` with the recovery key. Checked against
  the finding's mutation (the check removed from both functions, and from
  `recover_at` alone): it failed. The code is unchanged.
- 2026-12-17, stage 1 security review, finding F6 (item 7; minor): what a
  typed passphrase leaves on the heap, freed unwiped, in the process that
  checks or uses it. The line for the review of tasks 1.1a to 1.4 said none
  of the residue was on the heap; that was not so. Read in the sources that
  day: `zxcvbn` 3.1.1 copies the first 100 characters of the passphrase into
  a `String` (`src/lib.rs` line 165), and from it makes a lower-case copy
  (`src/matching/mod.rs` line 104), a reversed copy (line 154), a list of
  its characters (line 232), one `String` for each set of look-alike
  substitutions it tries (line 188) and one `String` for each part it
  matches (lines 476, 506, 585, 676 and 721 among others), which the result
  it returns still holds; `check_strength` drops that result at once. This
  happens each time a typed passphrase is set: `create`, a passphrase
  change, `recover`, and a restore with the recovery key. The normalising
  iterator of `unicode-normalization` 0.1.26 moves the characters it is
  reordering to the heap once more than four wait (`src/decompose.rs` line
  35, and in `src/recompose.rs`), at every `Passphrase::new`. In `croesus`
  there are also `rpassword`'s growing buffer and the lines of standard
  input (lines for task 1.10). Each copy gives the passphrase, or its first
  100 characters, which with `vault.json` opens the vault, until the
  allocator reuses that memory. No feature of either library wipes them,
  and nothing in this code base can, short of a memory allocator for the
  whole program that wipes what is freed, which needs unsafe code beyond
  the three functions the plan allows. `croesus` ends right after, so in
  stage 1 the copies last seconds, and design 9.1 already leaves out
  anything acting as the owner's account. They stay for stage 1. Before the
  app keeps an unlocked session open, task 3.4 in `docs/plan.md` clears
  them (for example with a wiping allocator in each binary) or has the
  owner accept them in plain words. No code changed.
- 2026-12-17, stage 1 security review, finding F7 (item 7; minor).
  `poly1305` 0.9.1 has a `zeroize` feature that wipes its state when it is
  dropped (`src/lib.rs` lines 122 to 129), which `chacha20poly1305`'s own
  feature does not turn on; the line for the review of tasks 1.1a to 1.4
  was wrong to count it among copies "that no feature reaches". A direct
  line in the root `Cargo.toml` and the core manifest now turns it on, as
  for `blake2` (note 0011), so the Poly1305 state of each wrap is wiped
  where it is dropped (a copy a move leaves on the stack stays, like the
  others). New test `zeroize_features_are_on`
  (`crates/core/tests/vault_versions.rs`) reads `cargo tree` for the core
  and fails unless `argon2`, `blake2`, `chacha20`, `chacha20poly1305`,
  `hmac`, `poly1305`, `sha2` and `x25519-dalek` are built with `zeroize`;
  it failed before with "poly1305 is built without its zeroize feature".
  What the stack copies that stay give, which that line did not say (read
  in the sources that day): the output copy in `argon2`'s `blake2b_long` is
  key A; the padded key `hmac`'s `new_from_slice` leaves for the second
  call of each HKDF is the pseudo-random key, which for the sub-keys is
  HMAC(vault id, data key) and gives every sub-key, the database key among
  them, and for key B is HMAC(recovery salt, recovery key) and gives key B;
  the copy of each block the SHA-256 compression makes (`sha2` 0.11.1,
  `to_u32s` in `src/sha256/soft.rs`) holds, for the first call of each
  HKDF, the data key or the recovery key itself. Key A or key B opens the
  vault with `vault.json`; the database key opens `croesus.db` alone. Only
  the libraries could wipe these; they last until later calls overwrite
  them, and `croesus` ends right after. They stay for stage 1. Before the
  app keeps an unlocked session open, task 3.4 in `docs/plan.md` clears
  them (for example by deriving the keys on a thread of their own whose
  stack is wiped before it ends) or has the owner accept them in plain
  words.
- 2026-12-17, stage 1 security review, findings F4 and F12 (item 0;
  minor): `age` draws randomness through `UnwrapErr(SysRng)`, which panics
  if the operating system's randomness fails, where the core's own draws
  return `system.random_unavailable`. Fixed where the core can do the
  drawing: `new_document_key` now returns `Result`, draws the 32 bytes with
  `SecretBytes::random` (at `create` and `rotate`, before anything is
  staged) and writes them itself as `age` 0.13.0 writes an X25519 identity:
  Bech32 (BIP 173, without its length limit, as `age-core` 0.13.0 has it in
  `src/primitives.rs`) with the part `age-secret-key-`, in upper case, 74
  characters, straight into a `Zeroizing<String>` of that size; `age` reads
  that text when a document is sealed or opened, as before. With
  `Identity::generate` go `Identity::to_string`, the growing buffer of
  `bech32`'s `encode_lower` (the residue the line for 1.6b lists) and the
  workspace's one `#[allow(deprecated)]` (plan item 10 now expects none).
  New test `document_key_text_is_bech32_as_age_writes_it` (`documents.rs`):
  known answers for `seq(0x00)` and `seq(0xc0)` from the reference code of
  BIP 173 (run in Python that day), and `age` reads each and writes it back
  unchanged, which `document_key_is_an_age_identity` now also checks of a
  new key. Both failed to compile before: `new_document_key` returned no
  `Result` (E0599, "no method named `unwrap` found for struct
  `Zeroizing<std::string::String>`") and `document_key_text` did not exist
  (E0425). What stays (F12): sealing a document draws the file key (`age`
  0.13.0 `src/keys.rs` line 21), the nonce (`src/protocol.rs` line 32) and
  the ephemeral key (`src/native/x25519.rs` line 234) the same way, and
  `age::Encryptor` takes no source of randomness, so only `age` can change
  it. `put` and the re-sealing in `rotate` can therefore still panic where
  the core would return `system.random_unavailable`. Nothing is lost: `put`
  seals before it writes a file or a row, and its transaction is rolled
  back; a rotation cut short leaves `<root>.rotating`, which the repair
  removes; `croesus`'s panic hook prints only a code location. It stays for
  stage 1; task 3.2 in `docs/plan.md` decides how the app answers a panic
  inside the core.
- 2026-12-17, stage 1 security review, finding F8 (item 6; minor; a test
  gap, no wrong result): the header writes its `database` block from its
  own constants (`header.rs`), and `db::open` sets and reads back its own
  (`AFTER_KEY`, `TEXT_SETTINGS`, `INTEGER_SETTINGS`); no test compared the
  two, so a setting changed in `db.rs` alone would have left every new
  header recording the old value. New test
  `the_header_records_the_settings_the_database_reads_back` (`db.rs`):
  each field of a new vault's `database` block equals what its database
  reads back (the words `ON`, `FULL`, `MEMORY` and the like turned into
  SQLite's numbers, as read in the bundled source that day), and every
  setting `open` reads back is in that block or in a list of those kept out
  of it on purpose (`cipher_log_level`, which is about SQLCipher's messages,
  not the file, and `cipher_use_hmac`). Checked against the finding's
  mutation (`synchronous` set to `EXTRA` in `db.rs` and in its test, the
  header left at `FULL`): the new test failed (`database.synchronous`,
  left `"3"`, right `"2"`) and every other test passed. The code is
  unchanged.
- 2026-12-17, stage 1 security review, finding F9 (item 6; minor): three
  SQLCipher settings that shape each page's check were neither set, read
  back nor recorded: `fast_kdf_iter` (2), `cipher_hmac_salt_mask`
  (`3a`) and `cipher_hmac_pgno` (`le`). With a raw key SQLCipher still
  derives the key of the page check from it, the file's salt XOR the mask,
  with that many PBKDF2 rounds, and the page number enters the check in
  that byte order (read in the bundled `sqlcipher.c` that day), so they
  are part of the file's format. `db::open` now reads all three back
  at every open, with `cipher_use_hmac` (1), and refuses any other value
  with `database.failed code=-2`; `every_setting_reads_back` lists them.
  They are not set: SQLCipher 4's format fixes them, setting each is
  deprecated (SQLCipher answers with a note saying so), and the salt mask is
  one value for the whole process. They are not recorded in the header:
  the vault does not choose them, any other value would make every page
  fail its check, and recording them would change the header's layout, its
  known answers and the committed fixture for no gain in what a vault
  opens with. So design 9.2's "every database encryption setting is set
  explicitly and recorded in the header" holds for the settings the vault
  chooses; these four are read back only. The stage plan lists this among
  the problems found in the design (problem 20), for the owner. New test
  `a_format_setting_left_to_the_library_is_read_back` (`db.rs`): a
  connection given `cipher_hmac_pgno = be` or `fast_kdf_iter = 3` is
  refused by `verify_settings`; it failed before (the first case passed
  the check). The mask is not changed in a test, since it would change it
  for every test running at the same time. The test of finding F8 names
  the four as kept out of the header on purpose.
- 2026-12-17, stage 1 security review, finding F11 (item 7; minor; a test
  gap, no wrong result): only `SecretBytes`, `Passphrase` and `RotateFailed`
  had a test of what `Debug` prints, so a later change that made
  `RecoveryKey`, `VaultSession` or `Rotated` print a key would have passed.
  New tests: `debug_prints_nothing_of_the_key` (`recovery.rs`: exactly
  `RecoveryKey(..)`), `debug_prints_no_key` (`session.rs`: exactly the
  vault id, kind, key generation and header source, and neither the hex nor
  the `Debug` form of the data key or the database sub-key) and
  `debug_of_a_rotation_prints_no_key` (`rotate.rs`: the session and report
  as their own `Debug` prints them, the recovery key as `RecoveryKey(..)`,
  and no new key). Checked against two mutations (`RecoveryKey`'s `Debug`
  printing the display form; `VaultSession`'s adding the data key in hex):
  all three tests failed, and pass again without them. The code is
  unchanged.
- 2026-12-17, stage 1 security review, findings F10 and F34 (items 11 and
  17; minor): `clap`'s error text repeats the argument it refuses, so a
  passphrase or recovery key typed in the wrong place (a stray word, a value
  given to the switch `--passphrase-stdin`, a key after `--recovery-key`,
  which is a switch) went to standard error, where the owner might copy it
  into a message. `main` now prints help as `clap` writes it (made from the
  definitions) and every other parse error as `error: cli.usage
  kind=<ErrorKind>`, an empty line, the usage `clap` puts in the error (made
  from the definitions, never from what was typed; the top command's when
  the error has none), an empty line and `For more information, try
  '--help'.`; the exit status is still `clap`'s (2). Lost with it: `clap`'s
  words for the error and its "a similar argument exists" tips, since some
  of its tips quote the argument. The switch keeps its name: with nothing
  echoed, a renaming would change the plan's interface for no gain. New
  test `a_usage_error_repeats_nothing_typed` (`crates/cli/tests/version.rs`):
  five mistakes, none of whose words reaches standard error; it failed
  before (`error: unexpected argument 'invented secret words' found`). Stage
  0's `unknown_argument_exits_2_with_usage_on_stderr` and
  `argument_that_is_not_text_exits_2_without_echoing_it` now expect the
  fixed line exactly (decision 27).
- 2026-12-17, stage 1 security review, finding F33 (item 13; minor): a
  recovery key pasted from a document or a notes app that had turned its
  `-` into U+2010, U+2011, an en dash or a no-break space was refused as
  `vault.recovery_key_length`, since `RecoveryKey::parse` dropped only
  space, tab, line ends and `-` and counted every other character. It now
  first reads full-width ASCII (U+FF01 to U+FF5E) as ASCII, then drops any
  Unicode white space (`char::is_whitespace`), every dash of Unicode's
  category Pd (26 characters, listed in `recovery.rs` from Unicode 15.1 as
  Python 3.13's `unicodedata` gives it that day), the minus sign U+2212, the
  soft hyphen U+00AD and the invisible U+200B to U+200D, U+2060 and U+FEFF.
  None of these can be taken for a character of the alphabet, so nothing
  wrong is accepted: a wrong character is still named by its group, and any
  other character outside the alphabet still counts towards the length.
  New test `a_copied_key_with_other_dashes_and_spaces_parses`
  (`recovery.rs`); it failed before (`RecoveryKeyLength`).
- 2026-12-17, stage 1 security review, finding F18, reopened (item 16;
  minor): the re-check (note 0013) found the flaw fixed for restore still
  in rotation. With `notes.txt` put in an invented vault's folder,
  `croesus vault rotate` exited 0 and the file was gone from every folder:
  step 8 discards the old folder whole (`OldFolder::Discard`). The line for
  F18 above gave two reasons for that, and neither holds. The old keys are
  in the vault's own files (`vault.json`, `vault.json.prev`, the database
  and the document files), not in a file the owner put beside them, so
  keeping that file keeps no old key. And `docs/plan.md` section 5.4
  describes what the program writes into the folder; it does not permit
  deleting what the owner adds. F29's check made it worse: cut short at
  `swap.old_renamed` or `swap.new_renamed`, such a rotation left the file
  in `<root>.old`, and every later command was `vault.repair_unclear
  folder=old`; cut short at `swap.committed`, it left it in `<root>.trash`
  (`folder=trash`), and the new recovery key had never been shown. The
  vault stayed blocked until the file was moved by hand. Rotation now
  refuses, in step 1, once `now` is checked and before the passphrase is
  hashed or anything is unwrapped or written, a vault folder holding
  anything `swap::holds_only_vault_files` does not accept, with the new
  code `vault.folder_holds_other_files` (`Error::FolderHoldsOtherFiles`,
  with no field: the names are the owner's). It hands the session back,
  so the vault stays open, and none of the interrupted states above can
  arise from a rotation. Refused rather than kept, as restore keeps it:
  keeping it would mean setting the rest of the old folder aside, with
  the old keys in it, or picking the owner's files out of it, for which
  the swap has no step. `croesus vault rotate` prints `keys not rotated:
  the vault folder holds files that are not the vault's own; move them out
  of the vault folder, then run croesus vault rotate again` on standard
  output, then the error, and exits 1. The Finder's `.DS_Store` does not
  stop a rotation and goes with the old folder. Still so, and accepted as
  for create and restore, which also check the folder before their long
  work: a file put in the folder after step 1, while the rotation runs, is
  not seen and is discarded. Every other operation that discards or
  replaces the vault folder was checked for the same flaw, and none has
  it: create refuses a folder holding anything but `vault.lock` and
  `.DS_Store` (`vault.folder_not_empty`); restore keeps such a folder whole
  (the line for F18 above); the repair deletes or moves none (F29); a
  passphrase change, a recovery and an upgrade change files inside the
  folder and discard none; an unlock's sweep removes only files named as
  document files. `docs/plan.md` section 5.4 and task 3.12 name the new
  refusal. New tests `rotation_refuses_a_vault_folder_holding_other_files`
  (`rotate.rs`: a file in the root, one in `vault/` and a folder of the
  owner's, with the right passphrase and a wrong one; it failed before:
  the rotation succeeded), `a_folder_holding_other_files_is_never_left_half_rotated`
  (`rotate.rs`, debug builds, every failure point of a rotation; it failed
  before: `vault.repair_unclear folder=old` after `swap.old_renamed` and
  `swap.new_renamed`, `folder=trash` after `swap.committed`, and the file
  gone from the vault folder) and
  `rotate_refuses_a_vault_folder_holding_other_files` (`vault_cli.rs`; it
  failed before: exit 0, keys rotated); `codes_are_unique` now counts 34.
