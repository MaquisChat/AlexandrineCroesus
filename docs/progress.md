# Progress log

Append-only. Newest entry at the bottom. Whoever stops work adds an entry:
what was finished, what is half done, what comes next, what the owner needs to
do, and any dependency that changed. Never put real financial data, bank
names, account details or secrets here; this repository is public.

---

## 2026-12-11 — Design approved, build roadmap written

**Who:** the planning session (no app code written).

**Finished**

- `docs/design.md`: the design, reviewed three times and approved by the owner
  on 2026-12-11 when they asked for the build plan.
- `docs/plan.md`: the roadmap for all ten stages, the contracts between
  stages, the toolchain that was checked, and the list of facts still to confirm.
- Step-by-step plans for stages 0 to 2 (`docs/plans/`) are being drafted and
  reviewed; they are not in the repository yet. Do not start building until
  this entry is followed by one saying they are in.
- `AGENTS.md`, `docs/handoff-prompt.md`, `docs/decisions/`.
- Toolchain check on Ubuntu 24.04 (details in `docs/decisions/0001`): the Linux
  packages install; an empty Tauri 2.13.0 window builds and runs on a virtual
  display; the encrypted database, key wrapping and file encryption behave as
  the design requires on the versions in `docs/plan.md` section 4; the
  interface skeleton installs, type-checks, builds and passes a test.

**Not done, not checked**

- No app code exists. The throwaway check projects were not kept.
- Nothing has been run on a Mac. Whether a downloaded, unsigned build opens on
  the owner's Mac (design check 3) is unknown until stage 0 task 0.8.
- The step-by-step plans have been reviewed but never executed. Expect to
  correct them as you go, with decision notes.
- The facts in `docs/plan.md` section 8 are still unconfirmed.

**Open with the owner** (the build proceeds on the stated fallbacks)

- Where they live most of the year: assumed the United States until stage 4.
- Whether to switch on the US bank connection given what its data provider
  holds: it is built in stage 4 either way and stays off until they decide.
- Whether they want investment tracking (stage 9): not built unless they say so.
- The repository is public. Recommended: make it private before any bank
  names are written into `docs/owner-answers.md`. If it is made private, do
  check 17 (Mac build allowance) before relying on Mac builds.

**Next**

- `docs/plans/stage-0-foundations.md`, task 0.1. Tauri 2.13.0 may be locked
  from 2026-12-12 under the 14-day rule.

**Dependencies changed:** none (nothing is locked yet).

---

## 2026-12-16 — Stage 0 built and reviewed; waiting for the owner's Mac test

**Who:** a Claude cloud session (Linux build machine; Mac work on GitHub's
Mac machines). The plans for stages 0 to 2 went into the repository on
2026-12-11 (commit 3ae3e26), which the entry above was waiting for.

**Finished** (each task has its own commit; `git log` shows them)

- 0.1a workspace, `croesus --version`, the `just` targets; 0.1b the 14-day
  guard on both lock files and the guard self-test (`just guards`); 0.2 the
  Linux setup script and the build container; 0.3 the interface skeleton,
  the bundle check and the pin check; 0.5a the real-data guard and its
  commit hook; 0.5b the decision-note guard; 0.6 the invented-data
  generator; 0.5d the dependency audit; 0.7 the checks on every push (and
  the container, pinned by digest after its first green run); 0.4 the bare
  app shell (no commands, strict content policy, nothing bundled from
  outside); 0.5c the network-boundary guard; 0.8 steps 1 to 6, the Mac build
  workflow.
- An independent review of stage 0 (eight reviewers, every finding checked
  by a second one) found 41 problems, 11 of them serious, mostly ways round
  the guards. All are fixed; note 0006's last section lists each change, and
  each fix has a harness case that failed before it. `just ci` passes.
- The first Mac build (run 49848237734, commit c011ad2) was green at the
  first attempt: a universal app, signed ad hoc, whose Apple-chip and Intel
  halves each opened the page (note 0009).

