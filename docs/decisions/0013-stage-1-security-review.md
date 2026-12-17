# 0013 — Stage 1 security review

- **Date:** 2026-12-17
- **Stage and task:** 1.12
- **Status:** decided

## What was decided

- **2026-12-17, task 1.12. The review record of stage 1.** The 20 items of
  task 1.12 were checked at commit `738e67c`: 12 passed and 8 failed, and
  none was left unchecked. The reviewers raised 36 findings: 9 major and 27
  minor once each had been checked a second time. The builder fixed 33 of
  them, in 25 commits plus one (`edc428d`) that corrects note 0010 for F6.
  One (F16) stopped happening because of the fix for F14. Two (F6 and F12)
  stay, each with a reason and a later task. On re-check, 32 of the 33
  fixes held. One is reopened: **F18, minor**. Rotation still deletes a
  file of the owner's from the vault folder.
- **2026-12-17, task 1.12. F18 fixed and re-checked.** The builder fixed
  F18 for rotation in `27a394c`. Rotation now refuses a vault folder that
  holds anything that is not the vault's own, before it hashes the
  passphrase or writes anything (`vault.folder_holds_other_files`), and
  hands the session back. A further session of the same kind, not a
  builder, re-checked it at `27a394c` (below). The fix holds. All 33 fixes
  now hold, and no finding is reopened.
- **2026-12-17, task 1.12. The stage is closed.** `just ci` passed at
  `de79bcf`; plan section 8 gained checks 19 to 23 for what no reviewer
  could check; the three questions the review leaves for the owner (F1 and
  F35, F3, F9) are questions 16 to 18 in `docs/owner-answers.md`, each with
  the fallback the build follows until it is answered.
