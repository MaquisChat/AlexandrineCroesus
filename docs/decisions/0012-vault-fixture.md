# 0012 — The committed vault fixture and the cross-machine check

- **Date:** 2026-12-16
- **Stage and task:** 1.11b
- **Status:** decided

## What was decided

- **2026-12-16, task 1.11b. The vault fixture is not reproducible.** It is
  made once, kept by the generator, listed with source `vault-fixture` by the
  hash of its bytes, and its recovery key (of an invented vault) is committed
  beside it; `just fixtures-check` copies it before comparing. The generator
  now depends on `croesus-core` and `time`, which replaces stage 0's decision
  that it depends on nothing but `sha2`. Reason: random keys, salts and
  nonces; the check is "opens and holds the expected rows".
- **2026-12-16, task 1.11b. The Mac workflow** makes a vault on the Mac and a
  Linux job opens it; `actions/download-artifact` is pinned at v8.0.2.

## Why

Design 9.8: "A vault made on Linux must open on the Mac and the reverse."
Design 9.9 and plan 5.1 ask that every fixture be reproducible and that the
generator use no clock and no system randomness; a vault cannot meet either
(stage 1 plan, problem 4), so this note replaces note 0007 on those two
points for `fixtures/vault-v1/` alone.

What was made, on Linux (the cloud machine), with
`croesus-fixturegen vault-fixture --out fixtures/vault-v1`, once:
`vault.json` (format 1, kind invented, Argon2id at the floor: 65,536 KiB,
3 passes, 4 lanes; `created_at` 2026-12-01T00:00:00Z), `croesus.db`
(32,768 bytes), two document files under `vault/`, and
`vault-v1.recovery-key.txt` (77 characters and a newline). The vault holds
one settings row (`fixture_note` = `CANARY-V1FXT001`) and two documents
(`CANARY-V1DOC001 invented receipt one`, `CANARY-V1DOC002 invented receipt
two`); none of the three markers, the passphrase or `SQLite format 3` is in
any of its files in plain form (searched that day). `manifest.json` lists
each file with its SHA-256. A copy with the modes a fresh checkout gives
(files 0644, folders 0755) opened with `croesus vault verify`, so the
private modes git does not keep are not needed to open it.

`actions/download-artifact`, read with
`git ls-remote https://github.com/actions/download-artifact refs/tags/v8.0.2`
on 2026-12-16: `9000827ccba6bdab643e8b6fd33ac0654aef8333`, as the stage plan
saw. The tag is lightweight and points at a commit dated
2026-10-07T12:00:57+02:00 ("Merge pull request #493 …
prepare-download-v8-0-2"). Its `action.yml` at that commit takes `name` and
`path` and runs on `node24`. `actions/upload-artifact` keeps the pin already
in the file (`v7.0.2`, `cf430e030ddbb5b0abf93d22962f4752f3646cd9`, checked
the same way that day); its `archive` input defaults to `true`, so the
folder is uploaded zipped and comes back as a folder.

## What else was considered

- Making the vault afresh in every run and comparing only that it opens:
  proves nothing about a vault made by an earlier build or on another
  machine, which is what design 9.8 asks.
- Committing the vault without its recovery key: the recovery path would
  then be tested only on vaults made in the same run.
- Seeding the core's randomness for a reproducible vault: a switch that
  changes where keys come from is a weakened security setting (AGENTS.md,
  rule 7).

## What changes because of it

`crates/fixturegen/` (the `vault-fixture` subcommand, `KEPT`,
`kept_entries`, the README's first and last points, the usage line),
`fixtures/vault-v1/`, `fixtures/vault-v1.recovery-key.txt`,
`fixtures/manifest.json`, `fixtures/README.md`, the `fixtures-check` recipe
of the `justfile`, and `.github/workflows/mac-build.yml`. The job `build`
makes a vault after `Test` (which now also opens `fixtures/vault-v1` on the
Mac) and keeps it for 7 days as the artifact `mac-vault`; the new job
`linux-opens-mac-vault` opens it on `ubuntu-24.04` with `croesus vault
verify`. `docs/plan.md` sections 5.1 and 5.7 name the exception. The owner
sees nothing.

## Dated lines

- 2026-12-16, task 1.11b: the job `linux-opens-mac-vault` gains the step
  "Install the Rust toolchain named in rust-toolchain.toml", copied from
  `ci.yml` (note 0008): `scripts/setup-linux.sh` does not install Rust, and
  `ci.yml` installs the toolchain itself before `just setup`, which the
  stage plan's job left out. The plan's text now has the step.
- 2026-12-16, task 1.11b: the workflow was written but not started, and not
  pushed. Whether the Mac reports the provider `commoncrypto` (taken from
  the source, not yet run) and whether the Linux job opens the Mac-made
  vault are recorded when the builder starts the run after the push; if the
  Mac reports another provider name, `vault_versions.rs` is corrected and
  this note says so.
- 2026-12-17, task 1.11b, step 4 on the Mac: the Mac reported the provider
  `commoncrypto` (version `61901.160.44.702.12`, note 0011), as
  `vault_versions.rs` expected; nothing was corrected. Run 49940157056
  (commit `02693b3`), attempt 2, passed both jobs: on the Mac every test
  passed, `linux_made_vault_v1_opens_here` and
  `fixture_recovery_key_is_accepted` among them, and the Linux job printed
  `vault ok` and `documents: 2` for the Mac-made vault. Three earlier tries
  did not get that far, none for a reason in the vault format: 49935278601
  (`738e67c`) passed every test and failed the app's start check (note
  0009, 2026-12-17); 49937831987 (`f4d351b`) failed on a race in the
  command-line tests (note 0010, 2026-12-17); attempt 1 of 49940157056 found
  no Mac machine and ran no step.