**Half done**

- 0.8 steps 7 and 8: the owner opens the downloaded build on their Mac and
  reports back. 0.8 is ticked only after that.
- 0.9 (close the stage) waits for 0.8.

**How long it took.** Every stage 0 task had been tried once in a throwaway
copy while the plan was written (2026-12-11), so on 2026-12-16 most tasks
took minutes to redo and commit. The app shell waited for the 14-day rule
until 2026-12-16T16:29:14Z. Roughly: tasks 0.1a to 0.7, one to two hours
together; 0.4 and 0.5c, under an hour; 0.8 workflow and first Mac run,
about half an hour; the review and its fixes, about three hours. One
session in all, about six hours. These are rough guesses, not measurements.

**Next**

- Stage 1, `docs/plans/stage-1-vault.md`, from task 1.1a. Task 1.1b needs
  the EFF word list (below); work goes on with 1.2 and later while waiting.
- Then the stage 2 plan's review findings (two blockers: deferred-debit card
  settlements counted twice from the second month; the layout-sample tool
  copying some values unchanged), then stage 2.

**Owner, please** (none of this blocks the build)

- Open the Mac build and report what you see (the steps are in the
  conversation).
- Say whether the chip family and macOS major version may be written into
  this public repository (D19). Until you say yes they stay out.
- Get the EFF long word list for stage 1, or allow `www.eff.org` on the
  build machine.

**Dependencies changed** (nothing touches keys or the network yet)

- Rust, direct: `sha2` =0.11.1 (generator), `tauri` =2.13.0 and
  `tauri-build` =2.8.0 (app shell only). `Cargo.lock` holds 409 packages
  (405 from crates.io). 36 versions were moved back for the 14-day rule;
  note 0005 lists each with its old and new version. One young version is
  excepted as a security fix: `serde_json` 1.0.157 (RUSTSEC-2026-0649,
  -0650, -0659; note 0005).
- Interface (`ui/pnpm-lock.yaml`): react and react-dom 19.3.1; build and
  test tools @tauri-apps/cli 2.13.0, @testing-library/react 16.3.3,
  @types/react 19.3.3, @types/react-dom 19.3.0, @vitejs/plugin-react 6.3.0,
  jsdom 27.4.0, typescript 7.0.2, vite 8.4.0, vitest 5.1.2 (note 0004).
- Build tools: just 1.21.0, cargo-deny 0.22.0, cargo-audit 0.23.0, pnpm
  10.28.0, @devcontainers/cli 0.91.0 (container check only).
- `cargo audit` warning: `chrono` is unmaintained (RUSTSEC-2026-0543), deep
  in the window toolkit's graph; no fixed version exists. `cargo deny`
  reports it only for crates we name directly, so it does not fail.

## 2026-12-17 — The owner's Mac: building on their own Mac

**Finished**

- Task 0.8. The owner tried the download from Mac run 49848237734 (commit
  c011ad2): it did not open, and System Settings showed no "Open Anyway"
  button. Owner's Mac: answered in the conversation, not recorded (public
  repository). Nothing was done to get around macOS's check. Of the two
  fallbacks (design section 15, check 3), the owner chose to build on their
  own Mac (note 0009).
- `docs/build-on-my-mac.md`: the owner's steps. A one-time setup in a
  separate standard account, "Croesus Build", so that package build code
  never runs where the vault will live. Then one command per version,
  `just mac-app`, which leaves the app in `/Users/Shared/Croesus.app` for
  the owner to copy into Applications.
- `scripts/setup-mac.sh` now works without an administrator account, and
  the Mac workflow builds with `just mac-app` (note 0009).

**Half done**

- Stage 1 task 1.12 (security review) is being finished in parallel; its
  entry follows when it closes.

**Next**

- Task 0.9 closes stage 0 when the owner reports that their own build
  opened.

