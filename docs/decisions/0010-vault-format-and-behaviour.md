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
`secret.rs`, `passphrase.rs`, `testkit.rs`; `kdf.rs` from task 1.2); the two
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
