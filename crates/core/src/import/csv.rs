//! The CSV reader, driven by profiles, and the mapping proposal for a file no profile reads.
//!
//! A file is read line by line: each non-blank line after the heading is one row, split into
//! cells by the `csv` crate. A row with the wrong number of cells, a date the profile's format
//! refuses, a fixed currency that is not the account's, or a footer line that would read as a
//! row fails the whole file (stage 2 plan, decisions 6 and 7); an amount that needs the owner, or
//! a row in another currency, goes to review and the file carries on. A layout no profile knows
//! is never guessed: the caller gets a proposal.

use super::detect::{TextEncoding, UTF8_MARK, decode, detect_separator, lines, split_cells};
use super::headings::{Role, heading_role};
use super::numbers::{AmountCells, AmountReading, read_amount};
use super::profile::{AmountColumns, CurrencySource, Profile, heading_fingerprint};
use super::shape::{field_kind, shape};
use super::{
    FieldKind, FieldShape, ImportFailure, ParsedRow, RawRecord, ReadFile, RowReading, check_size,
};
use crate::error::{Error, Result};
use crate::money::Currency;
use crate::time::parse_date;

/// What a proposal says about one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnProposal {
    /// The column's place, from 0.
    pub index: usize,
    /// The heading cell, trimmed, when the file has a heading row and the cell is not blank.
    pub heading: Option<String>,
    /// The shape of the column's first non-blank data cell (`shape::shape`); empty if none.
    pub shape: String,
    pub role: Role,
    /// `"heading"` when the role comes from a heading word, `"shape"` when from the cells.
    pub evidence: &'static str,
}

/// A suggested reading of a file no profile reads, for the owner to confirm or correct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingProposal {
    pub encoding: TextEncoding,
    pub separator: Option<char>,
    /// The 1-based line of the heading row, if one was recognised.
    pub heading_row: Option<u32>,
    pub columns: Vec<ColumnProposal>,
}

/// A file read by a profile, or a proposal when no profile reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvOutcome {
    Read(ReadFile),
    NeedsMapping(MappingProposal),
}

/// The lines, from the top, in which a heading is looked for.
const HEADING_LINES: u32 = 20;

/// The rows a proposal judges the columns by.
const PROPOSAL_ROWS: usize = 50;

/// The quote mark a proposal splits lines with.
const PROPOSAL_QUOTE: char = '"';

/// Reads a CSV file for an account in `currency`. Each profile is tried in the order given: the
/// file is decoded in its encoding (one that cannot decode the bytes means the profile does not
/// match, and so does Windows-1252 for UTF-8 text: `profile_text`), split by its separator, and
/// its heading row looked for first at line `skip_above + 1`, then at lines 1 to 20. The first
/// profile that finds its heading reads the file; none does: `NeedsMapping`. The size is checked
/// first (`import.too_large`); a file that cannot be decoded at all is `import.encoding`.
pub fn read_csv(bytes: &[u8], profiles: &[Profile], currency: Currency) -> Result<CsvOutcome> {
    check_size(bytes.len())?;
    let mut texts: Vec<(Option<TextEncoding>, Option<String>)> = Vec::new();
    for profile in profiles {
        let Some(text) = decoded(&mut texts, bytes, profile.encoding) else {
            continue;
        };
        let Some(separator) = profile.separator.or_else(|| detect_separator(text)) else {
            continue;
        };
        if let Some(heading) = find_heading(text, profile, separator) {
            return read_rows(text, profile, separator, heading, currency).map(CsvOutcome::Read);
        }
    }
    let (text, encoding) = decode(bytes, None)?;
    Ok(CsvOutcome::NeedsMapping(propose(&text, encoding)))
}

/// The text in the encoding `pinned` (`None`: detected), decoded once per encoding; `None` when
/// a profile in that encoding does not match the bytes (`profile_text`).
fn decoded<'t>(
    texts: &'t mut Vec<(Option<TextEncoding>, Option<String>)>,
    bytes: &[u8],
    pinned: Option<TextEncoding>,
) -> Option<&'t str> {
    let index = match texts.iter().position(|(encoding, _)| *encoding == pinned) {
        Some(index) => index,
        None => {
            texts.push((pinned, profile_text(bytes, pinned)));
            texts.len() - 1
        }
    };
    texts[index].1.as_deref()
}

