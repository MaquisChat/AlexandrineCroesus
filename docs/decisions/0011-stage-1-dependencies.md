# 0011 — Stage 1 dependencies and licences

- **Date:** 2026-12-16
- **Stage and task:** 1.1a; every later stage 1 task that adds a crate adds its row
- **Status:** decided

## What was decided

- **2026-12-16, task 1.1a. Versions live in `[workspace.dependencies]`.** New
  against plan section 4: `hmac`, `serde_json`, `libc`, each chosen under the
  14-day rule; every crate of the stage is listed in the note with its
  publication time.
- **2026-12-16, task 1.1b. The EFF word list is vendored data, not a
  crate**: `data/wordlists/eff_large_wordlist.txt`, licensed CC BY 4.0 as
  the EFF's copyright policy states it (quoted, with where it is stated, in
  `data/wordlists/README.md`; the stage plan had said CC BY 3.0 US, see note
  0010). `just audit` reads the licences of crates and interface packages,
  not of files under `data/`, so the licence is recorded there and here. No
  crate was added or changed: the generator draws through
  `secret::random_array` (`rand`, task 1.1a) and the test of the file uses
  `sha2`, as the line under the table says.
- **2026-12-16, task 1.3b. `serde_json` is locked at 1.0.157 although
  younger than 14 days**: a security fix (RUSTSEC-2026-0649, -0650, -0659);
  the older versions are refused by `just audit`.
- **2026-12-16, review of tasks 1.1a to 1.4. The key-handling crates are
  locked with their `zeroize` features** (`argon2`, `chacha20poly1305`,
  `hmac`; `sha2` in the core manifest; `blake2` through a direct line that
  exists only for that feature), and `hkdf` is removed: HKDF-SHA256 is two
  `hmac` calls. Versions are unchanged. Reason: note 0010.
- **2026-12-17, stage 1 security review, finding F7. `poly1305` gets a
  direct line only to turn on its `zeroize` feature**, as `blake2` did:
  `chacha20poly1305`'s own feature turns on `chacha20`'s but not
  `poly1305`'s, so the Poly1305 state of each wrap was dropped unwiped.
  Version unchanged (0.9.1, already in the lock); `Cargo.lock` gains only
  the two dependency lines. Reason: note 0010.
- **2026-12-16, task 1.5a. One licence exception**: `sqlcipher-src` may carry
  `blessing` and `WTFPL` (SQLite's public-domain text; libtomcrypt files that
  are not compiled). The general allow list is unchanged.
- **2026-12-16, task 1.6b. `age` is locked at 0.13.0, not 0.12.1**, which
  `just audit` refuses; with it `p521` 0.14.1, a security fix younger than
  14 days. Documents stay X25519 files: `Identity::generate` is marked
  deprecated in favour of `age::pq`, and the one call carries
  `#[allow(deprecated)]`. (Since the stage 1 security review, finding F4,
  nothing calls it: the core draws the key and writes its text; note 0010.)
- **2026-12-16, task 1.11b. `just db-source-check`** compares the bundled
  database source with the upstream tag `v4.20.0` (commit
  `355d4db92d3404e71faa8088d071a71d767807f4`); result on the day it is run.

## Crates

Publication times as the crates.io index gave them on the day of the task
(`just lock-report`).

