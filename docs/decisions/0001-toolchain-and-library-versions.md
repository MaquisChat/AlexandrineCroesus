# 0001 — Toolchain and library versions checked before the build

- **Date:** 2026-12-11
- **Stage and task:** before stage 0
- **Status:** decided

## What was decided

The versions in `docs/plan.md` section 4 are the ones to lock when stage 0 and
stage 1 create the lock files. The design named `rusqlite` 0.43 and Tauri
2.13.x; both stand.

## Why

Each was checked on Ubuntu 24.04.5 in the project's cloud machine on
2026-12-11, in throwaway projects outside the repository. Publication dates
were read from the package registries the same day.

**Ran and behaved as required**

| What | Result |
|---|---|
| Linux packages | `apt-get install` of the list in `docs/plan.md` section 4 succeeded. WebKitGTK 2.52.6, GTK 3.24.41, librsvg 2.58.0, OpenSSL 3.0.13, Tesseract 5.3.4 with English and French, `just` 1.21.0. |
| Tauri shell | `tauri` 2.13.0 with `tauri-build` 2.8.0: a window with a strict content policy built and stayed up for 12 seconds under a virtual display. The build fails without `icons/icon.png` in RGBA form. |
| Encrypted database | `rusqlite` 0.43.0 with `bundled-sqlcipher`: reports SQLCipher 4.20.0 community, SQLite 3.54.1, provider `openssl`. With a raw 32-byte key: no readable header in the file, a marker string written to a table does not appear in the file, a wrong key fails on the first read. |
| Copying the database | `VACUUM INTO` writes an encrypted copy under the same key. `sqlcipher_export` into an attached database with a different key works. The backup interface works between two connections with the same key. |
| Passphrase hashing | `argon2` 0.6.0, Argon2id at 64 MiB, 3 passes, 4 lanes: about 0.15 s on this machine. |
| Key wrapping | `chacha20poly1305` 0.11.0, XChaCha20-Poly1305: altered associated data makes unwrapping fail. `hkdf` 0.13.0 with `sha2` 0.11.1 derives sub-keys. |
| File encryption | `age` 0.12.1: encrypt to an X25519 recipient, decrypt with the identity; a marker string does not appear in the output. |
| Interface | React 19.3.1, Vite 8.4.0, TypeScript 7.0.2, Vitest 5.1.2 and the rest of the list: install, type check, build and one component test all passed with pnpm 10.28.0. |
| Audit tools | Prebuilt `cargo-deny` 0.22.0 and `cargo-audit` 0.23.0 download from each project's GitHub releases; the advisory database repository is reachable. |

**Found along the way**

- SQLCipher prints `ERROR CORE …` lines to standard error on a wrong key. They
  carry no data. Stage 1 silences them.
- The bare Tauri shell compiles no HTTP client for Linux or the Mac target;
  `reqwest` and `hyper` are in the lock file only for other platforms. The
  network-boundary check must look at the dependency graph per target.
- The interface bundle contains five inert address strings (four XML
  namespaces and React's error-page prefix). The bundle check allows exactly those.

**Held back by the 14-day rule**

- `rusqlite` 0.44.0 (published 2026-12-10): not before 2026-12-24.
- `tauri` 2.13.0 and `@tauri-apps/*` 2.13.0 (published 2026-11-28): lockable from 2026-12-12.
- `sha2` 0.11.3, `age` 0.13.0, `rand` 0.10.5, `zxcvbn` 3.1.2, `serde` 1.0.230,
  `vite` 8.4.1 and 8.4.2, `@playwright/test` 1.66.0: all younger than 14 days
  on the day of the check.

**Not checked**

- Anything on a Mac, including whether the database library picks Apple's
  cryptography there as the design expects. Stage 1 task 1.11 tests a vault
  across the two systems.
- Libraries marked "looked up only" in `docs/plan.md` section 4 were not compiled.
- ECharts under the strict content policy (design check 5).
- The `.devcontainer/` image has not been built.

## What else was considered

- Older lines of the cryptography libraries (`argon2` 0.5, `chacha20poly1305`
  0.10, `sha2` 0.10): they compile and behave the same, but are superseded.
- Installing the audit tools by compiling them: slow on every fresh machine;
  the prebuilt binaries with a checksum are used instead.

## What changes because of it

`docs/plan.md` section 4 carries the table. Whoever creates a lock file
re-checks publication dates that day and adds a note if a version differs.
