# 0015 — Bank layouts and wording from general knowledge, until layout samples confirm them

- **Date:** 2026-12-17
- **Stage and task:** 2.4; tasks 2.5, 2.6, 2.7 and 2.10 add their own lists
  as dated lines
- **Status:** decided

## What was decided

- **2026-12-17, task 2.4. Lists taken from general knowledge are marked and
  collected here** (stage 2 plan, decision 29). No bank's export, format
  description or documentation was read for this project; every list below is
  general knowledge of bank exports. Each carries a comment in the code saying
  so, and stays unconfirmed until layout samples (design 9.9) confirm or
  correct it. Adding a word later is a dated line here.
- **2026-12-17, task 2.4. The column-heading words**
  (`crates/core/src/import/headings.rs`), trimmed and lower-cased, and the
  role each gives its column. Date: `date`, `posting date`, `post date`,
  `posted date`, `date opération`, `date operation`, `date de l'opération`,
  `date comptable`. Transaction date: `transaction date`, `value date`,
  `date valeur`, `date de valeur`. Description: `description`, `memo`,
  `details`, `payee`, `name`, `libellé`, `libelle`, `détail`, `detail`.
  Amount: `amount`, `montant`. Debit: `debit`, `débit`, `withdrawal`,
  `withdrawals`. Credit: `credit`, `crédit`, `deposit`, `deposits`. Balance:
  `balance`, `running balance`, `solde`. Currency: `currency`, `devise`.
  Source identifier: `reference`, `reference number`, `référence`, `id`,
  `transaction id`, `numéro`. Ignored: `type`, `category`, `catégorie`,
  `categorie`, `status`, `account`, `compte`, `check number`, `card no.`.
- **2026-12-17, task 2.4. The four built-in profiles**
  (`data/import-profiles/inv-*.toml`) describe the four invented layouts the
  generator writes (note 0007), not any real bank's. Profiles for the owner's
  banks come from layout samples in stage 3 (tasks 3.13 and 3.14). The
  owner's banks (check 1, `docs/owner-answers.md` questions 1 to 3) are not
  yet known; the fallback, a mapping proposal for any layout no profile
  reads, is built in this task.
- **2026-12-17, task 2.4. Builder choices in the CSV reader** that the stage
  plan leaves open:
  - A line ends at `\r\n`, `\n` or a lone `\r`. Each non-blank line is one
    row, split by the `csv` crate on its own, so a quoted cell cannot span two
    lines: such a row has the wrong number of cells and fails the whole file
    (`import.csv.column_count`), which is safe.
  - Cells are kept as the `csv` crate reads them (quotes removed, nothing
    trimmed); the description is the description cells joined by one space,
    untouched. A source identifier is trimmed, and a blank one is none. A
    currency cell must be exactly the account's code once trimmed; a blank
    cell or any other code makes the row `amount.other_currency`.
  - A blank transaction-date cell is no transaction date; one that is not
    blank and does not read is `import.csv.date`, like the posted date.
  - A fixed currency other than the account's fails on the heading line: the
    failure's row is that line and its fields are the heading cells' shapes.
  - A profile whose columns reach past the heading's cells is
    `import.profile_invalid` naming the field: when read
    (`Profile::from_toml`) for a heading given as cells, and when the file is
    read (`read_csv`) for a heading given as a fingerprint.
  - Each encoding is decoded at most once per file, whatever the number of
    profiles. A UTF-8 byte-order mark wins over a pinned encoding, as the
    plan orders the checks; invalid UTF-8 after the mark is
    `import.encoding`; a pinned `Utf8Bom` reads as UTF-8 and reports `Utf8`
    when the file has no mark.
  - `field_kind` trims the cell first, so a date with a space around it is
    still a date.
  - In the proposal, a heading row needs at least two non-blank cells, each a
    known heading word, and a blank heading cell is proposed as `Ignore` with
    no heading; with no heading row, only the first column of dates is
    proposed as `Date` and the first column of numbers as `Amount`, and a
    column with no non-blank cell is never `Description`. The stage plan's
    step 4 now says so.
  - The profile form: the keys with no stated default (`encoding`,
    `separator`, `quote`, `grouping`, `negative`, and the rest the reference
    profile shows uncommented) are required; `quote` is `"` or `'`; `name`
    must not be blank; `heading` must hold at least one cell, and
    `heading_fingerprint` 64 lower-case hex characters. Text the TOML reader
    refuses (syntax, a missing or unknown key, a wrong type) is field `toml`:
    the library's message is dropped, because it may quote the text.
  - `ImportFailed` prints only its code and stage; the profile id, the row
    and the shapes stay in the `ImportFailure` it carries, for the safe
    diagnostic (task 2.14).
  - SHA-256 hex for heading fingerprints is a small helper in
    `crates/core/src/import/mod.rs`: the vault's own is private to the vault
    module, which this task does not change.
- **2026-12-17, task 2.4. The stage plan is corrected in two places.**
  Step 2's expected failure: Rust 1.97 also reports `cannot find type`,
  `cannot find value MAX_FILE_BYTES` and that the reference profile (written
  in step 3) cannot be read, and the integration tests, run on their own,
  report `unresolved import` rather than `cannot find function`. Step 6's
  `git add` gains `docs/decisions`, which holds this note.
- **2026-12-17, task 2.4. Tests added beside the plan's**: the error text of
  an import failure and of an invalid profile; the field each profile rule
  names, and no profile text in the error; the built-in profiles as written,
  and a heading given by its fingerprint; a failure's line and cell shapes,
  and the heading line for a fixed currency; every cell kept, a transaction
  date, an inverted sign, an untouched description and a row to review; lone
  carriage returns, a quoted separator, a heading below line 20; a file too
  large or in UTF-16; proposals with no separator, with a blank heading cell,
  and with two date and two number columns; line endings, quotes and the
  pinned-encoding order in detection.

## Why

There are no layout samples yet, and the owner has not yet said which banks
and formats they use (check 1). Guessing a layout would import nonsense
silently (review focus 1), so anything a profile does not read becomes a
proposal for the owner, and anything a profile reads wrongly fails the whole
file with a safe diagnostic. The lists are what a reader needs to make a
useful proposal now; marking them unconfirmed keeps them from passing as
facts read from a source.

## What else was considered

- One `csv` reader over the whole file, so that a quoted cell could span
  lines: line numbers would then depend on the quoting, and one stray quote
  in a preamble line could swallow the heading.
- Proposing every column of dates as `Date`: the owner would have to pick
  one anyway, and in a card export the first is the transaction date.
- Naming the unknown key of a refused profile in the error: the key is text
  from the file and cannot be a fixed name.

## What changes because of it

New: `crates/core/src/import/{shape,headings,profile,detect,csv}.rs`, the
four files under `data/import-profiles/`, `crates/core/tests/readers.rs`.
Changed: `crates/core/src/import/mod.rs`, `crates/core/src/error.rs` (two
variants: `import.profile_invalid` and the import failures), the shared test
helpers. No dependency changed and the vault module is untouched. The owner
sees nothing yet; stage 3's mapping screen (task 3.6) shows the proposal.