| Crate | Exact version | Published | Why | Task |
|---|---|---|---|---|
| `thiserror` | 2.0.21 | 2026-09-23T20:24:07Z | The error type of section 5.3 | 1.1a |
| `zeroize` (feature `derive`) | 1.9.2 | 2026-11-17T14:47:39Z | Wiping secrets | 1.1a |
| `rand` | 0.10.4 | 2026-11-15T13:54:26Z | `rand::rngs::SysRng`, the operating system's randomness | 1.1a |
| `unicode-normalization` | 0.1.26 | 2026-10-16T23:28:29Z | NFC | 1.1a |
| `zxcvbn` | 3.1.1 | 2026-04-24T16:38:30Z | Strength floor for typed passphrases | 1.1a |
| `argon2` (feature `zeroize`) | 0.6.0 | 2026-08-27T16:54:18Z | Key A (Argon2id) | 1.2 |
| `blake2` (no default features; feature `zeroize`) | 0.11.0 | 2026-08-26T13:23:38Z | Not in plan section 4 until the review. Under `argon2`; a direct line only to turn on `zeroize` | review |
| `libc` | 0.2.191 | 2026-10-16T22:56:46Z | Not in plan section 4 until this task. Physical memory size (`sysconf`); the core-file limit (task 1.10) | 1.2 |
| `chacha20poly1305` (feature `zeroize`) | 0.11.0 | 2026-06-28T17:41:38Z | Wrapping the data key (XChaCha20-Poly1305 with associated data) | 1.3a |
| `poly1305` (no default features; feature `zeroize`) | 0.9.1 | 2026-07-08T16:33:33Z | Not in plan section 4 until the security review. Under `chacha20poly1305`; a direct line only to turn on `zeroize` (finding F7) | review |
| `hkdf` (removed by the review) | 0.13.0 | 2026-03-30T14:36:50Z | Was: sub-keys of the data key and key B (HKDF-SHA256), now two `hmac` calls | 1.3a |
| `hmac` (feature `zeroize`) | 0.13.0 | 2026-03-29T23:19:21Z | Not in plan section 4 until this task. HMAC-SHA256 for the header check (and the backup manifest, task 1.8a); since the review also HKDF | 1.3b |
| `serde` (feature `derive`) | 1.0.228 | 2025-09-27T16:51:35Z | The header's structure (and the manifest's, task 1.8a) | 1.3b |
| `serde_json` | 1.0.157 | 2026-12-07T03:08:15Z | Not in plan section 4 until this task. Reading and writing `vault.json`. Younger than 14 days: a security fix, excepted since note 0005 | 1.3b |
| `time` (features `formatting`, `parsing`) | 0.3.55 | 2026-08-01T08:08:34Z | Times passed in, written and read as RFC 3339 | 1.3b |
| `tempfile` (dev only) | 3.27.0 | 2026-03-11T00:20:04Z | Temporary folders in tests | 1.3b |
| `rusqlite` (features `bundled-sqlcipher`, `backup`) | 0.43.0 | 2026-11-15T09:44:41Z | The encrypted database (SQLCipher 4.20.0 community, SQLite 3.54.1, bundled through `sqlcipher-src` 420.0.0) | 1.5a |
| `age` (default features: `legacy`) | 0.13.0 | 2026-12-01T18:54:52Z | The document key (task 1.6b) and document files (task 1.7). Plan section 4 named 0.12.1, which `just audit` refuses (RUSTSEC-2026-0387 in `crypto-bigint` 0.5.5, RUSTSEC-2026-0620 in `curve25519-dalek` 4.1.3, no fix in its range). The feature `legacy` is what generates and encrypts to X25519 keys in 0.13.0; `plugin` (which runs other programs) and `ssh` stay off | 1.6b |
| `clap` (feature `derive`, default features on) | 4.6.10 | 2026-11-24T21:41:19Z | The arguments of `croesus` (`croesus vault …`); its parse errors are the usage texts | 1.10 |
| `rpassword` | 7.5.5 | 2026-11-10T22:54:04Z | The hidden passphrase prompt of `croesus`, read from the terminal (`/dev/tty` on Unix) | 1.10 |

`croesus-cli` also takes `zeroize`, `time` and (tests only) `tempfile` from
the table above since task 1.10; their versions are unchanged.

`croesus-fixturegen` takes `croesus-core` (the workspace's own crate, by
path), `time` and (tests only) `tempfile` from the table above since task
1.11b, for its `vault-fixture` subcommand (note 0012); their versions are
unchanged.

`sha2` 0.11.1 (stage 0, note 0007) is now also a dependency of
`croesus-core`, for the word-list check of task 1.1b. Task 1.3a uses it as the
hash under HKDF. Since the review the core manifest gives it the feature
`zeroize`.

## Why

The versions are the ones `docs/plans/stage-1-vault.md` names. On
2026-12-16 each was older than 14 days. Newer versions seen that day:
`rand` 0.10.5 (2026-12-09, too young); `zxcvbn` 3.1.2
(2026-11-29T12:29:41Z, older than 14 days). `zxcvbn` stays at 3.1.1 although
plan section 4 says to take the newest version old enough: the stage plan
pins 3.1.1 and its test scores were measured with it, and 3.1.2 asks for
newer `fancy-regex` and `itertools` series. Moving to 3.1.2 is a separate
change with its own note.

Task 1.3a, read in the crates.io index on 2026-12-16: `chacha20poly1305`
0.11.0 and `hkdf` 0.13.0 are the newest versions of each (only release
candidates came before them), so section 4's rule and the stage plan agree.

Task 1.3b, read in the crates.io index on 2026-12-16: `hmac` 0.13.0,
`time` 0.3.55 and `tempfile` 3.27.0 are the newest versions of each; for
`serde`, 1.0.229 is yanked and 1.0.230 (2026-12-08) is too young, so 1.0.228
is the newest that qualifies. `serde_json` 1.0.157 is the newest version and
the security exception above. Section 4's rule and the stage plan agree.

Task 1.6b, read in the crates.io index on 2026-12-16: `age` 0.13.0 is the
newest version (after 0.12.1 and 0.11.5), so section 4's rule and the stage
plan agree once 0.12.1 is refused.

Task 1.10, read in the crates.io index on 2026-12-16: `clap` 4.6.10 and
`rpassword` 7.5.5 are the newest versions of each, so section 4's rule and the
stage plan agree.

Task 1.5a, read in the crates.io index on 2026-12-16: `rusqlite` 0.44.0
(2026-12-10T13:41:03Z, with `libsqlite3-sys` 0.41.0) is too young, so 0.43.0
is the newest that qualifies; section 4's rule and the stage plan agree.
`sqlcipher-src` 421.0.0 (SQLCipher 4.21.0, 2026-12-01) and 422.0.0 (4.22.0,
2026-12-16) exist, but `libsqlite3-sys` 0.40.0 asks for the 420 series.