/// The text a profile in the encoding `pinned` reads, or `None` when such a profile does not match
/// the bytes: the encoding cannot decode them, or it is Windows-1252 and the bytes, with no
/// byte-order mark, are valid UTF-8 holding at least one byte of 0x80 or above. Windows-1252
/// decodes any bytes without failing, so UTF-8 read in it would garble every accented letter and
/// no-break space and still match a heading of plain ASCII letters; a real Windows-1252 file with
/// such letters is practically never valid UTF-8 (stage 2 plan, task 2.4, corrected 2026-12-17,
/// note 0015). After a byte-order mark the text is UTF-8 whatever the profile pins (`decode`).
fn profile_text(bytes: &[u8], pinned: Option<TextEncoding>) -> Option<String> {
    let utf8_not_ascii =
        !bytes.starts_with(UTF8_MARK) && !bytes.is_ascii() && std::str::from_utf8(bytes).is_ok();
    if pinned == Some(TextEncoding::Windows1252) && utf8_not_ascii {
        return None;
    }
    decode(bytes, pinned).ok().map(|(text, _)| text)
}

/// The heading row: its line number and cells.
struct Heading {
    line: u32,
    cells: Vec<String>,
}

/// The first line, of `skip_above + 1` and then 1 to 20, whose cells have the profile's heading
/// fingerprint.
fn find_heading(text: &str, profile: &Profile, separator: char) -> Option<Heading> {
    let first = profile.skip_above.saturating_add(1);
    let wanted = profile.heading_fingerprint();
    let top: Vec<&str> = lines(text)
        .take(to_usize(first.max(HEADING_LINES)))
        .map(|(_, line)| line)
        .collect();
    std::iter::once(first)
        .chain(1..=HEADING_LINES)
        .find_map(|line| {
            let text = top.get(to_usize(line).checked_sub(1)?)?;
            let cells = split_cells(text, separator, profile.quote);
            let fingerprint =
                heading_fingerprint(&cells.iter().map(String::as_str).collect::<Vec<_>>());
            (!cells.is_empty() && fingerprint == wanted).then_some(Heading { line, cells })
        })
}

/// The rows after the heading, read by `profile`.
fn read_rows(
    text: &str,
    profile: &Profile,
    separator: char,
    heading: Heading,
    currency: Currency,
) -> Result<ReadFile> {
    if let Some(field) = profile.column_past(heading.cells.len()) {
        return Err(Error::ProfileInvalid { field });
    }
    let fail = |code: &'static str, line: u32, cells: &[String]| {
        ImportFailure {
            stage: "csv.rows",
            code,
            profile_id: Some(profile.id.clone()),
            row: Some(line),
            fields: field_shapes(cells),
        }
        .into_error()
    };
    if let CurrencySource::Fixed(fixed) = profile.currency
        && fixed != currency
    {
        return Err(fail("import.csv.currency", heading.line, &heading.cells));
    }
    let mut data: Vec<(u32, &str)> = lines(text)
        .skip(to_usize(heading.line))
        .filter(|(_, line)| !line.trim().is_empty())
        .collect();
    // The last `skip_below` lines are the footer, but each is looked at before it is dropped: one
    // with the heading's cell count and a date the profile reads would be a row, and dropping it
    // would lose a transaction without a trace when the footer is missing or shorter.
    let footer = data.len().saturating_sub(to_usize(profile.skip_below));
    for &(line, text) in &data[footer..] {
        let cells = split_cells(text, separator, profile.quote);
        if cells.len() == heading.cells.len()
            && parse_date(&cells[profile.date_column], profile.date_format).is_some()
        {
            return Err(fail("import.csv.footer", line, &cells));
        }
    }
    data.truncate(footer);
    let mut raw = Vec::with_capacity(data.len());
    let mut rows = Vec::with_capacity(data.len());
    for (line, text) in data {
        let cells = split_cells(text, separator, profile.quote);
        if cells.len() != heading.cells.len() {
            return Err(fail("import.csv.column_count", line, &cells));
        }
        let date = |column: usize| parse_date(&cells[column], profile.date_format);
        let posted_date =
            date(profile.date_column).ok_or_else(|| fail("import.csv.date", line, &cells))?;
        let transaction_date = match profile.transaction_date_column {
            Some(column) if !cells[column].trim().is_empty() => {
                Some(date(column).ok_or_else(|| fail("import.csv.date", line, &cells))?)
            }
            _ => None,
        };
        let reading = match row_amount(profile, &cells, currency) {
            AmountReading::Minor(amount_minor) => RowReading::Parsed(ParsedRow {
                row: line,
                posted_date,
                transaction_date,
                amount_minor,
                description: profile
                    .description_columns
                    .iter()
                    .map(|&column| cells[column].as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                source_id: profile
                    .source_id_column
                    .map(|column| cells[column].trim())
                    .filter(|id| !id.is_empty())
                    .map(str::to_string),
            }),
            AmountReading::NeedsReview(reason) => RowReading::NeedsReview { row: line, reason },
        };
        raw.push(RawRecord {
            row: line,
            fields: heading.cells.iter().cloned().zip(cells).collect(),
        });
        rows.push(reading);
    }
    Ok(ReadFile {
        profile_id: profile.id.clone(),
        stable_ids: profile.stable_ids,
        raw,
        rows,
        closing_balance: None,
        account_last4: None,
    })
}