**Owner, please**

- Follow `docs/build-on-my-mac.md` when you have about an hour, and say
  whether the window opened. Nothing else waits on it until stage 3.

**Dependencies changed**

- None. The owner's machine gets the same versions as GitHub's Mac
  machine: just 1.21.0, pnpm 10.28.0, Node 22 and the Rust toolchain named
  in `rust-toolchain.toml`.

## 2026-12-17 — Stage 1 built, reviewed and closed

**Who:** a Claude cloud session (Linux build machine; Mac work on GitHub's
Mac machines). Builders, reviewers and fixers were separate AI sessions it
started; none of the security reviewers wrote stage 1 code.

**Finished** (each task and each fix has its own commit; `git log` shows them)

- Stage 1, tasks 1.1a to 1.12. The vault: a random 32-byte data key from
  the operating system, wrapped twice with XChaCha20-Poly1305 (under the
  passphrase through Argon2id, at least 64 MiB, 3 passes, 4 lanes and
  calibrated on the machine; and under the recovery key) in a plain header
  with an integrity check. An encrypted database (SQLCipher 4.20.0) opened
  with a raw key, every setting checked. Documents as `age` files tied to
  their rows. Backups with a signed manifest; restore that keeps the present
  state first; key rotation that lists older copies. Every change that
  replaces more than one file is built beside the vault and swapped in, so
  an interruption leaves the old state or the new one. Over it, `croesus
  vault create | verify | change-passphrase | recover | test-recovery |
  rotate | backup | restore`, within design 9.7. A vault made on Linux is
  committed as `fixtures/vault-v1`.
- Four reviews during the build (tasks 1.1a–1.4, 1.5a–1.6c, 1.1b–1.9,
  1.10–1.11b), each fixed in its own commit.
- The security review, task 1.12; note 0013 is the record. Of the 20
  items, 12 passed and 8 failed at `738e67c`. 36 findings, 9 major and 27
  minor. 33 fixed, each with a test that failed before it, and re-checked
  by a session that did not write the fix; for most, it undid the fix and
  saw its test fail. F18 was reopened on re-check: rotation still deleted a file the
  owner had put in the vault folder. Rotation now refuses such a folder
  (`vault.folder_holds_other_files`, `27a394c`), re-checked. F16 stopped
  happening with F14's fix. F6 and F12 stay (below).
- Notes 0010 to 0013; plan section 8 gained checks 19 to 23 for what no
  reviewer could check without a Mac or a terminal; owner questions 16 to
  18.
- `just ci` passes at the closing commit: about 270 Rust tests and the
  interface test, the guards and the audit.

**Mac runs** (the Mac build workflow, started by hand through GitHub's
interface for starting workflows, as in task 0.8)

- 49935278601, `738e67c`: every test passed on the Mac; the app's start
  check failed because the Intel half, under Rosetta, showed no page within
  a fixed 10 seconds. The check now waits up to 90 seconds (`f4d351b`, note
  0009).
- 49937831987, `f4d351b`: one command-line test failed with `vault.in_use`.
  A race in the tests: a program being started holds a copy of the test's
  lock until it runs. Reproduced on Linux in 20 of 25 runs; after the fix
  (`02693b3`, note 0010) in none of 25.
- 49940157056, `02693b3`: attempt 1 found no Mac machine and ran nothing;
  attempt 2 passed both jobs. The Mac's database uses `commoncrypto`
  (`61901.160.44.702.12`); the Linux-made vault opens on the Mac, and the
  Linux job opened the Mac-made vault (`vault ok`, `documents: 2`). Apple
  chip half started in about 3 seconds, Intel half in about 8.
- 49963233097, `0dd24b3`: passed, building with `just mac-app` as the
  owner will (note 0009).
