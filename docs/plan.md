# Croesus build plan

> **For whoever builds this, human or AI, in any tool.** Work one task at a
> time, in order. Read `AGENTS.md` first; it holds the working rules. Tick a
> task's box in this file when its "done when" is true. Stages 0 to 2 have a
> step-by-step plan each under `docs/plans/`; follow that plan and tick the
> matching box here when a task is finished. Later stages get their
> step-by-step plan written at the start of the stage (section 2).

**Goal:** Build Croesus, a single-user Mac app that keeps one person's US and
French money encrypted on their own machine and shows it visually, in ten
stages, the first four of which are a complete app on their own.

**Architecture:** A Rust core holds every rule, parser, calculation, the
encrypted storage and the only network code. A thin Tauri window shows a
bundled TypeScript interface that can do nothing except call a short list of
core commands. A command-line tool and a test-only local server sit over the
same core. Nearly everything builds and tests on Linux; the Mac-only pieces are
small and separate.

**Tech stack:** Rust 1.97, Tauri 2.13, SQLite with SQLCipher through
`rusqlite`, Argon2id, XChaCha20-Poly1305, the `age` file format, TypeScript,
React, Vite, pnpm, Apache ECharts, Playwright, `just`. Exact versions: section 4.

**Spec:** `docs/design.md`. This plan argues from it and does not repeat it.
Read both. Where they disagree, the design wins; record the disagreement in
`docs/decisions/` and fix the plan.

---

## 1. Global constraints

Every task's requirements include this section. Values are copied from the design.

**Data and security**

- Never put real financial data, real exports, real reports or real keys into
  the repository, a cloud session, a test file, a prompt or a log (design 9.9).
  The repository is **public**.
- Build and test only against invented data and the services' test modes.
- Development and debug builds, the test server and every automated test open
  only vaults marked as invented.
- The app writes no sensitive data to disk unencrypted. The only exception is
  an export the owner explicitly asks for in plain form.
- No telemetry, crash reporting, updater, remote fonts, images or scripts.
- The app opens no network connection until the owner switches on a feature
  that needs one. Allowed hosts, compiled in: `beta-bridge.simplefin.org`,
  `api.enablebanking.com`, `www.ecb.europa.eu`. The list is empty until stage 4.
- Only `core::net` may open a connection.
- Secrets are write-only for the interface: a command can set one, none returns one.
- Error messages and logs carry codes, field names and internal row numbers.
  They never carry amounts, descriptions, merchants, account numbers or secrets.

**Keys** (design 9.2)

- Argon2id floor: 64 MiB, 3 passes, 4 lanes. Never the library defaults.
- Calibrate to 0.5–1 second, raising memory first, passes second.
- Floor and ceiling are checked at every unlock before any work is done.
- Idle lock: default 5 minutes, maximum 30. Sleep and screen lock always lock.
- Passphrases are normalised to NFC before use.

**Money and records** (design 12)

- Amounts are whole numbers of the smallest currency unit with a currency
  code. No floating-point money anywhere.
- One currency per account. Stored amounts are never converted.
- Every transaction has at least one split. Original descriptions never change.
- Every import is a batch that can be undone.
- Never guess an exchange rate: no rate within 7 days means show both currencies.

**Building** (design 9.8)

- Exact versions are committed. Installs refuse to change them. Package
  install scripts are off. Build steps are pinned to exact revisions.
- A new version is adopted only after it has been public for 14 days, except a
  security fix, which is adopted at once with a note.
- Any change to locked versions, the host list, interface permissions, the
  vault or network modules, or the build workflows needs a dated note in
  `docs/decisions/`. The automated checks fail without one.
- `just` targets are the only way anything is run.
- The interface must avoid browser-engine-specific features: it is tested in
  one engine on Linux and runs in another on the Mac.

**People**

- The owner is not a programmer. Anything said to them is in plain language.
- Never ask the owner to paste real data into a session. Use the layout-sample
  tool and the safe diagnostic (design 9.9).
- Do not create a pull request unless the owner asks for one.

## 2. How to work through this plan

1. **Start of a session.** Read `AGENTS.md`, the last three entries of
   `docs/progress.md`, then the current stage here and its plan under
   `docs/plans/`. Run `just setup` and `just ci`. If `just ci` fails before you
   have changed anything, fix that first and say so in the progress log.
2. **One task at a time.** Write the failing test, see it fail, write the code,
   see it pass, commit. Do not start a task whose earlier tasks are unticked.
3. **A stage without a step-by-step plan.** Before writing code for stage 3 or
   later, write `docs/plans/stage-N-<name>.md` in the same format as the
   stage 0 to 2 plans (header; file list; tasks with Files, Interfaces and
   test-first steps), commit it, and only then build. Base it on the code that
   exists by then, not on this roadmap's guesses.
4. **Owner gates.** A task marked **[owner]** needs the owner. Prepare
   everything else first, then ask once, plainly, with exact steps. While
   waiting, carry on with tasks that do not depend on the answer.
5. **Unanswered owner questions.** Proceed on the fallback stated in
   `docs/owner-answers.md` and note it in the progress log.
6. **Checks to confirm.** Section 8 lists facts the design could not verify.
   Each is tied to a task. Do the check before building on the fact, from a
   primary source, and record the result in `docs/decisions/`.
7. **Stopping.** Tick what is done, append an entry to `docs/progress.md`
   (finished, half-done, next, anything the owner must do), commit and push.
8. **When the plan is wrong.** Fix the plan in the same commit as the code and
   add a decision note. Do not silently do something else.

## 3. Repository map

Created by the stage shown. One responsibility per file; split a file that
grows past what can be held in view at once.

```
AGENTS.md  CLAUDE.md  README.md             instructions; exist already
justfile  Cargo.toml  rust-toolchain.toml  deny.toml           stage 0
docs/
  design.md  plan.md  progress.md  owner-answers.md  handoff-prompt.md
  plans/        one step-by-step plan per stage
  decisions/    dated notes; NNNN-short-name.md
  screens/      screen designs the owner approved                stage 3
  research/     background reading
crates/
  core/         croesus-core (library); no dependency on Tauri
    migrations/ NNNN_name.sql, embedded, never edited after merge
    src/
      error.rs  money.rs  time.rs  log.rs  settings.rs
      vault/      keys, header, database, documents, backup, rotation   stage 1
      ledger/     accounts, transactions, splits, transfers              stage 2
      import/     readers, profiles, matching, batches, layout sample    stage 2
      fx.rs       exchange-rate table and lookup                         stage 2
      export/     CSV, Beancount, encrypted bundle                       stage 2
      api/        the command list the interface may call                stage 3
      categorise/ categories, payees, rules                              stage 3
      report/     the numbers behind every view                          stage 3
      suggest/    rule runner and rules                                  stage 3
      params.rs   dated, sourced figures                                 stage 3
      net/        the only network client; host lists                    stage 3, 4
      connect/    connector interface, SimpleFIN, Enable Banking         stage 4
      plan/       targets, schedules, forecast, goals, scenarios         stage 5
      capital/    savings rate, cushion, surplus, net worth              stage 5
      debts/      debt records, schedules, payoff planner                stage 6
      docs/       inbox, readers, receipt rules, linking                 stage 7
      credit/     US reports, French view                                stage 8
      invest/     holdings, returns, allocation                          stage 9
  cli/          croesus-cli; binary `croesus`                            stage 0
  fixturegen/   croesus-fixturegen; writes every file under fixtures/    stage 0
  app/          croesus-app; the Tauri shell                             stage 0, 3
  testserver/   croesus-testserver; test builds only                     stage 3
ui/             the interface (pnpm, Vite, React, TypeScript)            stage 0, 3
ocr-helper/     Swift package, Mac only                                  stage 7
data/
  parameters/   *.toml, dated and sourced                                stage 3
  categories/   default category list                                    stage 3
  import-profiles/  one .toml per bank export layout                     stage 2
  wordlists/    the passphrase word list                                 stage 1
fixtures/       invented data only; manifest.json lists every file       stage 0
scripts/        setup-linux.sh, setup-mac.sh, check-*.sh                 stage 0
.devcontainer/  a ready-made Linux build machine                         stage 0
.github/workflows/  ci.yml (Linux, every push); mac-build.yml (on demand) stage 0
```