/// A row's amount, or `amount.other_currency` when its currency column does not hold the
/// account's code. `cells` has a cell for every column the profile names.
fn row_amount(profile: &Profile, cells: &[String], currency: Currency) -> AmountReading {
    let cell = |column: usize| cells[column].as_str();
    if let CurrencySource::Column(column) = profile.currency
        && Currency::from_code(cell(column).trim()).ok() != Some(currency)
    {
        return AmountReading::NeedsReview("amount.other_currency");
    }
    let amount = match profile.amount {
        AmountColumns::Signed { column } => AmountCells::Signed(cell(column)),
        AmountColumns::Inverted { column } => AmountCells::Inverted(cell(column)),
        AmountColumns::DebitCredit { debit, credit } => AmountCells::DebitCredit {
            debit: cell(debit),
            credit: cell(credit),
        },
    };
    read_amount(amount, &profile.number, currency)
}

/// The kind and shape of every cell, which hold no value.
fn field_shapes(cells: &[String]) -> Vec<FieldShape> {
    cells
        .iter()
        .enumerate()
        .map(|(index, cell)| FieldShape {
            index,
            kind: field_kind(cell),
            shape: shape(cell),
        })
        .collect()
}

/// A proposal from the file's own text. The heading row is the first of lines 1 to 20 with at
/// least two non-blank cells, every one of which has a `heading_role`; its columns take those
/// roles. With no such line, over the first 50 rows the first column whose non-blank cells are
/// all dates is `Date`, the first whose non-blank cells are all numbers is `Amount`, the column
/// of other text with the longest average length is `Description`, and the rest `Ignore`.
fn propose(text: &str, encoding: TextEncoding) -> MappingProposal {
    let separator = detect_separator(text);
    let split = |line: &str| match separator {
        Some(separator) => split_cells(line, separator, PROPOSAL_QUOTE),
        None => vec![line.to_string()],
    };
    let heading = lines(text)
        .take(to_usize(HEADING_LINES))
        .find_map(|(number, line)| {
            let cells = split(line);
            let words: Vec<&String> = cells.iter().filter(|c| !c.trim().is_empty()).collect();
            let known = words.len() >= 2 && words.iter().all(|c| heading_role(c).is_some());
            known.then_some(Heading {
                line: number,
                cells,
            })
        });
    let after = heading.as_ref().map_or(0, |h| to_usize(h.line));
    let rows: Vec<Vec<String>> = lines(text)
        .skip(after)
        .filter(|(_, line)| !line.trim().is_empty())
        .take(PROPOSAL_ROWS)
        .map(|(_, line)| split(line))
        .collect();
    let first_shape = |index: usize| {
        rows.iter()
            .filter_map(|row| row.get(index))
            .find(|cell| !cell.trim().is_empty())
            .map(|cell| shape(cell))
            .unwrap_or_default()
    };
    let columns = match &heading {
        Some(heading) => heading
            .cells
            .iter()
            .enumerate()
            .map(|(index, cell)| ColumnProposal {
                index,
                heading: Some(cell.trim().to_string()).filter(|word| !word.is_empty()),
                shape: first_shape(index),
                role: heading_role(cell).unwrap_or(Role::Ignore),
                evidence: "heading",
            })
            .collect(),
        None => roles_from_shapes(&rows)
            .into_iter()
            .enumerate()
            .map(|(index, role)| ColumnProposal {
                index,
                heading: None,
                shape: first_shape(index),
                role,
                evidence: "shape",
            })
            .collect(),
    };
    MappingProposal {
        encoding,
        separator,
        heading_row: heading.map(|h| h.line),
        columns,
    }
}

