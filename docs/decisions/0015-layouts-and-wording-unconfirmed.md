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
- **2026-12-17, task 2.4. The stage plan is corrected in three places
  (steps 2, 4 and 6).** Step 2's expected failure: Rust 1.97 also reports
  `cannot find type`, `cannot find value MAX_FILE_BYTES` and that the
  reference profile (written in step 3) cannot be read, and the integration
  tests, run on their own, report `unresolved import` rather than `cannot
  find function`. Step 4's proposal rule is clarified as the CSV choices
  above say: a heading row has at least two non-blank cells, each a known
  heading word; the first column of dates is `Date`; the description is the
  column of other text (not all dates, not all numbers). Step 6's `git add`
  gains `docs/decisions`, which holds this note. (Corrected 2026-12-17 after
  review: this line said "two places" and the step 4 bullet carried no date.)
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
- **2026-12-17, task 2.4, after review. A footer line is looked at before
  it is dropped.** The plan's step 4 and decision 7 dropped the last
  `skip_below` non-blank lines unseen, so a file whose footer was missing or
  shorter than its profile says lost its last row with no error and no review
  item: `fr-checking-1.csv` without `Total des opérations : 21` read as 20
  rows. Now each footer line is split first, and one with the heading's cell
  count whose date cell the profile's format reads would be a row: the whole
  file fails with a new code, `import.csv.footer`, stage `csv.rows`, the
  profile id, that line and its cells' shapes. A footer with another cell
  count, or with no date the profile reads in the date column, is dropped as
  before. A footer that does carry a readable date in that column (a balance
  line dated like a row, say) also fails the file; that is safe, and a
  layout sample would show the need for a profile field. The plan's step 4,
  decision 7, the task's error list and review focus 1 are corrected with
  dated lines, step 1 gains the test `missing_footer_line_fails_the_whole_file`,
  and the generator writes an eighteenth broken file,
  `bank/broken/csv-missing-footer.csv` (`fr-checking-1.csv` without its
  footer line; task 2.3's count and list are corrected and note 0007 gains a
  dated line).
- **2026-12-17, task 2.4, after review. A profile pinned to Windows-1252
  does not match UTF-8 text.** Windows-1252 decodes any bytes without
  failing, so the plan's rule ("a pinned encoding that cannot decode the
  bytes means this profile does not match") never applied to it, and the
  plan's test passed only because the reference heading has accented
  letters. A profile pinned to Windows-1252 whose heading is plain ASCII read
  a UTF-8 file with every accented letter garbled (`É` as `Ã‰`) into the
  original description, which never changes, and sent a no-break-space
  grouped amount to review. Now such a profile does not match when the bytes,
  with no byte-order mark, are valid UTF-8 holding at least one byte of 0x80
  or above: a real Windows-1252 file with accented letters is practically
  never valid UTF-8. The file then gets a proposal, in UTF-8. Plain ASCII
  still matches (it reads the same in both), and so does UTF-8 after a
  byte-order mark, which `decode` reads as UTF-8 whatever the profile pins.
  The rule lives in `read_csv` (`profile_text` in `import/csv.rs`), not in
  `decode`: a pinned encoding is still used as stated there, and the OFX
  reader's header names its encoding itself. The plan's step 4, decision 8
  and review focus 1 are corrected with dated lines.
- **2026-12-17, task 2.4, after review. Tests added**: inline in `csv.rs`,
  `a_footer_line_is_dropped_only_when_it_would_not_read_as_a_row` (footers
  of another cell count, or of the heading's count with no readable date,
  blank lines around them, are dropped; a last row read as the footer fails
  with its line and shapes, even one whose amount would go to review; a
  heading with nothing below it) and
  `utf8_text_never_reads_under_a_windows_1252_profile` (an ASCII heading
  pinned to Windows-1252: UTF-8 bytes get a proposal; the same text in
  Windows-1252 reads every letter and amount; plain ASCII and UTF-8 after a
  byte-order mark are read); in `crates/core/tests/readers.rs`,
  `missing_footer_line_fails_the_whole_file`; in the generator,
  `missing_footer_file_is_the_good_file_without_its_footer`.
