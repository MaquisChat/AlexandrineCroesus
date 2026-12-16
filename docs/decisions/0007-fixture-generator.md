# 0007 — The invented-data generator

- **Date:** 2026-12-16
- **Stage and task:** 0.6
- **Status:** decided

## What was decided

`croesus-fixturegen` writes everything under `fixtures/` from a fixed seed. It
uses no clock, no system randomness and no library except `sha2`.

- **Random numbers:** SplitMix64. A bounded draw takes the high 64 bits of the
  128-bit product of the next number and the bound, so there is no modulo
  bias worth caring about and no rejection loop.
- **One stream per file:** each file's stream starts from
  `SEED ^ fnv1a64(path below fixtures/)`. Adding a file never changes the bytes
  of another, so later stages can add fixtures without reshuffling the ones
  earlier tests pin.
- **Seed:** `0x0043_524F_4553_5553`, the letters `CROESUS`.
- **Name tables and the sample file:** exactly as in task 0.6 of
  `docs/plans/stage-0-foundations.md`. The names are made up; they were not
  checked against any register of real names. Account numbers are impossible
  on purpose (US routing number `000000000`, IBANs starting `FR00`, card
  endings `0000` to `0009`), and every row carries a `CANARY-` marker that
  later tests search for on disk and in logs.
- **Manifest:** written as text, not through a JSON library: one line per file
  in path order with its SHA-256 and `"source": "generator"`.
- **Never deletes:** `--out` overwrites the files it writes and removes
  nothing. A stale file left in `fixtures/` makes `just fixtures-check` fail
  (it compares the whole folder) and makes `scripts/check-no-real-data.sh` fail
  (every file there must be in the manifest).
- **Flags** are parsed by hand: `--out <folder>`, anything else prints the
  usage line and exits 2.

The recorded hash of `names/sample.txt`
(`e56309f618f7a18216f2ddc7d7d6da3410b49eedc279a19f8e2c9fa0f05e36d7`) is the
one the plan recorded on 2026-12-11; the first real run gave the same value.

## Packages the lock gained

`sha2` is the only new direct dependency, pinned `=0.11.1` in the workspace.
Publication times from the crates.io index (`just lock-report`):

| Package | Version | Published |
|---|---|---|
| sha2 | 0.11.1 | 2026-10-12 |
| block-buffer | 0.12.1 | 2026-06-11 |
| cfg-if | 1.0.5 | 2026-09-16 |
| const-oid | 0.10.3 | 2026-11-10 |
| cpufeatures | 0.3.1 | 2026-08-26 |
| crypto-common | 0.2.2 | 2026-05-19 |
| digest | 0.11.3 | 2026-05-03 |
| hybrid-array | 0.4.15 | 2026-09-08 |
| libc | 0.2.191 | 2026-10-16 |
| typenum | 1.20.1 | 2026-05-29 |

Cargo first chose block-buffer 0.12.2 (2026-12-07), cpufeatures 0.3.2
(2026-12-09) and hybrid-array 0.4.16 (2026-12-09). All three were younger
than 14 days, so each was moved back to the release before it with
`cargo update -p <crate>@<version> --precise <older>`, which cargo accepted.

None of these is vault or network code: the generator only runs on the build
side.

## 2026-12-16: "impossible" was too strong

The stage 0 review pointed out that only the IBANs are impossible: IBAN
check digits run from 02 to 98, so `FR00` never passes. The routing number
`000000000` and the card endings `0000` to `0009` are harmless rather than
impossible. The generated README, the plans and the test name now say
"harmless"; the generated values did not change.