/// One role per column of the widest row, from the kinds of the columns' non-blank cells.
fn roles_from_shapes(rows: &[Vec<String>]) -> Vec<Role> {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    // Each column's non-blank cells: their kinds, and their total length in characters.
    let columns: Vec<(Vec<FieldKind>, u128)> = (0..width)
        .map(|index| {
            let cells: Vec<&String> = rows
                .iter()
                .filter_map(|row| row.get(index))
                .filter(|cell| !cell.trim().is_empty())
                .collect();
            let kinds = cells.iter().map(|cell| field_kind(cell)).collect();
            let total = cells.iter().map(|cell| cell.chars().count() as u128).sum();
            (kinds, total)
        })
        .collect();
    let only = |kinds: &[FieldKind], kind: FieldKind| {
        !kinds.is_empty() && kinds.iter().all(|k| *k == kind)
    };
    let date = columns
        .iter()
        .position(|(kinds, _)| only(kinds, FieldKind::Date));
    let amount = columns
        .iter()
        .position(|(kinds, _)| only(kinds, FieldKind::Number));
    // The longest average length, compared as fractions so that no division rounds; the
    // earlier column wins a tie.
    let mut description: Option<(usize, u128, u128)> = None;
    for (index, (kinds, total)) in columns.iter().enumerate() {
        if kinds.is_empty() || only(kinds, FieldKind::Date) || only(kinds, FieldKind::Number) {
            continue;
        }
        let count = kinds.len() as u128;
        if description
            .is_none_or(|(_, best_total, best_count)| total * best_count > best_total * count)
        {
            description = Some((index, *total, count));
        }
    }
    let description = description.map(|(index, _, _)| index);
    (0..width)
        .map(|index| {
            if Some(index) == date {
                Role::Date
            } else if Some(index) == amount {
                Role::Amount
            } else if Some(index) == description {
                Role::Description
            } else {
                Role::Ignore
            }
        })
        .collect()
}