- **2026-12-17, task 2.5. The OFX and QFX layout handled here comes from
  general knowledge of the format, not from a source read for this project**
  (`crates/core/src/import/ofx.rs`, which begins with the same sentence).
  Unconfirmed with it: the header keys and values (`OFXHEADER:`; `ENCODING`
  `UTF-8`, `UNICODE`, `USASCII`; `CHARSET` `1252`, `ISO-8859-1`, `NONE`; the
  XML declaration's `encoding` `UTF-8`, `windows-1252`, `ISO-8859-1`; the
  `<?OFX …?>` start); the five named entities and the two numeric forms; the
  tags the older form writes empty with no close tag (`NAME`, `MEMO`,
  `CHECKNUM`, `REFNUM`, `PAYEEID`, `DTUSER`); the two statement paths
  (`OFX/BANKMSGSRSV1/STMTTRNRS/STMTRS`,
  `OFX/CREDITCARDMSGSRSV1/CCSTMTTRNRS/CCSTMTRS`); the statement's `CURDEF`,
  `BANKACCTFROM` or `CCACCTFROM` with `ACCTID`, `LEDGERBAL` with `DTASOF` and
  `BALAMT`, and `BANKTRANLIST/STMTTRN` with `DTPOSTED`, `DTUSER`, `TRNAMT`,
  `FITID`, `NAME`, `MEMO` and `CHECKNUM`; dates as `YYYYMMDD` with an optional
  time and zone after them; amounts with no grouping marks and a leading
  minus.
- **2026-12-17, task 2.5. Builder choices in the OFX reader** that the stage
  plan leaves open:
  - The header is looked for after a UTF-8 byte-order mark and white space,
    as `sniff_kind` does; starts, keys and values are compared without regard
    to ASCII case. A header line with no colon, `ENCODING` or `CHARSET` given
    twice, an XML declaration with no `?>`, attributes not written
    `name="value"` or `name='value'`, or `encoding` given twice is
    `import.ofx.header`. A file that starts `<?OFX` has no declaration and is
    UTF-8. A file that starts `<OFX>` with no header is `import.ofx.header`,
    as the plan orders, though `sniff_kind` calls it OFX.
  - The text is decoded with task 2.4's `decode` in the encoding the header
    names, so a UTF-8 byte-order mark wins over the header, and bytes that are
    not valid in the named encoding are `import.encoding`. The mark's constant
    in `detect.rs` is now visible to the crate for this.
  - A tag name is ASCII letters, digits and dots, the same definition task
    2.14's scan uses; it is read without regard to case and kept upper-cased.
    Anything else between `<` and `>` (an attribute, a `_`, a `/` before `>`)
    is `import.ofx.markup`; `<?` with no `?>` is `import.ofx.truncated`.
  - Leaf text is trimmed of white space, then its entities are replaced; its
    size is measured after. A numeric reference that names no character (a
    surrogate, a number too large, no digits, no `;`) and `&#X…;` stay as
    written.
  - Non-blank text that does not follow an open tag (after a close tag, or
    before the first tag) is `import.ofx.structure`, as is a close tag with
    nothing open.
  - A blank `FITID` in the older form is followed by blank text, so under the
    plan's rule it is an aggregate and the file fails
    (`import.ofx.structure`); in the newer form `<FITID></FITID>` holds no
    leaf and the row has no identifier.
  - A raw record holds every leaf of its `STMTTRN` in order; a leaf inside a
    nested aggregate is named by its path, e.g. `PAYEE/NAME`. The row's fields
    are read from the `STMTTRN`'s own leaves, the first of each tag. Several
    `BANKTRANLIST` aggregates are read in order and their records numbered on.
  - A blank `DTUSER` is no transaction date; one that is not blank and does
    not read is `import.ofx.date`, as the CSV reader treats a transaction
    date. A missing `TRNAMT` is a review item (`amount.empty`), and a leading
    `+` is one too (`amount.malformed`, stage 2 plan, decision 2). `BALAMT` is
    read like `TRNAMT`.
  - A missing `CURDEF` is `import.ofx.currency`. `account_last4` is the last
    four characters of the first `ACCTID` under `BANKACCTFROM`, then
    `CCACCTFROM`, all of them when there are fewer, none when it is blank.
  - Every failure the reader raises names the profile `ofx`; the size and
    decoding failures come from the shared functions and name none. Only
    `import.ofx.date` carries a row and field shapes.
  - The stage plan's step 2 is corrected: Rust 1.97 reports `cannot find
    function` `header_encoding` and `leaf_text` and `cannot find type`
    `TextEncoding` in the inline tests, and `unresolved import` of `read_ofx`
    in the integration tests, rather than "`read_ofx` is not defined".
- **2026-12-17, task 2.5. Tests added beside the plan's**, inline in
  `ofx.rs`: each row field, description rule and review reason, raw field
  paths, a short account number and a decimal-comma balance; a bad date's
  record number and shapes, with no value in the error; statement counts,
  structure and markup failures, a card statement in another currency, and
  lower-case tags; the depth and field-size limits exactly; the header
  details above; numeric references that stay as written.
- **2026-12-17, task 2.6. The QIF layout handled here comes from general
  knowledge of the format, not from a source read for this project**
  (`crates/core/src/import/qif.rs`, which begins with the same sentence).
  Unconfirmed with it: the header lines `!Type:Bank`, `!Type:CCard` and
  `!Type:Cash` (the three list types read), `!Option:`, `!Clear:` and
  `!Account` with its block up to `^`; `^` ending a record; the field codes
  `D` (date), `T` and `U` (amount), `P` (payee), `M` (memo), and `N`, `L`
  and the rest kept unread; dates as three numbers divided by `/`, `-`, `.`
  or `'`, with spaces around them, a two-digit year and day and month in
  either order; amounts with `,` and `.` as marks and a leading minus.