`crates/app` and `crates/testserver` are workspace members but not default
members, so `cargo test` does not build the window toolkit.

## 4. Toolchain, checked on 2026-12-11

Checked on Ubuntu 24.04 in the project's cloud machine. "Ran here" means it
was compiled and run in a throwaway project and behaved as described.
Nothing in this table has been run on a Mac yet.

| Tool or library | Version to lock | Published | Status |
|---|---|---|---|
| Rust | 1.97.0 | 2026-07 | Ran here |
| Node / pnpm | 22 / 10.28.0 | | Ran here |
| `just` | 1.21 or newer | | Ran here (1.21.0 from Ubuntu). Use only features that exist in 1.21. |
| `tauri` / `tauri-build` | =2.13.0 / =2.8.0 | 2026-11-28 | Ran here: a bare window built and stayed up on a virtual display. Locked 2026-12-16 (note 0005); the whole lock passed the 14-day rule only from 2026-12-16T16:29:14Z, because of `pin-project-lite`. Needs `icons/icon.png` (RGBA) or the build fails. |
| `rusqlite` | =0.43.0, features `bundled-sqlcipher`, `backup` | 2026-11-15 | Locked and ran 2026-12-16 (task 1.5a, note 0011): reports SQLCipher 4.20.0 community, SQLite 3.54.1, provider `openssl` (OpenSSL 3.0.13) on Linux. Brings `sqlcipher-src` 420.0.0, which needs a licence exception (note 0011); `hashlink` moved back to 0.12.2 for the 14-day rule. Do not take 0.44.0 (2026-12-10) before 2026-12-24. Since task 1.11b the versions and the provider are pinned by `crates/core/tests/vault_versions.rs`, and `just db-source-check` found the bundled source identical to upstream v4.20.0 on 2026-12-16 (note 0011). |
| `argon2` | =0.6.0, feature `zeroize` | 2026-08-27 | Locked and ran 2026-12-16 (task 1.2, note 0011): 64 MiB, 3 passes, 4 lanes took 0.135 s with `argon2` and `blake2` optimised in test builds (note 0010); unoptimised about 1.8 s (stage 1 plan, problem 2). Feature `zeroize` since the review of tasks 1.1a to 1.4 (note 0010). |
| `blake2` | =0.11.0, no default features, feature `zeroize` | 2026-08-26 | Under `argon2`; a direct line since the review of tasks 1.1a to 1.4 only to turn on `zeroize`, which `argon2`'s own feature does not (notes 0010, 0011) |
| `libc` | =0.2.191 | 2026-10-16 | Locked and ran 2026-12-16 (task 1.2, note 0011): `sysconf` for the physical memory size; the core-file limit in task 1.10. |
| `chacha20poly1305` | =0.11.0, feature `zeroize` | 2026-06-28 | Locked and ran 2026-12-16 (task 1.3a, note 0011): XChaCha20-Poly1305 with associated data. Feature `zeroize` since the review of tasks 1.1a to 1.4 (note 0010). |
| `poly1305` | =0.9.1, no default features, feature `zeroize` | 2026-07-08 | Under `chacha20poly1305`; a direct line since the stage 1 security review (finding F7) only to turn on `zeroize`, which `chacha20poly1305`'s own feature does not (notes 0010, 0011) |
| `sha2` | =0.11.1; feature `zeroize` in the core | 2026-10-12 | Locked in stage 0 (note 0007); `zeroize` in the core since the review of tasks 1.1a to 1.4 (note 0010). `hkdf` 0.13.0 was locked in task 1.3a and removed by that review: HKDF-SHA256 is two `hmac` calls, so that its intermediate key can be wiped (notes 0010, 0011). |
| `hmac` | =0.13.0, feature `zeroize` | 2026-03-29 | Locked and ran 2026-12-16 (task 1.3b, note 0011): HMAC-SHA256 for the header check; the backup manifest in task 1.8a. Since the review of tasks 1.1a to 1.4 also HKDF (task 1.3a's sub-keys and key B), with feature `zeroize` (note 0010). |
| `rand` | =0.10.4 | 2026-11-15 | Locked and ran 2026-12-16 (task 1.1a, note 0011): `rand::rngs::SysRng`. Do not take 0.10.5 (2026-12-09) before 2026-12-23. |
| `age` | =0.13.0 | 2026-12-01 | Locked and ran 2026-12-16 (task 1.6b, note 0011): generates the X25519 document key. 0.12.1 (2026-07-14), the version first checked here, is refused by `just audit` (RUSTSEC-2026-0387, RUSTSEC-2026-0620 in its dependencies); 0.13.0 marks X25519 key generation deprecated in favour of `age::pq` (stage 1 plan, problem 15). Brings `p521` 0.14.1, a security fix (RUSTSEC-2026-0662) excepted until it is 14 days old on 2026-12-24; `crypto-bigint`, `hpke`, `ml-kem` and `module-lattice` moved back for the 14-day rule. |
| `zeroize` | =1.9.2, feature `derive` | 2026-11-17 | Locked and ran 2026-12-16 (task 1.1a, note 0011) |
| `zxcvbn` | =3.1.1 | 2026-04-24 | Locked and ran 2026-12-16 (task 1.1a, note 0011). 3.1.2 (2026-11-29) is old enough but not taken: the stage 1 plan's scores were measured with 3.1.1. |
| `unicode-normalization` | =0.1.26 | 2026-10-16 | Locked and ran 2026-12-16 (task 1.1a, note 0011) |
| `serde` / `thiserror` / `clap` / `rpassword` / `tempfile` | =1.0.228 (feature `derive`) / =2.0.21 / =4.6.10 (feature `derive`) / =7.5.5 / =3.27.0 | all before 2026-11-25 | `thiserror` locked 2026-12-16 (task 1.1a, note 0011); `serde` and `tempfile` (tests only) locked and ran 2026-12-16 (task 1.3b, note 0011); `clap` and `rpassword` locked and ran 2026-12-16 (task 1.10, note 0011): `croesus vault …`, with the error texts the stage 1 plan quotes; `rpassword` reads the hidden passphrase from `/dev/tty` on Unix and has no wiping feature (note 0010). `clap` brings `anstream`, `colorchoice` and the four `anstyle` packages, published 2026-12-02 from 19:20:24Z to 19:20:32Z: past 14 days only from 2026-12-16T19:20:32Z. |
| `serde_json` | =1.0.157 | 2026-12-07 | Locked and ran 2026-12-16 (task 1.3b, note 0011): `vault.json`. Younger than 14 days: a security fix (RUSTSEC-2026-0649, -0650, -0659), excepted since note 0005; 1.0.154, the newest older version, is refused by `just audit` |
| `time` | =0.3.55, features `formatting`, `parsing` | 2026-08-01 | Locked and ran 2026-12-16 (task 1.3b, note 0011): RFC 3339 times in the header; also `croesus-fixturegen` since task 1.11b, with `croesus-core` and (tests only) `tempfile` |
| `csv` / `encoding_rs` / `toml` / `tar` | =1.4.0 / =0.8.44 / =1.2.3 (no default features; `parse`, `serde`) / =0.4.46 (no default features) | 2025-10-17 / 2026-10-30 / 2026-11-25 / 2026-05-18 | Locked 2026-12-17 (task 2.1, note 0014), in `croesus-core` only. `toml` is 1.2.3, the version the lock already held under `tauri`'s build tools, not 0.9.8 as first looked up. Do not take `tar` 0.4.47 (2026-12-14) before 2026-12-28. Whether each repository is archived is still to read: GitHub refused this session access (note 0014). |
| `quick-xml` | 0.42.0 | before 2026-11-01 | Looked up only; not used in stage 2 (the OFX reader is in-house, note 0014) |
| `cargo-deny` / `cargo-audit` | 0.22.0 / 0.23.0 | 2026-11-19 / 2026-11-10 | Prebuilt Linux binaries downloaded from each project's GitHub releases; the advisory database is reachable |
| `react`, `react-dom` | 19.3.1 | 2026-10-14 | Ran here |
| `vite` / `@vitejs/plugin-react` | 8.4.0 / 6.3.0 | 2026-11-26 / 2026-11-09 | Ran here |
| `typescript` | 7.0.2 | 2026-07-08 | Ran here (`tsc --noEmit`) |
| `vitest` / `jsdom` / `@testing-library/react` | 5.1.2 / 27.4.0 / 16.3.3 | | Ran here: one component test passed |
| `@tauri-apps/cli`, `@tauri-apps/api` | 2.13.0 | 2026-11-28 | `@tauri-apps/cli` locked and ran on 2026-12-16 (task 0.4, note 0005): built the shell and passed the smoke run. `@tauri-apps/api` looked up only (stage 3). |
| `echarts` | 6.1.0 | 2026-05-19 | Looked up only (check 5) |
| Playwright | whatever the build machine has | | The cloud machine ships 1.63.0 with its own Chromium and cannot download another. Lock `@playwright/test` to the machine's version and read the browser path from `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` when set. |

Facts the checks established:

- **Database.** A raw 32-byte key works (`PRAGMA key = "x'…'"`). The file has
  no readable header and no trace of a marker string written into it. A wrong
  key fails on the first read. `VACUUM INTO` produces an encrypted copy under
  the same key. `sqlcipher_export` into an attached database with a different
  key works, which is the route for key rotation. The backup interface works
  between two connections holding the same key.
- **Database noise.** On a wrong key SQLCipher prints `ERROR CORE …` lines to
  standard error. They hold no data, but the app must silence them
  (`PRAGMA cipher_log_level = NONE`, confirmed to work in stage 1 task 1.5a,
  2026-12-16).
- **Shell.** On Linux and on the Mac target the bare Tauri shell compiles no
  HTTP client: `reqwest` and `hyper` appear in the lock file for other
  platforms only. Check the dependency graph per target, not the lock file.
- **Interface bundle.** The built bundle contains inert address strings
  (`http://www.w3.org/…` namespaces, `https://react.dev/errors/`). A check for
  outside addresses must allow exactly those and must not be the only check:
  the browser tests fail on any outside request.
- **Linux packages** (all installed and used here): `libwebkit2gtk-4.1-dev
  libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev libssl-dev
  pkg-config build-essential xvfb webkit2gtk-driver tesseract-ocr
  tesseract-ocr-fra file curl just`.

When a task locks a version, take the newest one that is at least 14 days old
that day, record it in a decision note, and update this table.

## 5. Shared contracts

Names and shapes that cross stage boundaries. A stage plan may add to these.
It may not change one without a decision note and a matching edit here.

### 5.1 Crates and binaries

| Crate | Kind | Notes |
|---|---|---|
| `croesus-core` | library | No Tauri, no window code. Everything else depends on it. |
| `croesus-cli` | binary `croesus` | Rules in design 9.7 |
| `croesus-fixturegen` | binary | Deterministic; no clock, no system randomness. The one exception is `vault-fixture`, which made the committed vault `fixtures/vault-v1/` once with the operating system's randomness (note 0012) |
| `croesus-app` | binary | Bundle identifier `local.croesus.desktop`, product name `Croesus` |
| `croesus-testserver` | binary | Feature `test-server` only; refuses to build in release |

### 5.2 Entry points (`justfile`)

| Target | Does |
|---|---|
| `just setup` | Installs locked dependencies for Rust and the interface and switches on the commit hook. Changes no lock file. |
| `just test` | Rust tests for core, cli and fixturegen; interface unit tests |
| `just lint` | `cargo fmt --check`, `cargo clippy -D warnings` (whole workspace, app shell included, so it builds the interface bundle first), TypeScript type check |
| `just fmt` | Formats the Rust code (the interface gets a formatter in stage 3) |
| `just guards` | Proves every guard on planted violations, then runs every `scripts/check-*.sh` |
| `just audit` | `cargo deny check`, `cargo audit` |
| `just lock-report` | Every locked package with the time it was published, for decision notes |
| `just fixtures` / `just fixtures-check` | Regenerates `fixtures/`; regenerates into a temporary folder and compares |
| `just db-source-check` | Rebuilds the bundled database source from its upstream tag and compares it with the locked crate's copy (needs the network; not part of `just ci`) |
| `just build` | Builds the interface bundle and the command-line tool |
| `just build-app` | Builds the window app for the current machine |
| `just smoke-app` | Starts the built app on a virtual display for ten seconds and checks that the bundled page loaded (Linux) |
| `just mac-app` | On a Mac: prepares the machine (`scripts/setup-mac.sh`), builds the app and leaves it in `/Users/Shared/Croesus.app` for the owner to copy into Applications (`docs/build-on-my-mac.md`) |
| `just dev` | Runs the app in development mode against a fresh invented vault |
| `just e2e` | Browser tests against the test server (stage 3) |
| `just ci` | `lint`, `test`, `guards`, `audit`, `fixtures-check`: what runs on every push |

### 5.3 Errors and logging

```rust
// crates/core/src/error.rs
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error { /* one variant per failure a caller can act on */ }
impl Error { pub fn code(&self) -> &'static str; }   // stable, e.g. "vault.wrong_passphrase"
```

`Display` for `Error` prints the code and field names only. A test in each
stage feeds marker strings through failing operations and asserts that no
error text contains one.

```rust
// crates/core/src/log.rs  — rows live in the encrypted database
pub fn record(conn: &rusqlite::Connection, code: LogCode, rows: &[i64]) -> Result<()>;
```

### 5.4 The vault (stage 1 delivers; everything later consumes)

```rust
// crates/core/src/vault/mod.rs
pub enum VaultKind { Real, Invented }
pub struct VaultPaths { /* root folder */ }
impl VaultPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self;
    pub fn header(&self) -> PathBuf;      // <root>/vault.json
    pub fn database(&self) -> PathBuf;    // <root>/croesus.db
    pub fn documents(&self) -> PathBuf;   // <root>/vault/
}
pub struct Passphrase;   // Passphrase::new(&str): NFC-normalised, wiped on drop
pub struct RecoveryKey;  // generate(), parse(&str) -> Result<Self>, to_display() -> String

pub fn create(paths: &VaultPaths, passphrase: &Passphrase, kind: VaultKind,
              kdf: KdfParams) -> Result<(VaultSession, RecoveryKey)>;
pub fn unlock(paths: &VaultPaths, passphrase: &Passphrase) -> Result<VaultSession>;
pub fn recover(paths: &VaultPaths, key: &RecoveryKey, new_passphrase: &Passphrase)
              -> Result<(VaultSession, RecoveryKey)>;
// The caller shows the new recovery key with RECOVERY_WARNING, and a passphrase change's
// EARLIER_COPIES_WARNING: both keep the data key, so earlier copies still open with the old
// secrets (stage 1 security review, findings F1, F3, F35).

impl VaultSession {
    pub fn conn(&self) -> &rusqlite::Connection;
    pub fn conn_mut(&mut self) -> &mut rusqlite::Connection;
    pub fn kind(&self) -> VaultKind;
    pub fn reauth(&self, passphrase: &Passphrase) -> Result<Reauth>;
    pub fn documents(&self) -> DocumentStore<'_>;
    pub fn lock(self);                    // closes the database, wipes every key
}
```

- The core never works out where the data folder is. The caller passes it. The
  app passes `~/Library/Application Support/Croesus/`; tests pass a temporary folder.
- `Reauth` is a short-lived proof that the passphrase was just entered again.
  Every sensitive operation in design 9.2 takes a `&Reauth` parameter, so it
  cannot be called without one.
- A debug build refuses to open a vault whose kind is `Real`. It also refuses, with the
  header's own error, a vault whose header does not load, since its kind cannot be read: a
  later stage's test of restoring over a vault with a broken header runs only in a release
  build, or restores into another folder (stage 1 security review, finding F32).
- The vault folder holds only the files stage 1 puts there (`swap::holds_only_vault_files`
  lists them). A later stage that puts another file or folder in it adds the name there in
  the same commit: otherwise the repair after an interrupted swap refuses the folder
  (`vault.repair_unclear`), `backup::delete` refuses a set-aside copy of it
  (`backup.invalid reason=extra_file`) (stage 1 security review, findings F15, F28, F29),
  and rotation refuses the vault before it changes anything
  (`vault.folder_holds_other_files`), as it does for a file the owner put there; the
  caller then asks the owner to move such files out first (finding F18).
- Database changes are numbered files in `crates/core/migrations/`, applied in
  order, each in one transaction, tracked by `PRAGMA user_version`. A file is
  never edited after it is merged. A backup is taken before any is applied to a
  vault that already holds data. Stage 1 owns `0001`; each later stage takes
  the next free numbers. A build refuses, with `vault.database_too_new`, to open
  a database past its last migration, and `backup::restore` refuses a backup
  holding one before it changes anything (stage 1 security review, finding F31).
- Rows are identified by integer row ids wrapped in one small type per table
  (`AccountId(i64)`, `TransactionId(i64)`, …).

### 5.5 Money and time (stage 2 delivers)

```rust
// crates/core/src/money.rs
pub enum Currency { Usd, Eur }            // code() -> "USD" | "EUR"; both have 2 minor digits
pub struct Money { pub minor: i64, pub currency: Currency }
```

- Sign: a positive amount raises the account's balance, a negative one lowers
  it. A card purchase is negative on the card account. A card account that is
  owed money on has a negative balance.
- Dates are `time::Date`, stored as `YYYY-MM-DD` text. Instants are UTC, stored
  as RFC 3339 text. A transaction's date is the bank's date, never shifted by
  a time zone.
- Arithmetic that could overflow returns an error; it never wraps.

### 5.6 Interface commands (stage 3 delivers)

`crates/core/src/api/` defines every command as a typed request and response.
The Tauri shell and the test server both call the same dispatcher, so the two
cannot drift apart. No command takes a file path or an address from the
interface: files come from a dialog the core opens, links are opened by
identifier from a built-in table.

### 5.7 Invented data

- `croesus-fixturegen` writes every file under `fixtures/` from a fixed seed
  using its own small generator, so output never changes with a library version.
  The exception is the invented vault `fixtures/vault-v1/` and its recovery key,
  made once and kept, listed in the manifest by the hash of their bytes (note 0012).
- People, banks and merchants come from invented name tables. Account numbers
  are harmless: IBANs start `FR00`, check digits no real IBAN can have; the
  US routing number is always `000000000`; card endings run from `0000` to
  `0009`.
- Marker strings for leak tests start `CANARY-` followed by eight capitals or
  digits. Every fixture set contains some in descriptions and merchant names.
- `fixtures/manifest.json` lists every file with its SHA-256 and where it came
  from: the generator, or a layout sample (with the tool's own record).

### 5.8 Parameters (stage 3 delivers the loader)

`data/parameters/*.toml`, one entry per figure: `key`, `value`, `unit`,
`valid_from`, `valid_to`, `source_url`, `checked_on`, `note`. A test fails on
an entry with no source or no check date. No figure is entered from memory.

## 6. Review focus

The inputs and failures the design implies but that ordinary tests tend to
miss, most likely first. Each has a named test in the task that owns the code.
A reviewer checks these first.

1. **A bank file that is not what the profile expects**: another encoding, a
   byte-order mark, extra heading or footer lines, columns in a new order. It
   must reach the mapping screen or a safe diagnostic, never import nonsense
   silently. (Stage 2, CSV reader and detection.)
2. **Overlap.** The same month downloaded twice; a file and a bank connection
   covering the same days; two identical purchases on one day. No duplicates,
   no lost twins, and undo restores the exact earlier state. (Stage 2, matching
   and batches; again in stage 4.)
3. **Interruption.** Power lost while the header is being written, during
   rotation, backup, restore or a database upgrade. The vault opens afterwards
   in the old state or the new one, never neither. (Stage 1.)
4. **Typing the secret differently.** A passphrase with accents typed on
   another keyboard; a recovery key typed in lower case, with spaces, or with
   `O` for `0`, or pasted with the dashes and spaces a document changed (stage
   1 security review, finding F33). It unlocks, or the message says exactly
   which group is wrong.
   (Stage 1.)
5. **Ambiguous numbers and dates.** `03/04/2026`; `1.234,56`; `1 234,56` with
   a non-breaking space; `(12.34)`; a trailing minus; separate debit and
   credit columns; an amount in a currency other than the account's. Parsed
   exactly as the profile says, or sent to review. Never guessed. (Stage 2.)

## 7. Stages

Sizes: S is about one working session, M two to three, L four or more.
Every stage ends with `just ci` passing, the boxes ticked, and a progress-log entry.

---

### Stage 0 — Foundations (S)

Step-by-step plan: `docs/plans/stage-0-foundations.md`.
Ends with: the checks pass on every push, the repository explains itself, and
an empty app opens on the owner's Mac.

- [x] **0.1 Workspace and entry points.**
  Files: `Cargo.toml`, `rust-toolchain.toml`, `justfile`, `.gitignore`, `crates/core/`, `crates/cli/`.
  Proves it: `just test` (the command-line tool reports its version and the commit it was built from).
  Done when: `just setup`, `just test` and `just lint` pass on a fresh Linux machine.
- [x] **0.2 Build-machine scripts.**
  Files: `scripts/setup-linux.sh`, `scripts/setup-mac.sh`, `.devcontainer/`.
  Proves it: running `scripts/setup-linux.sh` twice in a row succeeds on Ubuntu 24.04.
  Done when: the Linux script holds only commands that were run and seen to work; the Mac script is marked "not yet run on a Mac" until task 0.8 runs it.
- [x] **0.3 Interface skeleton.**
  Files: `ui/` (`package.json`, `pnpm-lock.yaml`, `.npmrc`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/`).
  Proves it: `just test` runs one component test; `just build` writes `ui/dist/`.
  Done when: install scripts are off, the lock file is honoured, and the bundle check finds no outside address beyond the allowed inert strings.
- [x] **0.4 Bare app shell.**
  Files: `crates/app/` (`Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/`, `icons/`, `src/main.rs`).
  Proves it: `just build-app`; a smoke run under a virtual display stays up for ten seconds.
  Done when: the window shows the bundled page, with a strict content policy, no commands, no plug-ins.
- [x] **0.5 Guards.**
  Files: `scripts/check-no-real-data.sh`, `scripts/check-decision-note.sh`, `scripts/check-net-boundary.sh`, `scripts/check-ui-bundle.sh`, `scripts/test-guards.sh`, `deny.toml`.
  Proves it: `just guards` and `just audit`; `scripts/test-guards.sh` shows each guard failing on a planted violation.
  Done when: a commit that changes a lock file or a sensitive file without a decision note fails; a bank-file extension outside `fixtures/` fails; a networking library outside `core::net` fails.
- [x] **0.6 Invented-data generator.**
  Files: `crates/fixturegen/`, `fixtures/README.md`, `fixtures/manifest.json`.
  Proves it: `just fixtures-check`; a test shows the same seed gives identical bytes.
  Done when: the generator, its name tables, marker strings and the manifest exist. Bank files come in stage 2.
- [x] **0.7 Checks on every push.**
  Files: `.github/workflows/ci.yml`, a decision note recording each pinned action revision.
  Proves it: a push runs `just ci` on Linux and it passes.
  Done when: the workflow has read-only access and every action is pinned to a full revision.
- [x] **0.8 Mac build of the bare app. [owner]**
  Files: `.github/workflows/mac-build.yml`.
  Proves it: a run started by hand builds the app, runs `scripts/setup-mac.sh`, and publishes the app with its checksum.
  Done when: the owner has downloaded it, approved it in macOS settings and seen the empty window (check 3), and the result is in the progress log. If it will not open, record the choice between the two fallbacks in check 3.
  Result (2026-12-17, note 0009): the download did not open and no "Open Anyway" button appeared; the owner chose to build on their own Mac (`docs/build-on-my-mac.md`, `just mac-app`). Task 0.9 closes the stage once the owner reports that their own build opened.
- [ ] **0.9 Close the stage.** Tick boxes, update `README.md` status, write the progress entry including how long the stage took, so the owner can judge the rest.

---

### Stage 1 — Encrypted vault (M)

Step-by-step plan: `docs/plans/stage-1-vault.md`. Design 9.2, 9.3, 9.6, 9.7.
Ends with: a vault can be created, locked, backed up and restored; a wrong
passphrase and a tampered header both fail; a security review is done.

- [x] **1.1 Secret types and passphrases.** `vault/secret.rs`, `vault/passphrase.rs`, `data/wordlists/`. Wiped on drop; NFC; six-word generator; a strength floor for self-chosen passphrases.
  Proves it: unit tests, including two keyboard forms of the same accented passphrase.
- [x] **1.2 Passphrase hashing.** `vault/kdf.rs`. Floor, ceiling, calibration.
  Proves it: settings below the floor or above the ceiling are refused before any hashing.
- [x] **1.3 Wrapped keys and the header.** `vault/wrap.rs`, `vault/header.rs`. Sub-keys by label; `vault.json` written atomically with the previous generation kept.
  Proves it: changing any header field makes unlock fail; an interrupted write leaves a usable header.
- [x] **1.4 Recovery key.** `vault/recovery.rs`. 256 bits with a copying check; forgiving input.
  Proves it: round trip; one wrong character is caught and located.
- [x] **1.5 Encrypted database and upgrades.** `vault/db.rs`, `migrations/0001_vault.sql`. Raw key; every setting explicit and recorded; vault identifier cross-check.
  Proves it: no readable header in the file; a header from another vault is refused; upgrades apply once and back up first.
- [x] **1.6 Create, unlock, recover, change passphrase, lock.** `vault/mod.rs`, `vault/session.rs`, `vault/lockfile.rs`. The data folder and every file in it readable by the owner only; one holder at a time; debug builds open invented vaults only; `Reauth`.
  Proves it: wrong passphrase fails; recovery forces a new passphrase and a new recovery key; after `lock` the database can be opened by another holder.
- [x] **1.7 Document store.** `vault/documents.rs`. One `age` file per document under a document key kept in the database; each file tied to its record.
  Proves it: round trip; a swapped or altered file is refused.
- [x] **1.8 Backup and restore.** `vault/backup.rs`. Self-contained snapshot with header, the database copied with `VACUUM INTO` (checked on 2026-12-11 to give an encrypted copy); verified after writing; restore snapshots the present state first.
  Proves it: restore into an empty folder reproduces the vault; a damaged backup is refused; no marker string appears in a backup.
- [x] **1.9 Rotate keys.** `vault/rotate.rs`. New data key, document key and recovery key; everything re-encrypted; safe against interruption.
  Proves it: the old passphrase-derived key no longer opens anything; interrupting at each step leaves a working vault.
- [x] **1.10 Command-line tool.** `crates/cli/`. `vault create | verify | change-passphrase | recover | test-recovery | rotate | backup | restore`, within design 9.7. Crash output is a code location only and memory dumps are switched off (design 9.3).
  Proves it: end-to-end tests on invented vaults; a real vault never accepts a passphrase from anything but the prompt.
- [x] **1.11 Leak, interruption and cross-machine tests.** `crates/core/tests/`, `fixtures/vault-v1/`. Marker search over the data and temporary folders; a vault made on Linux committed as a fixture and opened by the Mac job; the database version pinned by a test.
  Proves it: `just test`; the Mac workflow opens the Linux fixture and its own vault is opened on Linux.
- [x] **1.12 Security review and close.** A reviewer who did not write the code checks the vault against design 9.2 and 9.3 and the review focus. Findings are fixed or recorded in `docs/decisions/`. Short report to the owner.

---

### Stage 2 — Ledger and file import (L)

Step-by-step plan: `docs/plans/stage-2-ledger-import.md`. Design 11.1, 11.2, 11.5 (currencies), 9.6 (export), 9.9 (layout sample), 12.
Ends with: invented bank files in every format import cleanly and without duplicates.
Before starting: check 1 (owner's banks and formats; fallback is the mapping route).

- [x] **2.1 Money, dates and number reading.** `money.rs`, `time.rs`, `import/numbers.rs`. Proves it: the cases in review focus 5.
- [x] **2.2 Ledger tables and rules.** `migrations/`, `ledger/`. Institutions, accounts, transactions, splits, a minimal category table. Proves it: the database itself refuses a changed original description; the ledger interface cannot write a transaction with no split or with splits that do not add up; an invariant check that runs after every import and inside `vault verify` finds none. (2026-12-17: the check and `ledger::verify` are built here; task 2.9a runs the check after every import and task 2.15 makes `croesus vault verify` call `ledger::verify`, as the stage 2 plan's self-review assigns.)
- [x] **2.3 Invented bank files.** `crates/fixturegen/`, `fixtures/bank/`. US and French CSV layouts, OFX in both forms, QFX, QIF; overlapping periods; identical twins. Proves it: `just fixtures-check`. (2026-12-17: the invented rate file `fixtures/rates/ecb-history-invented.csv` is written here too, for task 2.11a; the generator's choices are in note 0007.)
- [x] **2.4 CSV reader and profiles.** `import/csv.rs`, `import/profile.rs`, `import/detect.rs`, `data/import-profiles/`. Unknown layouts produce a mapping proposal, never a guess. Proves it: review focus 1. (2026-12-17: the heading words and the builder's choices are in note 0015.)
- [x] **2.5 OFX and QFX reader.** `import/ofx.rs`. Both forms, bank and card, closing balance cross-check. Proves it: sample files and deliberately broken input. (2026-12-17: the reader reads the closing balance; task 2.9a checks it. The OFX lists and the builder's choices are in note 0015.)
- [x] **2.6 QIF reader.** `import/qif.rs`. Best effort; ambiguous dates go to review. (2026-12-17: a file whose dates fit both orders imports nothing until the order is stated, rather than sending its rows to review one by one, as the stage 2 plan's decision 10 says; task 2.15 gives the order with `--date-order`. The QIF lists and the builder's choices are in note 0015.)
- [x] **2.7 Normalising and fingerprints.** `import/normalise.rs`. Cleaned description; fingerprint with a counter. (2026-12-17: the card-payment words and the builder's choices are in note 0015; the cleaning is version 1, and changing it means recomputing every stored fingerprint, stage 2 plan decision 11.)
- [x] **2.8 Matching.** `import/matcher.rs`. Three layers; merge only on exactly one candidate; rows from one file never merge; pending replaced by posted. Proves it: review focus 2. (2026-12-17: `decide` is a pure function; task 2.9a writes its decisions, and a pending row whose amount changed becomes a question that answering `Merged` settles there. The thresholds are `Settings` in `settings.rs`, not yet stored; the builder's choices are in note 0016.)
- [x] **2.9 Batches, undo and the review queue.** `import/batch.rs`, `ledger/review.rs`. Proves it: import then undo leaves the database byte-for-byte equal in content to before. (2026-12-17: the test compares every table but `import_batches`, whose row stays with its undo time, and `log`, which records the undo, as the stage 2 plan's problem 5 says. Answers to questions are written under the asking batch, so undoing it undoes them too; the builder's choices are in notes 0017 and 0018.)
- [ ] **2.10 Transfers and deferred-debit cards.** `ledger/transfer.rs`. Linked pairs; card settlements not counted twice.
- [ ] **2.11 Exchange rates.** `fx.rs`. From the owner's own transfers, by hand, and from the central bank's file dropped in. Nearest rate within 7 days, otherwise none. Needs a look at the real file layout: ask the owner to allow `www.ecb.europa.eu` on the build machine, or build from an invented sample and mark it unconfirmed.
- [ ] **2.12 Manual entry.** `ledger/manual.rs`. Add and edit a transaction and its splits through the same pipeline.
- [ ] **2.13 Export.** `export/`. One CSV per kind of record and a Beancount journal; encrypted bundle by default; plain only with an explicit choice and `Reauth`. Secrets, raw responses and logs never exported.
- [ ] **2.14 Layout sample and safe diagnostic.** `import/layout_sample.rs`, `import/diagnostic.rs`. Same layout, every value regenerated, preview before saving. Proves it: no value from the input appears in the output.
- [ ] **2.15 Command-line tool and close.** `croesus import | undo | export | layout-sample | rates`. An end-to-end test imports every invented file twice and finds no duplicate. Short report to the owner.

---

### Stage 3 — The app and its charts (L)

Design 9.2 (locking), 9.5, 11.4, 11.5, 11.7 (simple targets), 11.11, 11.12.
Ends with: the owner opens the app on the Mac and sees their spending visually. First release.
Before starting: checks 2, 4, 5. Write `docs/plans/stage-3-app.md` after task 3.1.

- [ ] **3.1 Screen designs. [owner]** Files: `docs/screens/`. Drawings of every screen in design 11.5 plus setup, unlock, import, mapping and review. Done when the owner has approved them.
- [ ] **3.2 Command layer and test server.** `core/src/api/`, `crates/testserver/`. Every command typed and listed; none returns a secret or takes a path or address. A panic inside a library the core calls (such as `age`'s when the operating system's randomness fails while a document is sealed: stage 1 security review, finding F12) is either caught at the command boundary and answered with `system.random_unavailable`, or ends the app with a code location only; this task decides which, and tests it. The test server makes its own invented vault in a temporary folder, listens on the local machine only, on a random port with a per-run token. Proves it: a test lists the commands and compares with the approved list.
- [ ] **3.3 Shell hardening.** `crates/app/`. Permissions listed one by one; no navigation, no new windows; developer tools off in release; no stored state; window restoration off; protected content; outside links by identifier; crash output a code location only, memory dumps off. Proves it: a test reads the configuration and fails on any broad permission.
- [ ] **3.4 Setup, unlock and locking.** Separate short-lived unlock window; setup with the generated passphrase, typing the recovery key back; a recovery shows the new key with `RECOVERY_WARNING` and a passphrase change shows `EARLIER_COPIES_WARNING` (stage 1 security review, findings F1, F3, F35); checks for FileVault and automatic login, choice of backup destination; a vault folder (or one the swap names beside it) that is a symbolic link is refused by the core with `vault.folder_unusable reason=link`, and setup says so in plain words (stage 1 security review, findings F19 and F26). Lock destroys the interface process and ends the session. Before a session stays open, the copies of secrets that libraries leave unwiped (note 0010, stage 1 security review, findings F6 and F7) are cleared, or the owner accepts them in plain words: on the heap the passphrase, from `zxcvbn`, the normaliser and the input libraries (for example a memory allocator that wipes what is freed, in each binary); on the stack key A, the data key, the recovery key and what gives key B and the database key, from `argon2`, `hmac` and `sha2` (for example keys derived on a thread of their own whose stack is wiped before it ends). Idle, sleep, screen lock and menu command; sleep delayed until locked. Proves it: Linux tests for the state machine; Mac hooks checked by the owner in 3.13.
- [ ] **3.5 Categories, payees and rules.** `core/src/categorise/`, `data/categories/`. Default two-level list mapped to two published reference lists; alias table; ordered rules; an offer to make a rule after three consistent choices. **[owner]** sees the category list.
- [ ] **3.6 Import in the app.** Drop or choose a file, profile detection, mapping screen, batch list with undo, the offer to delete the source file, layout sample and safe diagnostic.
- [ ] **3.7 Charts and views.** One chart wrapper around ECharts; Overview, Trends, Income, Cash flow, Calendar, Transactions, Drill-down (category then merchant); filters; USD/EUR switch; both currencies side by side when no rate exists. `core/src/report/` produces every number; the interface only draws. Proves it: check 5; report tests on invented data with hand-worked totals.
- [ ] **3.8 Simple monthly targets.** One amount per category in a chosen currency.
- [ ] **3.9 Suggestions and parameters.** `core/src/suggest/`, `core/src/params.rs`, `data/parameters/`. Rule runner; done, snooze, dismiss; first rules (review backlog, category above its six-month average, backup age, a figure overdue for checking).
- [ ] **3.10 Network policy.** `core/src/net/` with an empty host list and an empty list of addresses the app may hand to the browser; the code checks from 0.5 tightened; **the sealed-network test**: the app and the full browser test run inside a network with no route out while every connection attempt and name lookup is recorded, and any attempt fails the test. Proves it: the test passes, and fails when a connection is planted.
- [ ] **3.11 Leak test, demo vault and browser tests.** The marker search over a full import-and-view cycle; a built-in demo vault; Playwright tests against the test server that fail on any outside request.
- [ ] **3.12 Backups and export in the app.** Daily while open, when `backup::backup_due` says so (a last backup dated in the future counts as due: stage 1 security review, finding F36); before upgrades; the overview shows the age of the newest backup held off the Mac; the destination is stored (`settings::set_backup_destination`) before a backup is written to it, so that a vault restored from that backup still knows it; a rotation refused with `vault.folder_holds_other_files` says plainly to move the other files out of the vault folder first (stage 1 security review, finding F18); after a rotation, the older copies the core lists (backups, unfinished backups, vault folders a restore set aside, whole copies taken before an upgrade) are shown with a way to delete each (`backup::delete`); a restore with the recovery key goes straight on to the recovery (`RestoreReport::needs_recover`), and if that step fails the app says plainly that the key typed still opens the vault and the recovery must be finished (stage 1 security review, finding F23); export through a save dialog the core opens, with a warning for synced folders.
- [ ] **3.13 The real Mac build. [owner]** The Mac workflow builds the app, runs the core tests and the marker search there. The owner installs it, creates their vault, imports their own files, makes layout samples for each bank, and walks through a written checklist (unlock, import, lock, sleep, restore a backup). An About screen shows the commit the app was built from and the licence notices of the bundled components. Expect several rounds.
- [ ] **3.14 Close.** Profiles built from the owner's layout samples; tag `v0.1.0`; progress entry.

---

### Stage 4 — Bank connections (L)

Design 9.4, 9.5, 11.3, appendix A. Ends with: US and French accounts sync; a security review is done.
Before starting: checks 6, 10, 16. The build machine needs `api.enablebanking.com` allowed (ask the owner) and a throwaway Enable Banking test application that the owner registers with a public key the builder supplies. Write `docs/plans/stage-4-connections.md`.

- [ ] **4.1 Confirm checks 6, 10 and 16** from the services' own pages; decision notes.
- [ ] **4.2 Connector interface and storage.** `core/src/connect/mod.rs`. Link, list accounts, balances, transactions since a date, health and consent expiry, revoke. Connection tables; encrypted archive of raw responses that never holds a sign-in exchange; write-only secrets.
- [ ] **4.3 The network client.** `core/src/net/`. Secure connections only, no redirects, proxies ignored, bundled certificate authorities, compiled-in hosts, returned addresses validated. Test hosts only behind a feature that cannot be combined with a release build and opens only invented vaults.
- [ ] **4.4 SimpleFIN.** `connect/simplefin.rs`. Claim once with the stated failure message; strict parsing of the access address into separate fields, stripped from every error; `version=2`; at most 24 requests a day; 90-day steps backwards; 5-day overlap; a random minute. Proves it: recorded demo responses with credentials scrubbed.
- [ ] **4.5 Enable Banking.** `connect/enablebanking.rs`. Key generated in the app, only the public half leaves; signed token valid at most 24 hours; bank list filtered by country; link by pasted return address with a one-time value that lives ten minutes; "longest" first fetch, then default; continuation values followed and repeats ignored; consent expiry; accounts re-matched by fingerprint after renewal; no customer-presence details; six-hour wait after a rate limit. Proves it: recordings from mock banks.
- [ ] **4.6 Sync timing.** Only while open and unlocked; one scheduled SimpleFIN and two scheduled Enable Banking syncs a day; manual sync inside each daily limit; the idle timer held during a link or first download; one failing connection never stops the others.
- [ ] **4.7 Connection screens.** Linking, reconnect state, expiry warning from two weeks before, the lost-Mac checklist, "replace connection credentials", passphrase again to link or replace, the host shown before the browser opens.
- [ ] **4.8 Central-bank rates.** Optional, off by default.
- [ ] **4.9 Tests.** The sealed-network test with the three hosts allowed and nothing else; overlap between files and connections (review focus 2).
- [ ] **4.10 Security review, then real links. [owner]** Review as in 1.12, covering 9.4 and 9.5. Then the owner signs up, links real banks on the Mac, and reports.

---

### Stage 5 — Planning and capital figures (M)

Design 11.7, 11.9 (stage 5 part). Ends with: the owner sets targets, compares plans, and sees how much is free to invest. Write `docs/plans/stage-5-planning.md`.

- [ ] **5.1 Targets with rollover**, counting other-currency spending at the day's rate or showing it beside the target, uncounted.
- [ ] **5.2 Schedules and the bill calendar.** Proposed after three regular occurrences; confirmed by the owner.
- [ ] **5.3 Forecast.** Balance per account for 90 days; low-balance warnings.
- [ ] **5.4 Goals.**
- [ ] **5.5 Scenarios.** Up to four against the baseline.
- [ ] **5.6 Capital figures.** Savings rate (definition shown and adjustable), emergency cushion, investable surplus, balances entered by hand, net worth over time, the owner's "next dollar or euro" list. Proves it: each figure against a hand-worked invented month.
- [ ] **5.7 The 50/30/20 overlay.**
- [ ] **5.8 New suggestions** (subscription price rises, savings rate against target, money above the cushion) and the new overview panels.

---

### Stage 6 — Debts (M)

Design 11.8. Ends with: a payoff plan for every debt. Before starting: check 14. Write `docs/plans/stage-6-debts.md`.

- [ ] **6.1 Check 14**: how a US APR and a French TAEG are each defined, from official sources.
- [ ] **6.2 Debt records and rate periods.**
- [ ] **6.3 Repayment schedules.** Computed for US fixed-rate loans; the lender's own schedule for French loans, with insurance and the early-repayment charge. Proves it: published worked examples for loan schedules, cited.
- [ ] **6.4 US card behaviour.** Daily interest, loss of the grace period, how payments above the minimum are applied. Proves it: the regulator's published worked examples, cited.
- [ ] **6.5 Payoff planner.** Three orders side by side; deferred-interest deadlines first.
- [ ] **6.6 Pay down or invest.** Both outcomes under the owner's assumptions; no recommendation.
- [ ] **6.7 Views, suggestions, and the interest share in the savings rate. [owner]** enters their debts.

---

### Stage 7 — Receipts and invoices (L)

Design 9.3 (inbox), 11.6. Ends with: a photographed receipt shows as items in the spending view. Before starting: checks 4, 7, 8. Write `docs/plans/stage-7-receipts.md`.

- [ ] **7.1 The inbox folder.** Owner-only, kept out of Time Machine and Spotlight, taken in at unlock, ordinary finished files only, originals deleted only after the encrypted copy is read back.
- [ ] **7.2 Document records and safe viewing.** Re-encoded picture or plain text, from memory. PDF bank statements can be filed as documents; they are not parsed.
- [ ] **7.3 Text recognition.** `ocr-helper/` (Swift; image bytes in, text out; no paths, no files); the interface it sits behind; Tesseract for Linux tests; saved recognition output as fixtures.
- [ ] **7.4 Readers.** Embedded invoice data, PDF text, recognition, in that order; `.eml` and `.mbox` in memory with size limits; outside references in XML off. Proves it: deliberately broken input.
- [ ] **7.5 Understanding a receipt.** Country-aware rules; accepted automatically only when the lines add up.
- [ ] **7.6 Linking to transactions.** One candidate or review; splits replaced; logged; one-step undo.
- [ ] **7.7 Item drill-down** and saving recognised text with every value regenerated.
- [ ] **7.8 Leak test with recognition; iPhone import. [owner]** The Mac job builds the helper and runs it on invented receipt pictures.

---

### Stage 8 — Credit (L)

Design 11.10. Ends with: bureau reports import and the French lender's view is shown. Before starting: checks 10b, 11, 12, 13. Write `docs/plans/stage-8-credit.md`.

- [ ] **8.1 Checks 11 to 13**; every figure entered in `data/parameters/` from its primary source.
- [ ] **8.2 US report import.** Three readers into one shape, built from layout descriptions; a review screen after every import; full manual entry. **[owner]** makes layout descriptions.
- [ ] **8.3 Differences** over time and between bureaus.
- [ ] **8.4 Utilisation** with the regulator's markers and a statement-date reminder.
- [ ] **8.5 Score log and guidance cards.** Scores typed in, never computed.
- [ ] **8.6 The French view.** Debt-service ratio with typed-in income, loan length, what-if; *reste à vivre*; account conduct; down payment; usury check; Banque de France log.
- [ ] **8.7 New suggestions.**

---

### Stage 9 — Investments (L, optional)

Design 11.9 (stage 9 part). **Do not start without the owner's confirmation** (owner question on investment tracking). Before starting: check 15. Write `docs/plans/stage-9-investments.md`.

- [ ] **9.1 Confirmation recorded; check 15.**
- [ ] **9.2 Securities, holdings, transactions and prices.** No online price lookup.
- [ ] **9.3 Broker file import.**
- [ ] **9.4 Other assets valued by hand.**
- [ ] **9.5 Returns and allocation.** Time-weighted and money-weighted, both currencies. Proves it: published worked examples.
- [ ] **9.6 Account types and limits** in the parameters file.

The design's "possible later additions" are not planned here. Each needs the
owner's opt-in and its own short design first.

## 8. Checks to confirm, tied to tasks

From design section 15. Do each before the task shown.

| # | Check | Who | Before task |
|---|---|---|---|
| 1 | The owner's banks, account kinds and file formats | Owner | 2.4 (fallback: mapping) |
| 2 | Which download formats US and French banks really offer | Builder, from layout samples | 3.14 |
| 3 | A downloaded, unsigned app opens on the owner's Mac | Owner | 0.8 |
| 4 | The Mac model and macOS version | Owner | 3.13, 7.3 |
| 5 | ECharts flow and nested-block charts under the strict content policy | Builder | 3.7 |
| 6 | A return address Enable Banking accepts that cannot reach a real website; sign-in hosts for the browser list | Builder, test mode | 4.5 |
| 7 | *Import from iPhone* into the inbox folder | Owner | 7.8 |
| 8 | Receipt layout conventions per country | Builder | 7.5 |
| 9 | The Mac sandbox with a locally approved build | Builder with owner | later addition |
| 10 | Where the owner lives most of the year | Owner | 4.1 |
| 10b | Whether the owner has US credit files and a US address | Owner | 8.2 |
| 11 | AnnualCreditReport.com reachability and what each download looks like | Owner | 8.2 |
| 12 | France: no score, the registers, how to check one's own file | Builder, official sources | 8.6 |
| 13 | French home-loan figures and the usury rate | Builder, official sources | 8.1 |
| 14 | TAEG and APR definitions | Builder, official sources | 6.1 |
| 15 | Contribution limits and regulated rates | Builder, official sources | 9.6 |
| 16 | No personal tier at the business aggregators; any new service for individuals | Builder | 4.1 |
| 17 | GitHub's Mac build allowance for a private repository | Builder | 0.8, if the repository is made private |
| 18 | Which hidden files the Mac writes into a backup folder it has shown on a drive formatted FAT or exFAT (AppleDouble `._` files). Restore and delete accept `.DS_Store` but refuse any other file the manifest does not list (stage 1 security review, finding F27) | Owner, on the Mac | 3.12 |
| 19 | On the Mac's disk, which ignores the case of letters and the form of accents in names: a backup destination or restore source that names the vault folder in another spelling is still refused as inside the vault (stage 1 security review, not checked: no reviewer had a Mac) | Builder, Mac workflow | 3.12 |
| 20 | On a drive formatted exFAT (a disk image is enough) and on a network drive: what flushing a folder (`F_FULLFSYNC`) and making a file private do there, and which code a backup or restore gives when either fails (stage 1 security review, not checked) | Builder, Mac workflow, for exFAT; owner, for a network drive only if they use one | 3.12 |
| 21 | Whether the Finder writes `.DS_Store` into a backup folder it has shown. Restore and delete accept it; check 18 covers the other hidden files (stage 1 security review, not checked) | Owner, on the Mac | 3.12 |
| 22 | Whether Terminal's saved window contents, restored after a restart, keep a recovery key that `croesus vault create` printed, and how to clear them; on an invented vault (stage 1 security review, not checked) | Owner, on the Mac | 3.13 |
| 23 | The hidden passphrase prompt of `croesus` in Terminal: nothing typed is shown, and a pasted passphrase works; on an invented vault (stage 1 security review, not checked: the reviewers had no terminal) | Owner, on the Mac | 3.13 |

## 9. Where each part of the design is built

| Design section | Built in |
|---|---|
| 9.1 assumptions (FileVault, automatic login) | 3.4 |
| 9.2 keys, unlock, recovery, rotation | 1.1–1.6, 1.9; locking triggers 3.4 |
| 9.3 storage, no plaintext, demo vault | 1.5, 1.7, 1.11, 3.11; inbox 7.1 |
| 9.4 secrets | 4.2, 4.4, 4.5, 4.7 |
| 9.5 network policy | 0.5, 3.3, 3.10, 4.3, 4.9 |
| 9.6 backups and export | 1.8, 2.13, 3.12 |
| 9.7 command-line tool | 1.10, 2.15 |
| 9.8 building and dependencies | 0.5, 0.7, 0.8, 1.11 |
| 9.9 builder rules, layout sample, safe diagnostic | `AGENTS.md`, 0.5, 0.6, 2.14 |
| 10 architecture and layout | 0.1–0.4, 3.2 |
| 11.1 pipeline, 11.2 files | 2.4–2.10, 2.12 |
| 11.3 bank connections | 4.2–4.7 |
| 11.4 categories, payees, rules | 3.5 |
| 11.5 views and two currencies | 2.11, 3.7 |
| 11.6 receipts and invoices | 7.1–7.8 |
| 11.7 budget and planning | 3.8, 5.1–5.5, 5.7 |
| 11.8 debts | 6.2–6.7 |
| 11.9 capital | 5.6, 9.2–9.6 |
| 11.10 credit | 8.2–8.6 |
| 11.11 parameters | 3.9, then every stage that adds a figure |
| 11.12 suggestions | 3.9, 4.7, 5.8, 6.7, 8.7 |
| 12 data model | 1.5, 2.2, then each stage's own tables |
| 13 working across tools | `AGENTS.md`, this file, `docs/progress.md` |
| 14 testing | each task's "proves it"; 1.11, 3.10, 3.11 |
| 17 what the owner does | the **[owner]** tasks |