- 49972695668, `de79bcf`, the closing code with every review fix: passed
  both jobs. On the Mac every test passed (core 205 and the ignored one
  alone; command-line tool 27 + 3 + 5 + 2), the provider is still
  `commoncrypto` `61901.160.44.702.12`, and `just mac-app` left a signed
  universal app in `/Users/Shared/Croesus.app`. The Apple chip half showed
  its page after about 8 seconds and the Intel half after about 20, both
  within the 90 allowed. The Linux job opened the Mac-made vault (`vault
  ok`, `documents: 2`). Download `Croesus-de79bcf09873.zip`, SHA-256
  `46616128289dfeffa65c223debb82c902ecdb8825edab2aaf2502543810805bb`.

**Open findings** (note 0013, "What changes because of it", has each)

- F6 and F7: copies of a typed passphrase and of keys that libraries leave
  in memory. Task 3.4, before a session stays open.
- F12: `age` stops the program if the operating system's randomness fails
  while a document is sealed. Task 3.2.
- F27: the Mac's `._` files in a backup on an exFAT drive. Check 18.
- F1 and F35, F3, F9: owner questions 16, 17 and 18.
- F26: a failure while tidying after a swap is still an error. Stage plan
  problem 16.
- F29, and two narrow cases F18 leaves: accepted in note 0010.
- Checks 19 to 23 in plan section 8, on the Mac.

**How long it took.** From the first stage 1 commit (2026-12-16 17:18 UTC)
to the end of the build reviews (23:46 UTC), about six and a half hours;
the security review, its fixes and re-checks, about four and a half more,
with the Mac runs alongside. About eleven hours in one session, which
restarted its machine once. Rough, from commit times.

**Next**

- Stage 2, `docs/plans/stage-2-ledger-import.md`: first the stage 2 plan's
  review findings (two blockers: deferred-debit card settlements counted
  twice from the second month; the layout-sample tool copying some values
  unchanged), then task 2.1.
- Task 0.9 closes stage 0 when the owner reports that their own build
  opened.
- If the owner answers "replace" to question 16, a recovery also replaces
  the data key; that change gets its own plan step and note before stage 3.

**Owner, please** (none of this blocks stage 2)

- Answer questions 16 to 18 in `docs/owner-answers.md` in the conversation
  (16 has already been asked there).
- Follow `docs/build-on-my-mac.md` and say whether the window opened.
- Say whether the chip family and macOS major version may be written into
  this public repository (D19); until then they stay out.

**Dependencies changed** (note 0011 lists each with its publication date
and licence)

- Rust, direct, in the core: `thiserror` 2.0.21, `zeroize` 1.9.2, `rand`
  0.10.4, `unicode-normalization` 0.1.26, `zxcvbn` 3.1.1, `argon2` 0.6.0,
  `blake2` 0.11.0 (only to turn on its wiping), `libc` 0.2.191,
  `chacha20poly1305` 0.11.0, `poly1305` 0.9.1 (only to turn on its
  wiping; added by the security review), `hmac` 0.13.0, `serde` 1.0.228,
  `serde_json` 1.0.157, `time` 0.3.55, `rusqlite` 0.43.0 (bundled SQLCipher
  4.20.0, SQLite 3.54.1), `age` 0.13.0; `sha2` 0.11.1 with wiping on. In
  the command-line tool: `clap` 4.6.10, `rpassword` 7.5.5, `zeroize` and
  `time`. Tests only, in all three crates: `tempfile` 3.27.0. The generator
  now depends on the core and `time`. `hkdf` was added as a direct
  dependency and later removed; it is still in the lock, under `age`.
- **Used by key-handling code:** `zeroize`, `rand`, `argon2`,
  `chacha20poly1305`, `hmac`, `sha2`, `rusqlite` (receives the database
  key), `age` (the document key), `unicode-normalization` and `zxcvbn` (see
  the passphrase), `rpassword` (reads it), `libc` (turns off memory dumps).
  `blake2` and `poly1305` are called by no code of ours; their lines only
  turn on wiping inside `argon2` and `chacha20poly1305`.