/// A line count or number as an index; every count here fits.
fn to_usize(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::MAX_FILE_BYTES;
    use crate::import::profile::{HeadingMatch, built_in};
    use crate::time::ymd;

    fn read(text: &str, currency: Currency) -> Result<CsvOutcome> {
        read_csv(text.as_bytes(), &built_in(), currency)
    }

    fn read_file(text: &str, currency: Currency) -> ReadFile {
        match read(text, currency).unwrap() {
            CsvOutcome::Read(file) => file,
            CsvOutcome::NeedsMapping(p) => panic!("{p:?}"),
        }
    }

    #[test]
    fn failures_carry_the_line_and_shapes_never_a_value() {
        let err = read(
            "Date,Description,Amount,Balance\n09/01/2026,CAFE,-4.50,10.00\n09/02/2026,LIVRES,-12.00\n",
            Currency::Usd,
        )
        .unwrap_err();
        let failure = err.import_failure().unwrap();
        assert_eq!(
            (failure.code, failure.stage, failure.row),
            ("import.csv.column_count", "csv.rows", Some(3))
        );
        assert_eq!(
            failure
                .fields
                .iter()
                .map(|f| (f.index, f.kind, f.shape.as_str()))
                .collect::<Vec<_>>(),
            [
                (0, FieldKind::Date, "dd/dd/dddd"),
                (1, FieldKind::Text, "A{6}"),
                (2, FieldKind::Number, "-dd.dd")
            ]
        );
        assert_eq!(err.to_string(), "import.csv.column_count stage=csv.rows");
        // A fixed currency is judged on the heading line.
        let err = read(
            "Date,Description,Amount,Balance\n09/01/2026,CAFE,-4.50,10.00\n",
            Currency::Eur,
        )
        .unwrap_err();
        let failure = err.import_failure().unwrap();
        assert_eq!(
            (failure.code, failure.row, failure.fields.len()),
            ("import.csv.currency", Some(1), 4)
        );
    }

    #[test]
    fn rows_keep_every_cell_and_read_the_optional_columns() {
        let file = read_file(
            "Transaction Date,Posted Date,Description,Amount\r\n08/31/2026,09/01/2026,MARROWGATE PHARMACY,12.00\r\n\r\n,09/02/2026, Kettlebrook ,-3.00\r\n09/03/2026,09/04/2026,WRENFIELD BOOKS,1.2.3\r\n",
            Currency::Usd,
        );
        assert_eq!(
            (file.profile_id.as_str(), file.stable_ids, file.raw.len()),
            ("inv-us-card", false, 3)
        );
        assert_eq!(
            file.raw[1],
            RawRecord {
                row: 4,
                fields: [
                    ("Transaction Date", ""),
                    ("Posted Date", "09/02/2026"),
                    ("Description", " Kettlebrook "),
                    ("Amount", "-3.00")
                ]
                .map(|(h, c)| (h.to_string(), c.to_string()))
                .to_vec(),
            }
        );
        assert_eq!(
            file.rows,
            [
                RowReading::Parsed(ParsedRow {
                    row: 2,
                    posted_date: ymd(2026, 9, 1).unwrap(),
                    transaction_date: Some(ymd(2026, 8, 31).unwrap()),
                    amount_minor: -1200,
                    description: "MARROWGATE PHARMACY".to_string(),
                    source_id: None,
                }),
                RowReading::Parsed(ParsedRow {
                    row: 4,
                    posted_date: ymd(2026, 9, 2).unwrap(),
                    transaction_date: None,
                    amount_minor: 300,
                    description: " Kettlebrook ".to_string(),
                    source_id: None,
                }),
                RowReading::NeedsReview {
                    row: 5,
                    reason: "amount.malformed"
                },
            ]
        );
        // A transaction date that is not blank must read like the posted date.
        assert_eq!(
            read(
                "Transaction Date,Posted Date,Description,Amount\n31/08/2026,09/01/2026,X,1.00\n",
                Currency::Usd
            )
            .unwrap_err()
            .code(),
            "import.csv.date"
        );
    }

    #[test]
    fn heading_is_found_where_the_profile_says_or_near_the_top() {
        // Lone carriage returns end lines too; a quoted cell keeps its separator.
        let file = read_file(
            "Date,Description,Amount,Balance\r09/01/2026,\"CAFE, TABAC\",\"-1,004.50\",10.00\r",
            Currency::Usd,
        );
        assert_eq!(file.raw[0].row, 2);
        let RowReading::Parsed(row) = &file.rows[0] else {
            panic!()
        };
        assert_eq!(
            (row.description.as_str(), row.amount_minor),
            ("CAFE, TABAC", -100450)
        );
        // Below line 20, the heading is found only at `skip_above + 1`.
        let deep = format!(
            "{}Date,Description,Amount,Balance\n09/01/2026,CAFE,-4.50,10.00\n",
            "preamble\n".repeat(20)
        );
        assert!(matches!(
            read(&deep, Currency::Usd).unwrap(),
            CsvOutcome::NeedsMapping(_)
        ));
        let mut profiles = built_in();
        profiles[3].skip_above = 20;
        assert!(matches!(
            read_csv(deep.as_bytes(), &profiles, Currency::Usd).unwrap(),
            CsvOutcome::Read(_)
        ));
        // A profile whose columns pass the heading it found is refused, not read.
        profiles[3].balance_column = Some(4);
        assert_eq!(
            read_csv(deep.as_bytes(), &profiles, Currency::Usd)
                .unwrap_err()
                .to_string(),
            "import.profile_invalid field=balance_column"
        );
    }

    #[test]
    fn a_footer_line_is_dropped_only_when_it_would_not_read_as_a_row() {
        let mut profiles = built_in();
        let us = profiles
            .iter_mut()
            .find(|p| p.id == "inv-us-checking")
            .unwrap();
        us.skip_below = 1;
        // The heading and one row.
        let top = "Date,Description,Amount,Balance\n09/01/2026,CAFE,-4.50,10.00\n";
        // A footer with another cell count, or with the heading's count and no date the
        // profile reads, is dropped.
        for footer in [
            "End of statement\n",
            "Total,,-4.50,\n",
            "\n\nTotal,,-4.50,\n\n",
        ] {
            let CsvOutcome::Read(file) = read_csv(
                format!("{top}{footer}").as_bytes(),
                &profiles,
                Currency::Usd,
            )
            .unwrap() else {
                panic!()
            };
            assert_eq!(file.raw.len(), 1, "{footer:?}");
        }
        // A last line that reads as a row is never dropped as the footer: the whole file fails.
        for text in [
            format!("{top}09/02/2026,LIVRES,-12.00,-2.00\n"),
            format!("{top}09/02/2026,LIVRES,1.2.3,\n"),
            "Date,Description,Amount,Balance\n09/02/2026,LIVRES,-12.00,-2.00\n".to_string(),
        ] {
            let err = read_csv(text.as_bytes(), &profiles, Currency::Usd).unwrap_err();
            let failure = err.import_failure().unwrap();
            assert_eq!(
                (failure.code, failure.stage, failure.profile_id.as_deref()),
                ("import.csv.footer", "csv.rows", Some("inv-us-checking"))
            );
            assert_eq!(
                (failure.row, failure.fields[0].kind, failure.fields.len()),
                (
                    Some(u32::try_from(text.lines().count()).unwrap()),
                    FieldKind::Date,
                    4
                )
            );
            assert_eq!(err.to_string(), "import.csv.footer stage=csv.rows");
        }
        // With no line after the heading there is nothing to check or drop.
        let CsvOutcome::Read(file) = read_csv(
            b"Date,Description,Amount,Balance\n",
            &profiles,
            Currency::Usd,
        )
        .unwrap() else {
            panic!()
        };
        assert!(file.raw.is_empty());
    }

    #[test]
    fn utf8_text_never_reads_under_a_windows_1252_profile() {
        // The reference profile with a heading of plain ASCII letters, which reads the same in
        // either encoding, so only the bytes below it can tell the two apart.
        let mut profiles = built_in();
        let fr = profiles
            .iter_mut()
            .find(|p| p.id == "inv-fr-checking")
            .unwrap();
        fr.heading = HeadingMatch::Cells(
            ["Date", "Libelle", "Debit", "Credit"]
                .map(String::from)
                .to_vec(),
        );
        (fr.skip_above, fr.skip_below) = (0, 0);
        let text = "Date;Libelle;Debit;Credit\r\n03/09/2026;CARTE X0005 02/09 ÉPICERIE VAUCLOS;87,33;\r\n17/09/2026;VIREMENT RECU;;1\u{a0}234,56\r\n";
        // As UTF-8 the file gets a proposal; no row is read with its letters garbled.
        let CsvOutcome::NeedsMapping(p) =
            read_csv(text.as_bytes(), &profiles, Currency::Eur).unwrap()
        else {
            panic!()
        };
        assert_eq!((p.encoding, p.heading_row), (TextEncoding::Utf8, Some(1)));
        // The same text in Windows-1252 is read, every letter and amount as written.
        let (bytes, _, unmappable) = encoding_rs::WINDOWS_1252.encode(text);
        assert!(!unmappable);
        let CsvOutcome::Read(file) = read_csv(&bytes, &profiles, Currency::Eur).unwrap() else {
            panic!()
        };
        let parsed: Vec<(&str, i64)> = file
            .rows
            .iter()
            .map(|row| match row {
                RowReading::Parsed(p) => (p.description.as_str(), p.amount_minor),
                RowReading::NeedsReview { reason, .. } => panic!("{reason}"),
            })
            .collect();
        assert_eq!(
            parsed,
            [
                ("CARTE X0005 02/09 ÉPICERIE VAUCLOS", -8733),
                ("VIREMENT RECU", 123_456)
            ]
        );
        // Plain ASCII reads the same in both, and UTF-8 after a byte-order mark is decoded as
        // UTF-8 whatever the profile pins: both are read.
        let ascii = text.replace('É', "E").replace('\u{a0}', " ");
        let mut marked = UTF8_MARK.to_vec();
        marked.extend_from_slice(text.as_bytes());
        for bytes in [ascii.into_bytes(), marked] {
            let CsvOutcome::Read(file) = read_csv(&bytes, &profiles, Currency::Eur).unwrap() else {
                panic!()
            };
            assert_eq!(file.profile_id, "inv-fr-checking");
            assert!(
                file.rows
                    .iter()
                    .all(|row| matches!(row, RowReading::Parsed(_)))
            );
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_at_all_fails_before_any_profile() {
        assert_eq!(
            read_csv(&vec![b'a'; MAX_FILE_BYTES + 1], &built_in(), Currency::Usd)
                .unwrap_err()
                .code(),
            "import.too_large"
        );
        let err = read_csv(&[0xFF, 0xFE, b'D', 0], &built_in(), Currency::Usd).unwrap_err();
        let failure = err.import_failure().unwrap();
        assert_eq!(
            (failure.code, failure.stage, failure.profile_id.as_deref()),
            ("import.encoding", "file.decode", None)
        );
        // No profile and no separator: one column, judged by its shapes.
        let CsvOutcome::NeedsMapping(p) = read("one line of prose\n", Currency::Usd).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            (p.encoding, p.separator, p.heading_row),
            (TextEncoding::Utf8, None, None)
        );
        assert_eq!(
            p.columns,
            [ColumnProposal {
                index: 0,
                heading: None,
                shape: "aaa aaaa aa a{5}".to_string(),
                role: Role::Description,
                evidence: "shape",
            }]
        );
    }

    #[test]
    fn a_proposal_names_the_heading_words_and_first_shapes() {
        let CsvOutcome::NeedsMapping(p) = read(
            "Solde : 1 234,56\nDate;Libellé;Montant;\n01/09/2026;CAFE;-4,50;\n",
            Currency::Eur,
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!((p.separator, p.heading_row), (Some(';'), Some(2)));
        assert_eq!(
            p.columns
                .iter()
                .map(|c| (c.heading.as_deref(), c.shape.as_str(), c.role))
                .collect::<Vec<_>>(),
            [
                (Some("Date"), "dd/dd/dddd", Role::Date),
                (Some("Libellé"), "AAAA", Role::Description),
                (Some("Montant"), "-d,dd", Role::Amount),
                (None, "", Role::Ignore)
            ]
        );
        // Two date columns and two number columns: the first of each is proposed.
        let CsvOutcome::NeedsMapping(p) = read(
            "08/31/2026|09/01/2026|12.00|CAFE|PAIN DE MIE|1\n08/30/2026|09/02/2026|3.00|LIVRES|PAIN|2\n",
            Currency::Usd,
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(
            p.columns.iter().map(|c| c.role).collect::<Vec<_>>(),
            [
                Role::Date,
                Role::Ignore,
                Role::Amount,
                Role::Ignore,
                Role::Description,
                Role::Ignore
            ]
        );
    }
}