- **Who reviewed.** The reviewers were independent AI sessions, none of
  which wrote stage 1 code, each given only the repository and task 1.12.
  Five sessions shared the 20 items and a search for flaws outside the
  list. Some worked at `f4d351b` or `02693b3`, whose program code is byte
  for byte that of `738e67c` (only the command-line tool's tests differ).
  Further sessions tried to refute each of the 36 findings, and all 36
  held; two (F1 and F6) held at minor rather than major. A further session
  of the same kind, not a builder, re-checked each answer at `b42b7a9` and
  wrote this record.
- **Commits that fixed findings**, in order: `e94eefe`, `4aeaa94`,
  `dd2c66c`, `4fc9574`, `7df30e6`, `b268a32`, `4498407`, `621c21c`,
  `1a93116`, `96dd4db`, `377eebe`, `74edd86`, `084214c`, `abf564e`,
  `63d74fc`, `01d454f`, `66d5f5d`, `f1140c1`, `edc428d`, `05a13cd`,
  `bdfdcf8`, `715af2f`, `b9b8f74`, `9e4072a`, `8c66ec1`, `b42b7a9`, then
  `27a394c` for F18 in rotation after the re-check. Note
  0010 has a dated line for each finding the builder answered. F17 is
  answered in the line for F15 and F28, and F16 has no line.

### Table 1: the 20 items (reviewed at `738e67c`, re-checked at `b42b7a9`; F18 at `27a394c`)

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Data key from the operating system | pass | Item 1's `git grep` prints nothing at both commits. A data key is made only by `SecretBytes::<32>::random()` (`rand::rngs::SysRng`), in `create_at` and in `rotate`. |
| 2 | Argon2id settings checked on every path | pass | Item 2's `git grep` prints nothing at both commits. `derive_key_a` in `kdf.rs` calls `params.check()` before `Params::new`, and every header read ends in `kdf.check()`. A header outside the range was refused as `vault.kdf_out_of_range` on every path that reads a header. |
| 3 | Wraps bind their context; fresh nonces; known answers | pass | `wrap.rs:90-125` builds both sets of associated data as plan 1.3a lays out. Every wrap in the program's code calls `wrap::wrap`, which takes a fresh 24-byte nonce. The known answers of 1.2, 1.3a and 1.3b were recomputed independently in Python and matched, the Argon2id and XChaCha20-Poly1305 ones included. |
| 4 | `header_check` verified in constant time, before the database | pass | `verify_check` in `header.rs` uses `Mac::verify_slice`, which compares through `subtle`. The order is unwrap, then check, then database on every path. `any_changed_header_field_makes_unlock_fail` passes. Gap F2 beside it: fixed in `f1140c1`, re-checked. |
| 5 | No file in the vault folder opens with an old secret | fail (minor), fixed in `63d74fc`, re-checked | In the vault folder itself, every file was tried with every old passphrase and recovery key: none opened. The finding (F1) is about the copies beside the folder; see Table 2. |
| 6 | Database key in wiped buffers; settings set, read back and recorded | fail (minor), fixed in `715af2f`, `b9b8f74`, re-checked | `git grep -n "Connection::open" crates` prints `db.rs:132` only. Every key text is built in a `Zeroizing` buffer. Findings F8 and F9. The four settings that SQLCipher 4's format fixes are read back but not recorded: an owner decision (stage plan problem 20). |
| 7 | Key types wiped on drop, not `Clone`, silent in `Debug`; `zeroize` features | fail (major), fixed in `e94eefe`, `05a13cd`, `9e4072a`, `edc428d`, re-checked | F5: moving a key left a copy. It is now one heap buffer (`secret.rs:17-21`). `zeroize_features_are_on` passes, and `cargo tree` shows `zeroize` on for `argon2`, `blake2`, `chacha20`, `chacha20poly1305`, `hmac`, `poly1305`, `sha2` and `x25519-dalek`. One `sha2` line without it is the build of the procedural macros under `age`, which runs only while compiling. The copies left by libraries (F6, F7) stay for stage 1: task 3.4. |
| 8 | No plaintext on disk | pass | Every `File::create`, `OpenOptions`, `fs::write`, `fs::copy` and `write_private_file` call was listed. Each writes ciphertext, a header, a manifest, a lock or the marker. `temp_store` reads back as 2 (`MEMORY`), and `tempfile` is a dev-dependency only. |
| 9 | Private files | pass | Under `umask 000`, on invented vaults, `find <vault> <vault>.* <dest> -perm /077` printed nothing after each of these: create; backup to a new nested folder and to a mode-0777 folder; restore into a new folder, over a vault backed up and over one set aside; `restore --recovery-key` followed by recover; rotate. |
| 10 | Unsafe code | pass | `git grep -n "allow(unsafe_code)" crates` prints `kdf.rs:104`, `process.rs:11` and `process.rs:33`, each with its `SAFETY` line. `git grep -n "allow(deprecated)" crates` printed one line at `738e67c` and prints nothing at `b42b7a9`; `bdfdcf8` (F4) removed it. |
| 11 | Errors and logs carry codes only | fail (minor), fixed in `8c66ec1`, re-checked | F10: `clap` repeated the refused argument. The rest held: `Error` fields are codes and numbers, log rows hold a time, a code and ids, and the panic hook prints `file:line`. |
| 12 | Interruption | fail (major), fixed in `4aeaa94`, re-checked | F13: a vault left in `<root>.old` was answered `vault.not_found`. The repair table matches `swap.rs`, and all 17 points of `fault::ALL_POINTS` have a scenario. On re-check, `strace -f -e inject=rename,renameat,renameat2:signal=KILL:when=2` killed `rotate` at its second rename. That left `<root>.old`, `<root>.rotating` and the swap lock, and `verify` then printed `vault ok`. `restore` killed at its second and at its third rename: `verify` printed `vault ok` both times. |
| 13 | Typing the secret differently | pass | With five mistyped keys, the error named the right groups or `vault.recovery_key_length`. Both accent forms (NFC and NFD) opened the vault. Finding F33 beside it: fixed in `b42b7a9`, re-checked. |
| 14 | Recovery | pass | A well-formed wrong key fails at the unwrap (`vault.wrong_recovery_key`), and the folder is unchanged. `recover` always sets a new passphrase and a new key, also after `restore --recovery-key`. 12 runs of `test-recovery` changed nothing. Findings F23, F24 and F35 beside it: fixed in `01d454f`, `66d5f5d` and `63d74fc`, re-checked. |
| 15 | Rotation | fail (major), fixed in `4fc9574`, re-checked | Nothing under the vault folder opens with the old keys. F15, F28 (major) and F17 (minor): some older copies were not listed. They now are, through `backup::copies_in`. |
| 16 | Backup and restore | fail (major), fixed in `dd2c66c`, `377eebe`, `74edd86`, `084214c`, `27a394c`, re-checked | F14: a damaged page gave backups holding zeros. F27: a `.DS_Store` blocked restoring and deleting a backup. F16, F18 and F31 are minor. Every restore check held. F18 was reopened for rotation, then fixed in `27a394c` and re-checked on 2026-12-17. AppleDouble `._` files stay open (plan section 8, check 18). |
| 17 | Command-line tool and real vaults | pass | The rules are in `vault_cmd.rs`. They cover the vault a restore would replace and the one in `<dir>.old`. `rpassword` reads `/dev/tty`. Finding F34 beside it: fixed in `8c66ec1`, re-checked. |
| 18 | Two programs at once | pass | With `vault.lock` and then the swap lock held through `flock`, 12 commands answered `vault.in_use`. The hash of the folder did not change. |
| 19 | Debug builds and release builds | fail (minor), fixed in `621c21c`, `96dd4db`, `1a93116`, re-checked | F21, F22 and F32. On re-check, `cargo build --release -p croesus-cli` finished. `croesus vault self-check --limits` printed `error: cli.usage kind=InvalidSubcommand` with exit status 2, and `vault --help` does not list it. `grep -c -a` found 0 copies in the binary of each of `swap.marker_written`, `swap.old_renamed`, `rotate.header_written`, `restore.staged_built`, `backup.manifest_written`, `header.new_written` and `CANARY-7QX2M9KA`. |
| 20 | Dependencies | pass | At `738e67c`: 131 packages, each in note 0011. The two younger than 14 days (`p521`, `serde_json`) each have a line in `young-versions.txt`. `eff-wordlist` is absent. `deny.toml` has `ignore = []` and one licence exception. `just audit` passes, and the 1.11b source check is recorded as identical. Since then, one direct line (`poly1305 =0.9.1`, feature `zeroize`, published 2026-07-08, already in the lock) has a row in note 0011. At `b42b7a9`, `just audit` still passes. |

### Table 2: the 36 findings

"—" in the item column means outside the 20 items. The severity is the
one after the second check.

| Id | Item | Severity | Title | Outcome | Commit or reason |
|---|---|---|---|---|---|
| F1 | 5 | minor | After a recovery, earlier copies beside the vault still open with the key used and the old passphrase | fixed, re-checked; owner question open | `63d74fc`: `recover` and `restore --recovery-key` print `RECOVERY_WARNING`, and the claim now says "in the vault folder". Whether a recovery should also replace the data key is for the owner. |
| F2 | 4 | minor | The header check on the recovery paths had no test | fixed, re-checked | `f1140c1` |
| F3 | — | minor | `EARLIER_COPIES_WARNING` left out that an older header also opens copies made later | fixed, re-checked | `63d74fc`; the sentence in design 9.2 has the same gap: owner |
| F4 | — | minor | The document key came from `age`, which panics if the system's randomness fails | fixed, re-checked | `bdfdcf8` |
| F5 | 7 | major | Moving a key, a recovery key or a session left a copy of the key in memory | fixed, re-checked | `e94eefe` |
| F6 | 7 | minor | `zxcvbn` and other libraries leave heap copies of a typed passphrase; note 0010 said none | stays | `edc428d` corrects note 0010. Only the libraries, or an allocator that wipes freed memory (unsafe code beyond the three functions allowed), could clear them, and `croesus` ends seconds later. Task 3.4. |
| F7 | 7 | minor | Library stack copies give more than note 0010 said; `poly1305`'s `zeroize` was off | fixed in part, re-checked | `05a13cd` turns on `poly1305`'s `zeroize` and adds `zeroize_features_are_on`. The stack copies in `argon2`, `hmac` and `sha2` stay: task 3.4. |
| F8 | 6 | minor | No test tied the header's database settings to what the database reads back | fixed, re-checked | `715af2f` |
| F9 | 6 | minor | Settings that SQLCipher 4's format fixes were neither read back nor recorded | fixed, re-checked | `b9b8f74` reads them back. They are not recorded in the header: owner, stage plan problem 20. |
| F10 | 11 | minor | A usage error repeated the argument typed, which may be a secret | fixed, re-checked | `8c66ec1` |
| F11 | 7 | minor | No test pinned what `Debug` prints for `RecoveryKey`, `VaultSession` and `Rotated` | fixed, re-checked | `9e4072a` |
| F12 | — | minor | `age` panics on a randomness failure while sealing a document | stays | `age` 0.13.0 draws its own randomness (`keys.rs:21`, `protocol.rs:32`, `native/x25519.rs:234`) and takes none from the caller. `put` seals before writing anything. Task 3.2. |
| F13 | 12 | major | A vault an interrupted swap left in `<root>.old` was answered `vault.not_found` | fixed, re-checked | `4aeaa94` |
| F14 | 16 | major | A damaged database page gave "verified" backups holding zeros, and a restore then deleted the original | fixed, re-checked | `dd2c66c` |
| F15 | 15 | major | Rotation did not list set-aside folders, whole copies or unfinished backups | fixed, re-checked | `4fc9574` |
| F16 | 16 | minor | Upgrading a vault with a damaged page failed at every unlock and took a new snapshot each time | no longer happens | Ended by `dd2c66c`: the upgrade now takes one whole copy. A probe showed it; there is no test of its own. |
| F17 | 15 | minor | The first backup to a destination did not record it, so rotation did not look there | fixed, re-checked | `4fc9574` |
| F18 | 16 | minor | A restore that backed up the present vault deleted any other file in its folder | fixed, re-checked | `74edd86`: restore keeps such a folder whole. Reopened because rotation still deleted such a file, then `27a394c`: rotation refuses such a folder (`vault.folder_holds_other_files`). Re-checked on 2026-12-17 (below). |
| F19 | — | major | Create or rotate through a linked vault folder failed after its commit and locked the owner out | fixed, re-checked | `7df30e6` |
| F20 | — | major | After a swap cut short between its renames, every command but restore said `vault.not_found` | fixed, re-checked | `4aeaa94` |
| F21 | 19 | minor | A debug build could delete a real vault staged alone in `<root>.rotating` | fixed, re-checked | `621c21c` |
| F22 | 19 | minor | A debug `croesus` asked for a real vault's secret before the core refused it | fixed, re-checked | `96dd4db` |
| F23 | 14 | minor | A recovery that failed after `restore --recovery-key` was not reported as unfinished | fixed, re-checked | `01d454f` |
| F24 | 14 | minor | The test that `test_recovery_key` writes nothing compared only `vault.json` | fixed, re-checked | `66d5f5d` |
| F25 | — | minor | `--dir .` put the staged vault, the swap lock and the snapshots inside the vault | fixed, re-checked | `b268a32` |
| F26 | — | major | A linked vault folder broke create, rotate and restore after their commit | fixed, re-checked | `7df30e6` refuses links. The suggestion to treat clean-up after the commit as non-fatal was not taken: stage plan problem 16. |
| F27 | 16 | major | A `.DS_Store` the Finder leaves made a backup impossible to restore or delete | fixed for `.DS_Store`, re-checked | `377eebe`; AppleDouble `._` files are still refused: plan section 8, check 18 |
| F28 | 15 | major | Rotation did not list older copies that still open with the old keys | fixed, re-checked | `4fc9574` |
| F29 | — | minor | The repair acted on any folder with a swap's name, including a copy or folder the owner made | fixed, re-checked | `4498407`. Accepted in note 0010: no record of the swap's own state is kept, and an exact copy of the vault under those names is still deleted. |
| F30 | — | minor | `--dir .` left the swap lock and a staged folder inside the vault | fixed, re-checked | `b268a32` |
| F31 | 16 | minor | Restore accepted a backup this build cannot open | fixed, re-checked | `084214c` |
| F32 | 19 | minor | A debug build acted on a vault whose header does not load | fixed, re-checked | `1a93116` |
| F33 | 13 | minor | A recovery key pasted with other dashes or spaces was refused | fixed, re-checked | `b42b7a9` |
| F34 | 17 | minor | A secret typed as an argument was echoed to standard error | fixed, re-checked | `8c66ec1` |
| F35 | 14 | minor | `recover` did not say that earlier copies still open | fixed, re-checked | `63d74fc` |
| F36 | — | minor | `backup_due` stayed false for as long as the clock had been ahead | fixed, re-checked | `abf564e` |

## Why

Task 1.12 asks for a review by someone who did not write the stage, and for
a record with one row per item. It also asks that each fix come with a test
that fails before it, and that a reviewer re-check the fixed items.

**What was re-checked, and how.** `just ci` was run at `b42b7a9` and exited
0. Core: 203 tests passed and 1 was ignored, then that ignored test ran on
its own and passed. Command-line tool: 26 + 3 + 5 + 2 passed. The vault
integration tests and the fixture generator's tests all passed, and so did
the guards. `cargo deny` printed "advisories ok, bans ok, licenses ok,
sources ok". `cargo audit` printed only the two allowed "unmaintained"
warnings. The interface audit found no known vulnerabilities.

For each fix, the commit was read and its test run. The fix was then undone
or changed in a separate scratch checkout, and the test suite was run
again. Each time, the new test failed for its own reason and no other test
failed:

| Fix | Change made | Test that then failed |
|---|---|---|
| F14 | integrity check removed from `backup::write` | `a_damaged_database_page_is_never_copied_into_a_backup` (`Database { code: 8 }`) |
| F27 | `.DS_Store` no longer allowed in a backup | `a_backup_the_finder_has_shown_restores_and_deletes` (`extra_file`) |
| F18 | the set-aside branch of restore off | `restore_keeps_a_file_that_is_not_the_vaults_own` (`BackedUp`) |
| F31 | `refuse_too_new` removed from restore | `restore_refuses_a_backup_this_build_cannot_open` |
| F36 | `backup_due` as before | `a_last_backup_dated_in_the_future_is_due` |
| F15, F17, F28 | only backups counted as copies; destination stored after the backup | `every_older_copy_of_this_vault_is_listed`, `rotate_after_restoring_a_first_backup_lists_it` |
| F19, F26 | link check off | `a_root_that_is_a_link_is_refused_before_anything_is_touched` |
| F25, F30 | name check off | `a_root_without_a_name_is_refused_before_anything_is_touched` |
| F29 | folder check off in the repair and in rotation step 3 | `repair_touches_no_folder_it_did_not_make`, `rotation_deletes_no_staged_folder_it_did_not_make` |
| F21 | debug guard no longer reads `<root>.rotating` | `a_debug_build_repairs_nothing_in_a_real_vault` |
| F32 | debug guard lets an unreadable header through | `a_debug_build_touches_no_vault_whose_header_does_not_load` |
| F2 | header check removed from `recover_at` and `test_recovery_key` | `recovery_paths_refuse_a_tampered_header` |
| F24 | `test_recovery_key` takes the swap lock | `test_recovery_key_changes_nothing` |
| F3 | the added sentence removed | `an_earlier_header_opens_copies_made_later_and_the_warning_says_so` |
| F11 | `RecoveryKey`'s `Debug` prints the key | `debug_prints_nothing_of_the_key`, `debug_of_a_rotation_prints_no_key` |
| F33 | the old list of dropped characters | `a_copied_key_with_other_dashes_and_spaces_parses` (`RecoveryKeyLength`) |
| F8 | `synchronous` changed in `db.rs` alone | `the_header_records_the_settings_the_database_reads_back` |
| F9 | the three new read-backs removed | `a_format_setting_left_to_the_library_is_read_back` |
| F5 | `SecretBytes` holding its array inline again | `moving_a_secret_copies_no_key_byte` (`left: 32`) |
| F13, F20 | the `<dir>.old` branch of `checked_paths` removed | `a_vault_left_in_dir_old_is_put_back_by_the_next_command`, `rules_hold_for_a_vault_left_beside_by_an_interrupted_swap` (`vault.not_found`) |
| F22 | the debug-build rule off | `a_debug_build_refuses_a_real_vault_before_any_secret_is_read`, `each_rule_for_a_real_vault_holds_whatever_the_terminals` |
| F1, F35 | `RECOVERY_WARNING` not printed | `recover_then_old_passphrase_fails`, `recover_with_a_generated_passphrase_prints_it`, `restore_with_the_recovery_key_recovers` |
| F23 | the "recovery not finished" line not printed | `a_recovery_that_fails_after_a_restore_says_it_is_not_finished` |
| F10, F34 | `clap`'s own error text printed again | `a_usage_error_repeats_nothing_typed` and the two stage 0 usage tests |

Other inputs were also tried with a debug `croesus`, on invented vaults
only:

- **F19:** a linked folder given as `lk`, `lk/`, `lk/.` and `./lk/`. Every
  form gave `vault.folder_unusable reason=link`, and the target folder did
  not change.
- **F25:** `.`, `./`, `v/..` and `/` each gave
  `vault.folder_unusable reason=name`, and nothing was created.
- **F13 and F20:** with only `<dir>.old`, `change-passphrase` put the vault
  back. With `<dir>.old` beside an empty `<dir>`, `recover` succeeded, and
  then `verify` printed `vault ok`.
- **F10:** 14 other mistakes, among them a value given to a switch, `--dir`
  twice, a missing `--to`, `help` followed by a word, a misspelled
  subcommand and a cut-short option. Each printed only
  `error: cli.usage kind=<Kind>` and the usage, with exit status 2.
- **F14:** a page was damaged on disk after an open session had already
  read it. Backup `create` still refused it (`reason: "database"`) and made
  no folder.
- **F16:** a damaged vault was unlocked with a migration pending, three
  times. Each unlock succeeded, and the snapshots folder held one whole copy.
- **F4:** a separate Python BIP 173 script reproduced both of the test's
  known answers.
- **F33:** Python 3.13's `unicodedata` (Unicode 15.1) lists the same 26
  dashes as `recovery.rs`.
- **F6 and F12:** the cited lines in `zxcvbn` 3.1.1 and `age` 0.13.0 were
  read and say what the notes say. `age::Encryptor` takes no source of
  randomness.
- **F7:** confirmed with `cargo tree`, as in item 7.

**Why F18 is reopened.** The fix keeps a file of the owner's when a restore
replaces the vault, but rotation still throws the old vault folder away
whole. On re-check, the file `notes.txt` was put in an invented vault's
folder and `croesus vault rotate` was run. It exited 0, and the file was
gone from every folder under the test directory. Note 0010's reason is that
the old keys must not survive and that plan section 5 says the vault folder
holds only stage 1's files. That reason does not hold: the old keys are not
in that file, and section 5 describes what the program writes, not
permission to delete what the owner adds. The same file also turns F29's
safety check into a stop. A rotation interrupted after its first rename, or
after it commits, leaves every command refused with
`vault.repair_unclear folder=old` or `folder=trash` until the file is moved
by hand. In the second case the new recovery key was never shown. Without
the file, the same interruption repairs itself. A fix that would close both:
rotation refuses such a folder before it starts, as its step 3 already does
for `<root>.rotating`, or keeps the file. Severity minor: only a file the
owner put inside the vault folder is at risk.

**Re-check of F18 at `27a394c` (2026-12-17).** `just ci` was run at
`27a394c` and exited 0. Core: 205 tests passed and 1 was ignored, then that
ignored test ran on its own and passed. Command-line tool: 27 + 3 + 5 + 2
passed. `cargo deny` printed "advisories ok, bans ok, licenses ok, sources
ok". `cargo audit` printed only the two allowed "unmaintained" warnings,
and the interface audit found no known vulnerabilities. The commit was
read. In a separate scratch checkout, the fix was then undone or
changed, and the tests were run again:

| Change made | Test that then failed |
|---|---|
| the folder check in rotation's step 1 removed | `rotation_refuses_a_vault_folder_holding_other_files` (the rotation succeeded at key generation 2), `a_folder_holding_other_files_is_never_left_half_rotated` (`vault.repair_unclear folder=old` after `swap.old_renamed` and `swap.new_renamed`, `folder=trash` after `swap.committed`), `rotate_refuses_a_vault_folder_holding_other_files` (exit 0, keys rotated). No other test of the core library or of `vault_cli` failed. |
| the check moved after the passphrase is hashed | `rotation_refuses_a_vault_folder_holding_other_files` (`WrongPassphrase` with the wrong passphrase) |
| the check moved after the swap lock, where a failure returns no session | both core tests (the session did not come back) |
| `croesus vault rotate` without its plain line | `rotate_refuses_a_vault_folder_holding_other_files` |

Other inputs were tried with a debug `croesus`, on invented vaults only:

- **Refused:** each of these in the vault folder gave
  `error: vault.folder_holds_other_files`, the plain line and exit status
  1: a hidden file, an empty folder, a folder holding a file, a link to a
  file, a link to a folder, a link to nothing, a named pipe, a name that is
  not UTF-8, and, inside `vault/`, a file, a hidden file, a folder and
  `notes.txt.partial`; so did `vault/` replaced by a link. Each time,
  every file under the test folder kept its bytes, `vault.json` and
  `croesus.db` included. The only new entry was `<dir>.swap.lock` beside
  the folder, which every unlock makes. The same binary built with the
  check removed rotated each of them, exited 0 and lost the entry.
- **Not refused:** `.DS_Store` in the folder and in `vault/`. The rotation
  ran and the files went with the old folder.
- **Interrupted:** on a folder holding `notes.txt`, `strace`
  (`inject=…:signal=KILL`) stopped the rotation just after its first
  rename, just after its second, and just after its commit. Before the
  fix, `verify` then gave `vault.repair_unclear folder=old`, `folder=old`
  and `folder=trash`, and in the last case no recovery key had been
  printed. With the fix, the rotation is refused before any rename,
  `verify` prints `vault ok` at key generation 1, the file is in place and
  the old recovery key passes `test-recovery`.
- **A file put in the folder while the rotation runs**, after its check
  (an `strace` delay held it there): the rotation exited 0 and the file
  was gone. Stopped then just after its first or second rename, `verify`
  gave `vault.repair_unclear folder=old`. This is the window note 0010's
  F18 line accepts, as for create and restore.
- **Other operations,** with `notes.txt` in the folder: `create` refused
  it (`vault.folder_not_empty`). `verify`, `change-passphrase`,
  `test-recovery`, `recover` and `backup` kept it. `restore` over the vault
  set the whole folder aside, file included, in
  `<dir>.snapshots/Croesus-replaced-…`. `restore` into a folder holding
  only that file refused it (`vault.folder_not_empty`). No operation
  deleted it. A restore over the vault stopped just after its first or
  second rename gave `vault.repair_unclear folder=old`, with the file and
  the old vault whole in `<dir>.old`. Note 0010's line for F29 now names
  this case. Nothing is lost.

F18 is fixed. What it leaves is accepted in note 0010 and listed below.

**Why the other answers hold.**

- F6, F7 and F12 stay. The reasons were checked against the libraries'
  source, and tasks 3.4 and 3.2 now name them.
- F16 no longer happens, as the probe above shows.
- F26's clean-up suggestion is not needed now that links and roots with no
  name are refused.
- F29 keeps no record of the swap's state. That record would change every
  swap and the fault matrix for a minor finding.
- F1 and F9 leave questions to the owner. Note 0010 and stage plan problem
  20 record them.

## What else was considered

- Reopening F29 on its own. Its fix holds, and undoing it fails its tests.
  The stop it causes comes from rotation keeping a folder that holds a file
  of the owner's, so it is put under F18.
- Reopening F16 for having no test of its own. F14's test covers the cause,
  and the probe shows the effect gone.
- `test-recovery` answers `vault.not_found` when the vault is only in
  `<dir>.old`. It takes no lock and repairs nothing, by design, and any
  other command puts the vault back. Not a finding.
- A backup stopped before its header was written leaves
  `Croesus-backup-….partial` holding only the encrypted `croesus.db`.
  Rotation does not list it, because nothing in it says whose it is. The
  next backup to that folder deletes it. Opening it needs an old header,
  and rotation lists those. Not raised.
- A backup holding `._vault.json` is refused as `extra_file`. This is
  already open as plan section 8, check 18.
- On the F18 re-check: a file of the owner's named exactly as one of the
  vault's own files passes rotation's check and goes with the old folder.
  `manifest.json` is the one such name a vault folder never holds itself:
  a backup's manifest lists only `croesus.db`, `vault.json` and the
  documents. This is the limit F29 already accepts for exact names. Not
  raised.
- On the F18 re-check: after a restore sets aside a folder holding a file
  of the owner's, rotation lists that folder as `delete old copy: <path>`.
  `backup::delete` refuses it (`extra_file`), so the program deletes
  nothing. Not raised. Task 3.12 shows these folders and could say what
  such a folder holds.

## What changes because of it

- F18 went back to the builder for task 1.12 step 2. It was fixed in
  `27a394c` and re-checked on 2026-12-17 (above). No finding is waiting
  on the builder, and step 3 can close the stage.
- What remains open, and where it is carried:
  - F18 is closed: fixed in `74edd86` and `27a394c`, re-checked on
    2026-12-17. Two things it leaves are accepted in note 0010 and
    carried by no task. A file put in the vault folder while a rotation
    runs, after its check, is not seen and goes with the old folder, as
    with create and restore. A restore over a vault folder holding a file
    of the owner's, stopped between its first rename and its commit, is
    refused as `vault.repair_unclear folder=old` until that file is moved
    out of `<root>.old`; nothing is lost. Note 0010's line for F29 says
    only such a restore can leave that stop. A rotation can too, when the
    file was put in the folder while it ran and it is then stopped after
    its first rename (above).
  - F6, heap copies of the passphrase in libraries, and F7, stack copies in
    `argon2`, `hmac` and `sha2`: `docs/plan.md` task 3.4, before a session
    stays open.
  - F12, `age`'s panic while sealing: task 3.2.
  - F27, AppleDouble `._` files in a backup on a FAT or exFAT drive: plan
    section 8, check 18 (owner, on the Mac, before 3.12).
  - F1 and F35, whether a recovery should also replace the data key: owner
    decision (note 0010; the stage report).
  - F3, design 9.2's "does not protect copies made earlier": owner (the
    stage report).
  - F9, design 9.2's "every setting recorded" against the four settings the
    format fixes: owner, stage plan problem 20.
  - F26, a failure in the clean-up after a commit is still returned as an
    error: stage plan problem 16 (stage 3 has the owner confirm each new
    key).
  - F29, no record of the swap's state, and an exact copy of the vault kept
    under `<root>.trash` or `<root>.rotating` is still deleted: accepted in
    note 0010, carried by no task.
  - SQLCipher reads a damaged page as zeros without an error: stage plan
    problem 11. Backups now check their source first.
  - Not checked by any reviewer, for lack of a Mac or of a terminal. Each
    is now a check in plan section 8 (added when the stage closed):
    - on APFS, which ignores case and accent form, whether
      `refuse_inside_vault` sees two spellings of one folder as the same:
      check 19, builder, Mac workflow, before 3.12;
    - flushing a folder (`F_FULLFSYNC`) and `chmod` on exFAT or network
      drives: check 20, before 3.12;
    - whether the Finder writes `.DS_Store` into a backup folder: check 21,
      owner, before 3.12;
    - whether Terminal's saved window contents keep a printed recovery key:
      check 22, owner, before 3.13;
    - the hidden prompt of `croesus` in a terminal: check 23, owner, before
      3.13.
  - The Mac workflow's result for 1.11b, open when this record was written,
    is known: run 49940157056 (commit `02693b3`), attempt 2, passed both
    jobs, and the Mac's database uses `commoncrypto` (notes 0011 and 0012).
    The review's fixes came after that commit. Run 49972695668 on
    `de79bcf`, which holds every fix, also passed both jobs
    (`docs/progress.md`).