- Nothing was added to network code; there is none yet.
- `Cargo.lock` went from 409 to 540 packages. One young version is
  excepted as a security fix: `p521` 0.14.1 (RUSTSEC-2026-0662) until
  2026-12-24T00:52:03Z; `serde_json` 1.0.157 stays excepted (note 0005).
- `cargo audit` warns of two unmaintained crates, neither failing the
  audit: `basic-toml` 0.1.10 (RUSTSEC-2026-0374), new, used only while
  compiling `age`'s translations; and `chrono` (stage 0).
- The interface's lock file did not change.

**Report for the owner**

Stage 1 is finished: Croesus now has its locked safe, the encrypted vault,
though there is still nothing to see in the window until stage 3.
Everything you keep in the vault is encrypted with a random key that only your passphrase or your
recovery key can unlock, and guessing a passphrase is made deliberately
slow. The vault can make signed backups, restore from one while keeping a
copy of what was there, and replace all its keys; if any of these is cut
off halfway, the vault opens in either the old state or the new one,
apart from two rare cases where it first asks you to move a file of your
own out of the vault folder. A
small command-line tool drives all of this for testing, and it takes a
real vault's passphrase only from a hidden prompt. About 270 automated
tests run on every change, including a search of the disk for planted test
words that must never appear unencrypted. On GitHub's Mac machines every
test passes, a vault made on Linux opens on the Mac, and a vault made on
the Mac opens on Linux. Separate AI reviewers, who wrote none of the code,
checked the vault against 20 security points and found 36 problems, 9 of
them serious. The serious ones included backups that could hold blanks if
the database had a damaged spot, and a key leaving a copy in memory when
moved; only invented data has ever been used. 33 are fixed, each with a
test that failed before the fix, and another reviewer re-checked each
fix, most by undoing it and watching its test fail; one more went away
with another fix.
Two stay for now because they sit inside outside libraries, and stage 3
deals with both. Five checks need a real Mac and are now on the list
before stage 3 ends. Three questions are yours: whether using your
recovery key should also replace the vault's inner key (I recommend yes),
and two small wording fixes to the design. Next I start stage 2, reading
bank and card files, while stage 0 waits for your own Mac build to open.

## 2026-12-17 — Stage 2: one check of task 2.1 is still open

**Who:** a Claude cloud session fixing the review of stage 2 tasks 2.1 to
2.3 (a fuller entry follows when this session stops).

**Half done**

- Task 2.1, step 1: whether each of the four new libraries' repositories
  (`csv`, `encoding_rs`, `toml`, `tar`) is marked archived on GitHub was
  not read. GitHub refused this session those four repositories, on their
  web pages and in its interface for programs ("access to this repository
  is not enabled for this session"), the first time and again during the
  review. The step had been ticked as if complete; the stage plan now keeps
  this part as an unticked line, and note 0014 says what was read instead
  (release tags and commits through `git`, last commits 2026-08-04 to
  2026-12-16). The refusal was not worked around. Fallback until the owner
  answers: the four libraries stay in use.

**Owner, please** (whenever convenient; the work does not wait for it)

- GitHub would not let this build session look at the pages of four
  open-source libraries Croesus now uses, so I could not check that their
  authors have not marked them "archived" (no longer looked after). Either
  allow this session read access on GitHub to the repositories
  `BurntSushi/rust-csv`, `hsivonen/encoding_rs`, `toml-rs/toml` and
  `composefs/tar-rs`, or open `https://github.com/BurntSushi/rust-csv`,
  `https://github.com/hsivonen/encoding_rs`, `https://github.com/toml-rs/toml`
  and `https://github.com/composefs/tar-rs` in your browser and tell me
  whether any of them shows a banner saying "This repository has been
  archived by the owner".

**Dependencies changed**

- None.