## Task 1.1a: what the lock gained

`Cargo.lock` went from 409 packages to 428 (19 new). `cargo fetch` chose
nothing younger than 14 days: `just guards` printed no `try:` line and no
version was moved back.

| Package | Version | Published | Licence |
|---|---|---|---|
| bit-set | 0.8.0 | 2024-07-16 | Apache-2.0 OR MIT |
| bit-vec | 0.8.0 | 2024-07-16 | Apache-2.0 OR MIT |
| chacha20 | 0.10.2 | 2026-08-27 | MIT OR Apache-2.0 |
| darling, darling_core, darling_macro | 0.20.11 | 2025-03-28 | MIT |
| derive_builder, derive_builder_core, derive_builder_macro | 0.20.2 | 2024-10-08 | MIT OR Apache-2.0 |
| either | 1.19.0 | 2026-10-06 | MIT OR Apache-2.0 |
| fancy-regex | 0.18.0 | 2026-04-24 | MIT |
| itertools | 0.14.0 | 2024-12-31 | MIT OR Apache-2.0 |
| lazy_static | 1.5.1 | 2026-10-01 | MIT OR Apache-2.0 |
| rand | 0.10.4 | 2026-11-15 | MIT OR Apache-2.0 |
| rand_core | 0.10.1 | 2026-04-13 | MIT OR Apache-2.0 |
| unicode-normalization | 0.1.26 | 2026-10-16 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| zeroize | 1.9.2 | 2026-11-17 | Apache-2.0 OR MIT |
| zeroize_derive | 1.5.0 | 2026-06-12 | Apache-2.0 OR MIT |
| zxcvbn | 3.1.1 | 2026-04-24 | MIT |

Already in the lock and now also used by the core: `getrandom` 0.4.3 (under
`SysRng`), `regex` 1.13.2 and `time` 0.3.55 (under `zxcvbn`), `tinyvec`
1.13.3, `thiserror` 2.0.21.

`just audit` ended `advisories ok, bans ok, licenses ok, sources ok`;
`cargo audit` found no vulnerability and printed one warning, not silenced:
`chrono` 0.4.45 is unmaintained (RUSTSEC-2026-0543), as in stage 0. No
licence was added to `deny.toml`.

## Task 1.2: what the lock gained

`Cargo.lock` went from 428 packages to 435 (7 new). `libc` 0.2.191 was
already in the lock (under `getrandom` and others); `argon2` brings its
default features (`alloc`, `getrandom`, `password-hash`), as the plan's line
`argon2 = "=0.6.0"` asks. `cargo fetch` chose `ctutils` 0.4.9
(2026-12-06T20:20:55Z, too young); `just guards` printed one `try:` line and
`cargo update -p ctutils@0.4.9 --precise 0.4.8` moved it back. The second run
printed none.

| Package | Version | Published | Licence |
|---|---|---|---|
| argon2 | 0.6.0 | 2026-08-27 | MIT OR Apache-2.0 |
| base64ct | 1.8.3 | 2026-01-12 | Apache-2.0 OR MIT |
| blake2 | 0.11.0 | 2026-08-26 | MIT OR Apache-2.0 |
| cmov | 0.5.4 | 2026-05-28 | Apache-2.0 OR MIT |
| ctutils | 0.4.8 | 2026-11-02 | Apache-2.0 OR MIT |
| password-hash | 0.6.1 | 2026-04-08 | MIT OR Apache-2.0 |
| phc | 0.6.1 | 2026-03-09 | Apache-2.0 OR MIT |

`digest` 0.11.3 now also uses `ctutils`. `just audit` ended `advisories ok,
bans ok, licenses ok, sources ok`; `cargo audit` found no vulnerability and
printed the same single warning as in task 1.1a (`chrono` 0.4.45,
RUSTSEC-2026-0543, unmaintained), not silenced. No licence was added to
`deny.toml`.

## Task 1.3a: what the lock gained

`Cargo.lock` went from 435 packages to 443 (8 new). `cargo fetch` chose
nothing younger than 14 days: `just guards` printed no `try:` line and no
version was moved back.

| Package | Version | Published | Licence |
|---|---|---|---|
| aead | 0.6.1 | 2026-06-17 | MIT OR Apache-2.0 |
| chacha20poly1305 | 0.11.0 | 2026-06-28 | Apache-2.0 OR MIT |
| cipher | 0.5.2 | 2026-05-19 | MIT OR Apache-2.0 |
| hkdf | 0.13.0 | 2026-03-30 | MIT OR Apache-2.0 |
| hmac | 0.13.0 | 2026-03-29 | MIT OR Apache-2.0 |
| inout | 0.2.6 | 2026-11-07 | MIT OR Apache-2.0 |
| poly1305 | 0.9.1 | 2026-07-08 | Apache-2.0 OR MIT |
| universal-hash | 0.6.1 | 2026-02-27 | MIT OR Apache-2.0 |