- **2026-12-17, task 2.6. Builder choices in the QIF reader** that the stage
  plan leaves open:
  - Blank lines, and lines of white space only, are skipped and kept nowhere.
    A line starting `^` ends a record, whatever follows on it. A field code is
    the line's first character, whatever it is.
  - The keys `!Type:`, `!Account`, `!Option:` and `!Clear:` are matched as
    written, as `sniff_kind` matches them; `!Account` is the whole line. A list
    type's name is compared without regard to ASCII case or the white space
    around it, so `!Type: bank ` starts a list.
  - A file holds one list of records. A second `!Type:` line, an `!Account`
    after the list has started, any other line starting `!`, a record before
    the list, and a file with no list (an empty file, or one whose `!Account`
    block never ends) are `import.qif.type`. Reason: one import goes into one
    account, and what follows a second header may be another account's
    records. `!Option:` and `!Clear:` lines are skipped anywhere outside a
    record.
  - A record not ended by `^` before a `!` line or the end of the file, a
    record with no lines, and a record with two `D`, two `T` or two `U` lines
    are `import.qif.record`. Reason: a lost `^` joins two records, and reading
    one date and one amount would drop the other purchase without a trace.
    `P` and `M` are read from their first line; every line stays in the raw
    record.
  - A `T` and a `U` "differ" when they read differently, so `T-1.00` and
    `U-1` agree. The description is `P`, then a space and `M` when `M` is not
    blank; `M` alone when `P` is absent or blank; otherwise empty. Both texts
    are kept as written, spaces included.
  - An amount is trimmed of white space first. One kind of mark written more
    than once (`1,234,567`) is `amount.malformed`: alone, a mark is read only
    as the decimal mark, which is written once. A mark with no digit before
    it, a currency sign, a leading `+` or a space inside the number is
    `amount.malformed`; a value too large is `amount.overflow`, as in task
    2.1.
  - A date's parts are trimmed of white space, and its two dividers may
    differ (`9/ 2'26`). A year last has two or four digits; day and month one
    or two.
  - When both orders fit every date and read every date alike (year-first
    dates, or a day equal to its month), no order is asked for: there is no
    guess to make. A stated order that fits every date is used even when the
    file alone would not need it.
  - The records are checked before the dates, so a broken file is refused
    before any question is asked. `import.qif.dates` names the first record
    after which no order fits the dates read so far, so for `13/02/2026`
    followed by `02/13/2026` it is the second.
  - Every failure the reader raises names the profile `qif`; the size and
    decoding failures come from the shared functions and name none.
    `import.qif.type` carries no row; `import.qif.record` and
    `import.qif.dates` carry the record's number and the shape of each of its
    fields' texts.
  - The stage plan is corrected: step 2's expected failure (Rust 1.97
    reports `cannot find function` `qif_amount` and `unresolved import`
    `AmountReading` in the inline test, and `unresolved import` of
    `DateOrder`, `QifOutcome` and `read_qif` in the integration tests, rather
    than "`read_qif` is not defined"); step 3's amount rule gains
    `amount.overflow` and the repeated mark; step 3's date rule gains the
    case of dates that read alike in both orders.
