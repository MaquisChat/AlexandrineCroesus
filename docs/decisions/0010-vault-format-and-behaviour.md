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

## Why

Each line above carries its reason. Checked for 1.1a with `zxcvbn` 3.1.1 on
2026-12-16: `"password"` 0.48, `"hunter2hunter2"` 4.21, `"Tr0ub4dor&3"`
11.00, `"olive kettle dragon"` 13.12, the three test passphrases and
`"crème brûlée façade naïve"` 19.27, the values the plan recorded.

## What else was considered

- A hand-written `Display` instead of `thiserror`: section 5.3 names
  `thiserror`; a test checks that every message starts with its code.
- A floor on length alone: design 9.2 asks for a strength estimate.

## What changes because of it

`crates/core/src/error.rs` and `crates/core/src/vault/` (`mod.rs`,
`secret.rs`, `passphrase.rs`, `testkit.rs`; `kdf.rs` from task 1.2; `wrap.rs`
and `VaultKind`, `VaultId`, `FORMAT` from task 1.3a; `header.rs`, `fsutil.rs`,
`fault.rs`, `testdata/header-k.json` and `VaultPaths` from task 1.3b;
`recovery.rs` from task 1.4); the two
`[profile.dev.package.*]` tables in the root `Cargo.toml`. The owner sees
nothing yet.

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
  is being set. `Passphrase` itself sizes its buffer before normalising, so it
  never grows and leaves no unwiped copy.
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
  (`hash_password_into_with_memory`).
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
  together with the `argon2` finding above. What the core itself holds is
  wiped: the opened data key goes from the library's buffer straight into
  `Zeroizing` (which wipes the whole allocation), and the cipher checks the
  tag before it decrypts, so a failed unwrap leaves no plain key behind.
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
  The sub-key itself is held in `SecretBytes` and wiped.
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
  caller.