Already in the lock and now also used for wrapping: `chacha20` 0.10.2 (with
its `xchacha` feature; it came with `rand`). `hmac` 0.13.0 is the version the
stage plan names for task 1.3b, which will only add its line.
`just audit` ended `advisories ok, bans ok, licenses ok, sources ok`;
`cargo audit` found no vulnerability and printed the same single warning as in
task 1.1a (`chrono` 0.4.45, RUSTSEC-2026-0543, unmaintained), not silenced.
No licence was added to `deny.toml`.

## Task 1.3b: what the lock gained

`Cargo.lock` went from 443 packages to 447 (4 new, all under `tempfile`,
which only tests use). `hmac` 0.13.0 (through `hkdf`), `serde` 1.0.228,
`serde_json` 1.0.157 and `time` 0.3.55 were already in the lock at the
versions the plan names; the core now uses them directly. `cargo fetch`
chose nothing younger than 14 days apart from `serde_json` 1.0.157, which
was already there: `just guards` printed no `try:` line and no version was
moved back. `serde_json` 1.0.157 (2026-12-07) stays excepted by the line
`cargo serde_json 1.0.157 0005` in `young-versions.txt`; read in the
advisory database that day: RUSTSEC-2026-0649 and -0650 are patched in
1.0.157 and RUSTSEC-2026-0659 in 1.0.156, so 1.0.154, the newest version
older than 14 days, is refused.

| Package | Version | Published | Licence |
|---|---|---|---|
| errno | 0.3.15 | 2026-11-12 | MIT OR Apache-2.0 |
| linux-raw-sys | 0.12.1 | 2025-12-23 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| rustix | 1.1.6 | 2026-10-27 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| tempfile | 3.27.0 | 2026-03-11 | MIT OR Apache-2.0 |

`just audit` ended `advisories ok, bans ok, licenses ok, sources ok`;
`cargo audit` found no vulnerability and printed the same single warning as in
task 1.1a (`chrono` 0.4.45, RUSTSEC-2026-0543, unmaintained), not silenced.
No licence was added to `deny.toml`.

## Review of tasks 1.1a to 1.4: what the lock changed

`Cargo.lock` went from 447 packages to 446: `hkdf` 0.13.0 left it, nothing
came in. `cargo fetch` added `zeroize` (1.9.2, already locked) to the
dependencies of `argon2`, `block-buffer` 0.12.1, `chacha20`, `chacha20poly1305`
and `digest` 0.11.3, and `blake2` to those of `croesus-core`; no version moved.
`blake2` 0.11.0 is the newest release (read in the crates.io index on
2026-12-16). `just guards` printed no `try:` line. `just audit` ended
`advisories ok, bans ok, licenses ok, sources ok`; `cargo audit` found no
vulnerability and printed the same single warning as in task 1.1a (`chrono`
0.4.45, RUSTSEC-2026-0543, unmaintained), not silenced. No licence was added
to `deny.toml`.

| Package | Old | New | Published | Touches the vault code |
|---|---|---|---|---|
| hkdf | 0.13.0 | removed | 2026-03-30 | it did: sub-keys and key B |
| argon2, chacha20poly1305, hmac, sha2, blake2 (direct) | same versions | feature `zeroize` on | as above | yes: key A, wrapping, HMAC and HKDF |
| chacha20, digest, block-buffer | same versions | feature `zeroize` on, through the crates above | 2026-08-27, 2026-05-03, 2026-06-11 | yes: under the crates above |

## Task 1.5a: what the lock gained

`Cargo.lock` went from 446 packages to 455 (9 new). `cargo fetch` chose
`hashlink` 0.12.3 (2026-12-09T10:35:48Z, too young); `just guards` printed
one `try:` line and `cargo update -p hashlink@0.12.3 --precise 0.12.2` moved
it back. The second run printed none. Without the exception above,
`just audit` ended `licenses FAILED`, naming `sqlcipher-src` and the
licences `blessing` and `WTFPL`; with it, `advisories ok, bans ok, licenses
ok, sources ok`. `cargo audit` found no vulnerability and printed the same
single warning as in task 1.1a (`chrono` 0.4.45, RUSTSEC-2026-0543,
unmaintained), not silenced.

| Package | Version | Published | Licence |
|---|---|---|---|
| fallible-iterator | 0.3.0 | 2023-05-22 | MIT/Apache-2.0 |
| fallible-streaming-iterator | 0.1.9 | 2018-05-02 | MIT/Apache-2.0 |
| hashlink | 0.12.2 | 2026-09-07 | MIT OR Apache-2.0 |
| libsqlite3-sys | 0.40.0 | 2026-11-11 | MIT |
| rsqlite-vfs | 0.2.0 | 2026-09-20 | MIT |
| rusqlite | 0.43.0 | 2026-11-15 | MIT |
| sqlcipher-src | 420.0.0+sqlcipher-4.20.0-sqlite-3.54.1-libtomcrypt-1.18.2 | 2026-10-30 | MIT AND BSD-3-Clause AND blessing AND WTFPL |
| sqlite-wasm-rs | 0.6.3 | 2026-11-10 | MIT |
| vcpkg | 0.2.15 | 2021-06-19 | MIT/Apache-2.0 |