- **2026-12-17, task 2.6. Tests added beside the plan's**, inline in
  `qif.rs`: every line kept in the raw record, each row field, `U` alone, a
  `T` and `U` that agree and that conflict, an ambiguous amount, the
  description rules and line endings; the skipped headers, an empty list,
  and every `import.qif.type` case above; every `import.qif.record` case and
  `import.qif.dates` with its record number, shapes and no value in the
  error; each date form and order, dates that need no order, a stated order,
  and a broken record refused before the question; more amounts; Windows-1252
  text and a UTF-16 mark.
- **2026-12-17, task 2.7. The card-payment words removed from the front of a
  description come from general knowledge of bank wording, not from a source
  read for this project** (`NOISE_PREFIXES` in
  `crates/core/src/import/normalise.rs`, under a comment saying so), longest
  first: `DEBIT CARD PURCHASE`, `PAIEMENT PAR CARTE`, `POS PURCHASE`,
  `PAIEMENT CB`, `MASTERCARD`, `POS DEBIT`, `CHECKCARD`, `ACHAT CB`,
  `CARTE`, `VISA`, `CB`. Unconfirmed with them: that a card's last four
  follow as `X` or `*` and four digits, a day and month as `dd/dd`, and a
  reference as a last word of six or more digits, alone or after `#`. This is
  version 1 of the cleaning (stage 2 plan, decision 11); changing it means
  recomputing every stored cleaned description and fingerprint from the
  original in the same change, with a decision note.
- **2026-12-17, task 2.7. Builder choices in the cleaning** that the stage
  plan leaves open:
  - White space is Rust's `char::is_whitespace` (Unicode white space, the
    no-break spaces included). Digits are ASCII digits only, so digits of
    another script never make a reference number or a card's last four.
  - The prefixes, the card word and the day and month are matched on the
    upper-cased text, so `carte x0004` goes as `CARTE X0004` does. A prefix
    goes only as whole words followed by a space: `VISA` alone, `VISAGE` and
    `CBS` stay. After each prefix at most one card word, then at most one day
    and month, go, in that order only.
  - When nothing is left, the whole upper-cased text of step 2 is kept,
    prefixes included.
  - Upper-casing is `str::to_uppercase`, whose tables come with the pinned
    toolchain. A toolchain that moves to a newer Unicode version could in
    principle change the cleaned form of a rare letter; that would be a
    change to version 1 and needs the recomputing above. The tests pin `ß`
    and `é`.
  - The fingerprint joins the account id as a whole number, the date from
    task 2.1's `date_to_text`, the amount and the cleaned description. Only
    the last can hold U+001F, so the joined text reads back one way. The hex
    comes from task 2.4's `sha256_hex`.
  - An ordinal counts in a `u32` that stops at its largest value rather than
    wrapping; a file of at most 64 MiB cannot reach it, and two equal
    ordinals would be refused by the ledger's unique index.
  - The stage plan's step 2 is corrected: Rust 1.97 also reports `cannot
    find function, tuple struct or tuple variant` `AccountId`, because the
    file holding only the tests has no `use` line yet.
- **2026-12-17, task 2.7. Tests added beside the plan's**, inline in
  `normalise.rs`: the prefix list's form and order; every prefix removed in
  either case and only as whole words; repeated prefixes, and the card word
  and the day and month only once each and only after a prefix; which
  trailing numbers go and which stay; nothing left; Unicode white space,
  letters and other scripts' digits; the fingerprint as the hash of the four
  fields joined, each field changing it; ordinals of an empty list and of
  distinct and equal fingerprints.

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
Task 2.5 adds `crates/core/src/import/ofx.rs` and its tests in
`crates/core/tests/readers.rs`, declares the module in `import/mod.rs` and
makes the byte-order mark's constant in `detect.rs` visible to the crate; no
dependency changed.
Task 2.6 adds `crates/core/src/import/qif.rs` and its tests in
`crates/core/tests/readers.rs` and declares the module in `import/mod.rs`; no
dependency changed.
Task 2.7 adds `crates/core/src/import/normalise.rs` with its tests inline and
declares the module in `import/mod.rs`; no dependency changed.
The review of tasks 2.4 to 2.7 changes `crates/core/src/import/csv.rs` (the
footer check, the new code `import.csv.footer` and the Windows-1252 rule),
`crates/core/tests/readers.rs`, the generator's
`crates/fixturegen/src/bank/{broken,mod}.rs` and `tree.rs` (its count of
generated bank files), and adds
`fixtures/bank/broken/csv-missing-footer.csv` to `fixtures/` and its
manifest; no dependency changed and the vault module is untouched.
