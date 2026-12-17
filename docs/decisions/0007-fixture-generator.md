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

## 2026-12-17: invented bank files and the rate file (task 2.3)

The generator also writes `bank/` (nine invented accounts with two files
each, `expected.json` and seventeen broken files, eighteen since the
dated section below) and
`rates/ecb-history-invented.csv`, as task 2.3 of
`docs/plans/stage-2-ledger-import.md` describes. Choices the plan left open:

- **Streams.** A family's two files are written from one scenario, so its
  stream is per family, labelled `bank/<family>` (`bank/us-checking`, …),
  not per file. The broken files and `expected.json` are built from the good
  files and draw nothing; the rate file draws from a stream labelled with its
  path. Adding a file or a family still changes no other family's bytes.
- **Accounts.** `us-ofx2-bank` is a savings account (`ACCTTYPE` `SAVINGS`,
  `"type": "savings"`), because `us-checking`'s transfer to it reads
  `TRANSFER TO SAVINGS`. `fr-checking`'s `last4` comes from the IBAN in its
  preamble, the one place that file carries an account number. The opening
  balance of 10,000.00 also starts `us-checking`'s `Balance` column.
- **The 09-03 row.** "Begins `ÉPICERIE`" is read as the French merchant
  `Épicerie Vauclos` on 09-03 in the four French families; in `fr-checking`
  the description starts with the card wording, as the plan's own example
  line does (`CARTE X0004 02/09 ÉPICERIE VAUCLOS`).
- **Wording.** `us-checking`: `POS DEBIT <MERCHANT> <8-digit reference>`.
  `us-card`, OFX and QFX `NAME`, QIF `P`: the merchant in capitals, full
  stops dropped (`BRASSFERN COFFEE CO`, as in the plan).
  `fr-checking`: `CARTE X<card> <dd/mm of the purchase> <MERCHANT>`;
  `fr-ofx-bank` adds `MEMO` `CARTE X<card>`. Income reads
  `DIRECT DEPOSIT PAYROLL` in the US and `VIREMENT SALAIRE` in France. A
  purchase's own date (`us-card`'s `Transaction Date`, OFX `DTUSER`, the
  `dd/mm` in `fr-checking`) is the day before its posted date. `TRNTYPE` is
  `DEBIT` for a purchase, `CREDIT` for French income, `DIRECTDEP` for US
  income and `XFER` for the transfers, the wire and the settlement. QIF
  purchases carry `MCARD <card>`, a four-digit `N` and an `L` category fixed
  per US merchant; income carries `LSalary`.
- **Markers.** A canary goes at the end of the row's `MEMO` where the row has
  one (QIF purchases, `fr-ofx-bank`), otherwise at the end of its
  description.
- **OFX text.** `&` in a merchant name is written `&amp;` in both forms, so
  the XML file is well formed and both forms carry the same text (task 2.5's
  tokenizer replaces it). The QFX file's `ORG` is the first word of its drawn
  bank, as `Larkmoor` is in the plan's example; the bank drawn is another
  one from the same table.
- **Amounts.** A purchase is drawn in whole cents in the plan's range and
  drawn again when it repeats any amount of its family, the fixed rows
  included. For `fr-checking` the card's running total after each of its
  rows, from 09-01 and from 09-26, is also refused: that includes the plan's
  day-by-day totals.
- **Broken files.** `ofx-too-deep.ofx` counts `<OFX>`: 33 aggregates
  (`<OFX>` and 32 `<NESTED>`) open before one leaf, one more than task 2.5's
  `MAX_DEPTH`. `ofx-oversized-field.ofx` has 65,537 bytes in its first
  `MEMO`, one more than `MAX_FIELD_BYTES`. `csv-extra-preamble.csv` adds
  `Devise : EUR` and `Edité le : 01/10/2026` after the account line;
  `csv-extra-footer.csv` adds `Fin du relevé`; `csv-unknown.csv` holds
  `us-checking-1`'s rows as date, description and amount; `csv-other-currency.csv`
  puts `USD` on the 09-03 row; the two QIF date files keep the first five
  records of `us-qif-1` with new dates; `ofx-truncated.ofx` stops inside the
  fifth row's `NAME`; the missing and the copied `FITID` are the second
  row's.
- **Rates.** On 2026-09-22 only the `USD` cell is `N/A`; `JPY` (155.00 to
  165.00) and `GBP` (0.8300 to 0.8500) have values on every line.
- **Line endings.** No `.gitattributes` is added. Nothing in this repository
  or its setup scripts turns on line-ending conversion, so git keeps the
  bytes as written (CRLF in `fr-checking` included); the manifest hashes and
  `just fixtures-check` would show any conversion.

## 2026-12-17: an eighteenth broken file (review of task 2.4)

`bank/broken/csv-missing-footer.csv` is `fr-checking-1.csv` without its last
line, the footer `Total des opérations : 21`, so the profile's one footer
line falls on the last row. The CSV reader must fail it whole
(`import.csv.footer`) rather than drop that row (note 0015). The file is
built from the good file and draws nothing, so no other file's bytes
change; the manifest gains its line, and the tree's test counts 37 bank
files instead of 36. The broken set above is now eighteen files.