Already in the lock and now also used by the database: `hashbrown` 0.17.2
and `foldhash` 0.2.0 (under `hashlink`), `bitflags` 2.13.2 and `smallvec`
1.16.6 (under `rusqlite`), and, at build time, `cc` 1.12.0 and `pkg-config`
0.3.34 (under `libsqlite3-sys`). `sqlite-wasm-rs` and `rsqlite-vfs` are
`rusqlite`'s route for WebAssembly targets and `vcpkg` a build helper for
Windows: they are in the lock, but `cargo tree` for Linux shows neither of the
first two, and the build script calls `vcpkg` only under Microsoft's
compiler.

## Task 1.6b: what the lock gained

`Cargo.lock` went from 455 packages to 525 (70 new; none removed).
`cargo fetch` chose five versions younger than 14 days; `just guards` printed
a `try:` line for each. Four moved back: `crypto-bigint` 0.7.12 → 0.7.11,
`hpke` 0.15.3 → 0.15.2, `ml-kem` 0.3.7 → 0.3.4, `module-lattice` 0.2.7 →
0.2.4. For the fifth, `cargo update -p p521@0.14.1 --precise 0.13.3` was
refused (`hpke` 0.15.2 asks for `p521` 0.14), and `p521` 0.14.1
(2026-12-10T00:52:03Z) is the security fix the stage plan expected:
RUSTSEC-2026-0662 (read in the advisory database that day: `p521` 0.14.0
and its release candidates can leak an ECDSA private key through the prehash
signing path; patched in 0.14.1 and later). It is excepted by the line
`cargo p521 0.14.1 0011` in `young-versions.txt` until it turns 14 days old
on 2026-12-24T00:52:03Z. The second run of `just guards` printed no `try:`
line. `just audit` ended `advisories ok, bans ok, licenses ok, sources ok`;
`cargo audit` found no vulnerability and printed two warnings, not
silenced: `basic-toml` 0.1.10 (RUSTSEC-2026-0374, unmaintained; new, under
`i18n-config`, which `age`'s message macros use at build time) and `chrono`
0.4.45 (RUSTSEC-2026-0543), as before. No licence was added to `deny.toml`
(`self_cell` is "Apache-2.0 OR GPL-2.0-only" and passes as Apache-2.0).

| Package | Version | Published | Licence |
|---|---|---|---|
| age, age-core | 0.13.0 | 2026-12-01 | MIT OR Apache-2.0 |
| arc-swap | 1.9.5 | 2026-11-09 | MIT OR Apache-2.0 |
| base16ct | 1.0.0 | 2026-01-03 | Apache-2.0 OR MIT |
| basic-toml | 0.1.10 | 2025-03-03 | MIT OR Apache-2.0 |
| bech32 | 0.12.0 | 2026-06-12 | MIT |
| cookie-factory | 0.3.3 | 2024-03-21 | MIT |
| cpubits | 0.1.1 | 2026-04-28 | MIT OR Apache-2.0 |
| crypto-bigint | 0.7.11 | 2026-11-08 | Apache-2.0 OR MIT |
| curve25519-dalek | 5.1.0 | 2026-11-29 | BSD-3-Clause |
| curve25519-dalek-derive | 0.1.1 | 2023-10-31 | MIT/Apache-2.0 |
| der | 0.8.3 | 2026-10-25 | Apache-2.0 OR MIT |
| elliptic-curve | 0.14.3 | 2026-10-25 | Apache-2.0 OR MIT |
| ff | 0.14.0 | 2026-05-30 | MIT/Apache-2.0 |
| fiat-crypto | 0.3.0 | 2025-06-04 | MIT OR Apache-2.0 OR BSD-1-Clause |
| find-crate | 0.6.3 | 2021-01-05 | Apache-2.0 OR MIT |
| fluent | 0.17.0 | 2025-05-23 | Apache-2.0 OR MIT |
| fluent-bundle | 0.16.0 | 2025-05-22 | Apache-2.0 OR MIT |
| fluent-langneg | 0.13.1 | 2025-10-24 | Apache-2.0 OR MIT |
| fluent-syntax | 0.12.0 | 2025-05-22 | Apache-2.0 OR MIT |
| futures | 0.3.34 | 2026-08-11 | MIT OR Apache-2.0 |
| group | 0.14.0 | 2026-06-01 | MIT/Apache-2.0 |
| hkdf | 0.13.0 | 2026-03-30 | MIT OR Apache-2.0 |
| hpke | 0.15.2 | 2026-11-26 | MIT/Apache-2.0 |
| i18n-config, i18n-embed | 0.4.8, 0.16.0 | 2025-07-09 | MIT |
| i18n-embed-fl | 0.10.1 | 2026-07-23 | MIT |
| i18n-embed-impl | 0.8.4 | 2024-10-23 | MIT |
| intl-memoizer | 0.5.3 | 2025-05-22 | Apache-2.0 OR MIT |
| intl_pluralrules | 7.0.2 | 2022-10-19 | Apache-2.0/MIT |
| io_tee | 0.1.1 | 2021-08-17 | MIT OR Apache-2.0 |
| keccak | 0.2.2 | 2026-08-21 | Apache-2.0 OR MIT |
| kem | 0.3.0 | 2026-04-03 | Apache-2.0 OR MIT |
| mime_guess | 2.0.5 | 2024-06-29 | MIT |
| ml-kem, module-lattice | 0.3.4, 0.2.4 | 2026-10-31 | Apache-2.0 OR MIT |
| nom | 8.0.0 | 2025-01-26 | MIT |
| p256, p384 | 0.14.0 | 2026-07-03, 2026-07-06 | Apache-2.0 OR MIT |
| p521 | 0.14.1 | 2026-12-10 | Apache-2.0 OR MIT |
| pbkdf2 | 0.13.0 | 2026-04-21 | MIT OR Apache-2.0 |
| pin-project, pin-project-internal | 1.2.0 | 2026-11-19 | Apache-2.0 OR MIT |
| pkcs8 | 0.11.0 | 2026-04-27 | Apache-2.0 OR MIT |
| primefield | 0.14.0 | 2026-06-24 | Apache-2.0 OR MIT |
| primeorder | 0.14.0 | 2026-07-03 | Apache-2.0 OR MIT |
| proc-macro-error3, proc-macro-error-attr3 | 3.1.1 | 2026-08-30 | MIT OR Apache-2.0 |
| rust-embed, rust-embed-impl, rust-embed-utils | 8.14.0 | 2026-11-11 | MIT |
| salsa20 | 0.11.0 | 2026-03-30 | MIT OR Apache-2.0 |
| scrypt | 0.12.0 | 2026-04-22 | MIT OR Apache-2.0 |
| sec1 | 0.8.1 | 2026-03-31 | Apache-2.0 OR MIT |
| secrecy | 0.10.3 | 2024-10-09 | Apache-2.0 OR MIT |
| self_cell | 1.3.0 | 2026-07-16 | Apache-2.0 OR GPL-2.0-only |
| sha3 | 0.12.0 | 2026-05-15 | MIT OR Apache-2.0 |
| shake, turboshake | 0.1.0, 0.7.1 | 2026-05-15 | MIT OR Apache-2.0 |
| spki | 0.8.1 | 2026-10-05 | Apache-2.0 OR MIT |
| sponge-cursor | 0.1.0 | 2026-05-08 | MIT OR Apache-2.0 |
| subtle | 2.6.1 | 2024-06-24 | BSD-3-Clause |
| toml | 0.5.11 | 2023-01-20 | MIT/Apache-2.0 |
| type-map | 0.5.1 | 2025-05-22 | MIT/Apache-2.0 |
| unic-langid, unic-langid-impl | 0.9.6 | 2025-05-09 | MIT OR Apache-2.0 |
| unicase | 2.10.0 | 2026-10-05 | MIT OR Apache-2.0 |
| wnaf | 0.14.1 | 2026-09-03 | Apache-2.0 OR MIT |
| x-wing | 0.1.1 | 2026-10-01 | Apache-2.0 OR MIT |
| x25519-dalek | 3.0.0 | 2026-07-06 | BSD-3-Clause |

`fiat-crypto`, `pkcs8` and `spki` are in the lock but in neither the Linux
nor the Mac (`aarch64-apple-darwin`) tree of the core; `curve25519-dalek-derive`
is in the Linux tree only. `hkdf` 0.13.0, which the review of tasks 1.1a to
1.4 removed from the core, is back in the lock under `age` and `age-core`;
the core's own code still does not use it.

## Task 1.10: what the lock gained

`Cargo.lock` went from 525 packages to 540 (15 new; none removed).
`cargo fetch` chose nothing younger than 14 days when `just guards` ran
(2026-12-16, about 22:40Z): it printed no `try:` line and no version was
moved back.
Six packages came within hours of the limit: `anstream`, `anstyle`,
`anstyle-parse`, `anstyle-query`, `anstyle-wincon` and `colorchoice` were
published on 2026-12-02 between 19:20:24Z and 19:20:32Z, so the lock passes
the 14-day rule only from 2026-12-16T19:20:32Z. `just audit` ended
`advisories ok, bans ok, licenses ok, sources ok`; `cargo audit` found no
vulnerability and printed the same two warnings as in task 1.6b (`basic-toml`
0.1.10, RUSTSEC-2026-0374; `chrono` 0.4.45, RUSTSEC-2026-0543; both
unmaintained), not silenced. No licence was added to `deny.toml`.

| Package | Version | Published | Licence |
|---|---|---|---|
| anstream | 1.0.1 | 2026-12-02 | MIT OR Apache-2.0 |
| anstyle | 1.0.15 | 2026-12-02 | MIT OR Apache-2.0 |
| anstyle-parse | 1.0.1 | 2026-12-02 | MIT OR Apache-2.0 |
| anstyle-query | 1.1.6 | 2026-12-02 | MIT OR Apache-2.0 |
| anstyle-wincon | 3.0.12 | 2026-12-02 | MIT OR Apache-2.0 |
| clap, clap_builder | 4.6.10 | 2026-11-24 | MIT OR Apache-2.0 |
| clap_derive | 4.6.9 | 2026-11-20 | MIT OR Apache-2.0 |
| clap_lex | 1.1.2 | 2026-11-16 | MIT OR Apache-2.0 |
| colorchoice | 1.0.6 | 2026-12-02 | MIT OR Apache-2.0 |
| is_terminal_polyfill | 1.70.2 | 2025-10-21 | MIT OR Apache-2.0 |
| once_cell_polyfill | 1.70.2 | 2025-10-21 | MIT OR Apache-2.0 |
| rpassword | 7.5.5 | 2026-11-10 | Apache-2.0 |
| rtoolbox | 0.0.6 | 2026-08-26 | Apache-2.0 |
| utf8parse | 0.2.2 | 2024-06-08 | Apache-2.0 OR MIT |

Already in the lock and now also used by the command-line tool: `strsim`
0.11.1 (under `clap_builder`), `heck` 0.5.0, `proc-macro2`, `quote` and `syn`
3.0.10 (under `clap_derive`, at build time), `libc` 0.2.191 (under
`rpassword` and `rtoolbox` on Unix) and `windows-sys` 0.61.2 and 0.101.0 (on
Windows only). `anstyle-wincon` and `once_cell_polyfill` are in the lock but
in neither the Linux nor the Mac (`aarch64-apple-darwin`) tree of
`croesus-cli`.

## Task 1.11b: what the lock gained

`Cargo.lock` stayed at 540 packages: no package came in, left or moved.
`cargo fetch` only added `croesus-core`, `tempfile` and `time` to the
dependency list of `croesus-fixturegen`. `just guards` printed no `try:`
line. `just audit` ended `advisories ok, bans ok, licenses ok, sources ok`;
`cargo audit` found no vulnerability and printed the same two warnings as in
task 1.6b (`basic-toml` 0.1.10, RUSTSEC-2026-0374; `chrono` 0.4.45,
RUSTSEC-2026-0543; both unmaintained), not silenced. No licence was added to
`deny.toml`.

## Task 1.11b: the bundled database source (design 9.8)

The source is the crate `sqlcipher-src`, locked as
`420.0.0+sqlcipher-4.20.0-sqlite-3.54.1-libtomcrypt-1.18.2` with the
checksum line
`fd6b5280ed2593d07b2816ec531821c15c306903bcca224716f1fbcc2bbfedfe` in
`Cargo.lock` (`libsqlite3-sys` 0.40.0 asks for exactly `=420.0.0`). How its
authors make `sqlcipher.c` was read, not run, in `upgrade.sh` and
`tools/releases.sh` of `https://github.com/LucaCappelletti94/sqlcipher-src`
at commit `617c0cc9673cadddd1beefda6db47aa732d5a7ab` (2026-10-30, "Ship
SQLCipher 4.20.0 on SQLite 3.54.1 as released"): fetch the signed tag
`v4.20.0`, require that it points at commit
`355d4db92d3404e71faa8088d071a71d767807f4`, `./configure` and
`make sqlite3.c`, then copy `sqlite3.c` to `sqlcipher.c` with `sqlite3.h`
and `sqlite3ext.h`. `just db-source-check` repeats those steps from
github.com (it does not check the tag's signature) and compares the three
files.

Result, run on 2026-12-16 on the cloud machine, in 12 seconds: **identical**.
The crate's own list (`SHA256SUMS`, 430 files) matched every file, and the
target printed
`db-source-check: identical to upstream v4.20.0; sqlcipher.c sha256 8cd2347d18886fee4651153fabeeeffb7cec008700987dab1c00261febc4220f`.
`configure` printed two lines about Tcl (`No installed jimsh or tclsh,
building local bootstrap jimsh0` and a warning that it cannot determine
`TCLLIBDIR`), which do not change `sqlite3.c`.

The crypto provider, as `vault_versions.rs` prints it
(`cargo test -p croesus-core --test vault_versions -- --nocapture`): on
Linux `openssl`, `cipher_provider_version` `OpenSSL 3.0.13 30 Jan 2024`. On
the Mac (GitHub's image `macos-26-arm64` 20261207.0551.1, Mac workflow run
49940157056, attempt 2, commit `02693b3`, step "Show the database's crypto
provider"): `commoncrypto`, `cipher_provider_version`
`61901.160.44.702.12`. The name is the one `vault_versions.rs` expected, so
nothing was corrected (note 0012).

## Keys and network

All five crates are used by the vault code: `rand` reaches the operating
system's randomness through `getrandom`; `zeroize` wipes key material;
`unicode-normalization` and `zxcvbn` see the passphrase (note 0010 says what
`zxcvbn` keeps). None opens a connection.

Task 1.2: `argon2` (with `blake2`, `password-hash`, `phc`, `base64ct`,
`ctutils`, `cmov`) turns the passphrase into key A, so it is vault code; note
0010 says which of its state it leaves unwiped. `libc` is called once, for
`sysconf`. None opens a connection.

Task 1.3a: `chacha20poly1305` (with `aead`, `cipher`, `inout`, `poly1305`,
`universal-hash`, `chacha20`) wraps and unwraps the data key, and `hkdf`
(with `hmac`) turns the data key into sub-keys and the recovery key into key
B, so both are vault code; note 0010 says which of their state they leave
unwiped. None opens a connection.

Task 1.3b: `hmac` computes the header check under a sub-key of the data key,
so it is vault code; note 0010 says which of its state it leaves unwiped.
`serde` and `serde_json` read and write `vault.json`, which holds no secret
(the wrapped keys are ciphertext); `time` reads and writes its times.
`tempfile` and the three packages under it are used by tests only. None opens
a connection.

Task 1.5a: `rusqlite`, `libsqlite3-sys` and `sqlcipher-src` hold the
database key and every decrypted page while a vault is open, so they are
vault code; note 0010 says what they wipe and what stays. The bundled
SQLCipher uses the system's crypto library: OpenSSL's `libcrypto` on Linux
(OpenSSL 3.0.13 here, which no lock file pins), CommonCrypto on a Mac; the
libtomcrypt files in `sqlcipher-src` are compiled only for WebAssembly.
SQLite has no network code. None opens a connection.

Task 1.6b: `age` (with `age-core`, `x25519-dalek`, `curve25519-dalek`,
`bech32`, `secrecy`, `hpke` and the curve and post-quantum crates under it)
generates the document key, and from task 1.7 encrypts and decrypts every
document, so it is vault code; note 0010 says what it wipes and what stays.
Its feature `plugin`, which starts other programs, is off. `i18n-embed`,
`fluent` and `rust-embed` carry `age`'s error messages: in a debug build
`rust-embed` reads them at run time from `age`'s own source folder (its
feature `debug-embed` is off); a release build has them compiled in. Those
are translation files, not vault data. `futures` comes through
`cookie-factory`'s default feature `async`, and `pin-project` with `age`'s
stream types. None opens a connection.

Task 1.1b adds no crate. The word list is public data compiled into the
core; the words drawn from it reach the passphrase through `rand`, as for
every other secret. Nothing opens a connection.

Task 1.10: `rpassword` (with `rtoolbox`) reads every passphrase typed at the
terminal, so it sees secrets, although it lives in `croesus-cli` and not in the
vault code. It has no `zeroize` feature; note 0010 says what it leaves
unwiped. It opens `/dev/tty`, a file, and on Ctrl-C raises the interrupt
signal itself. `clap` and the `anstyle` packages read the arguments, which
never hold a secret, and the colour settings of the environment (such as
`NO_COLOR`, `CLICOLOR`, `TERM`); colour is used only on a terminal.
None opens a connection, and `just guards` passes (`check-net-boundary.sh`
looks at `croesus-cli`'s whole graph).

Task 1.11b: `croesus-fixturegen` now depends on `croesus-core`, so it
contains the vault code and makes vaults (invented only, with a published
passphrase) through the core's public interface; it changes no crate's
version. `just guards` passes (`check-net-boundary.sh` looks at the whole
graph of every workspace crate, the generator's included). Nothing opens a
connection; `just db-source-check` reaches github.com through `git`, run by
hand, and is not part of `just ci`.

Review of tasks 1.1a to 1.4: `blake2` was already vault code under `argon2`;
the direct line changes no code path. Removing `hkdf` removes one crate from
the vault code. None of the changes opens a connection.

## What else was considered

- `zxcvbn` 3.1.2 (2026-11-29, old enough): not taken, because the stage
  plan's scores were measured with 3.1.1 and 3.1.2 asks for newer
  `fancy-regex` and `itertools` series (see "Why").
- `argon2` and `chacha20poly1305` at their default features (tasks 1.2 and
  1.3a): left their state unwiped; replaced by the review with `zeroize`
  (note 0010).
- Keeping `hkdf` and recording its unwiped pseudo-random key for the stage
  review: rejected, because two HMAC calls give the same bytes (the known
  answers did not change) with nothing left unwiped by the core.
- Turning on `poly1305`'s `zeroize` through a direct line as for `blake2`:
  not done, because its state gives neither key A, key B nor the data key
  (note 0010 lists it as residue).
- `age` 0.12.1 and `serde_json` 1.0.154: refused by `just audit` (the stage
  plan's table).
- `age` with `default-features = false` (task 1.6b): without `legacy`,
  0.13.0 neither generates nor encrypts to X25519 keys, the format this
  stage decided on.

## What changes because of it

The root `Cargo.toml` (`[workspace.dependencies]` lines and the two
`[profile.dev.package.*]` tables), `crates/core/Cargo.toml`,
`crates/cli/Cargo.toml` (task 1.10), `crates/fixturegen/Cargo.toml` (task
1.11b), `Cargo.lock`,
`deny.toml` (the exception for `sqlcipher-src`, task 1.5a),
`docs/decisions/young-versions.txt` (the line for `p521`, task 1.6b), the
rows of `docs/plan.md` section 4, and `data/wordlists/README.md` (the word
list's source and licence, task 1.1b). The owner sees nothing.
