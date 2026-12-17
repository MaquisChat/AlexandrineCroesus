//! Built from invented samples; confirm against layout samples in stage 3.
//! The QIF layout handled here comes from general knowledge of the format, not from a source read for this project.
//!
//! The in-house QIF reader (stage 2 plan, task 2.6), best effort: QIF has no identifiers, no
//! currency and no stated date order. A file holds one list of records of type `Bank`, `CCard`
//! or `Cash`; each record is lines of a field code and its text, ending with `^`. Dates are read
//! in the one order that fits every record; when both orders fit and read a date differently,
//! nothing is read until the caller states the order (stage 2 plan, decision 10). An amount is
//! read only when one reading is possible, otherwise its row goes to review. A failure names its
//! stage and code, and for a record its number and the shape of each field, never a value from
//! the file.

use super::detect::{decode, lines};
use super::numbers::AmountReading;
use super::shape::{field_kind, shape};
use super::{
    FieldShape, ImportFailure, ParsedRow, RawRecord, ReadFile, ReasonCode, RowReading, check_size,
};
use crate::error::{Error, Result};

/// The profile id of every file this reader reads.
const PROFILE_ID: &str = "qif";

/// The list types that hold an account's transactions (general knowledge, listed in note 0015).
const LIST_TYPES: [&str; 3] = ["Bank", "CCard", "Cash"];

/// The order of day and month in a date whose year comes last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateOrder {
    DayFirst,
    MonthFirst,
}

/// A QIF file read, or the question it raises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QifOutcome {
    Read(ReadFile),
    /// Every date fits both orders and at least one reads differently in each: the caller
    /// must state the order. Nothing has been read.
    NeedsDateOrder,
}

/// Reads a QIF file. The size is checked first (`import.too_large`), then the text is decoded
/// as UTF-8, or Windows-1252 when it is not valid UTF-8 (`import.encoding`). The file's lines
/// must hold one list of records (`import.qif.type`) of whole records (`import.qif.record`),
/// whose dates fit one order, or `order` when it is given (`import.qif.dates`).
pub fn read_qif(bytes: &[u8], order: Option<DateOrder>) -> Result<QifOutcome> {
    check_size(bytes.len())?;
    let (text, _) = decode(bytes, None)?;
    let records = records(&text)?;
    let Some(dates) = dates(&records, order)? else {
        return Ok(QifOutcome::NeedsDateOrder);
    };
    let mut raw = Vec::with_capacity(records.len());
    let mut rows = Vec::with_capacity(records.len());
    for (record, posted_date) in records.into_iter().zip(dates) {
        rows.push(record.reading(posted_date));
        raw.push(RawRecord {
            row: record.number,
            fields: record.fields,
        });
    }
    Ok(QifOutcome::Read(ReadFile {
        profile_id: PROFILE_ID.to_string(),
        stable_ids: false,
        raw,
        rows,
        closing_balance: None,
        account_last4: None,
    }))
}

/// One record: its number from 1 and every line as (field code, text), in order.
struct Record {
    number: u32,
    fields: Vec<(String, String)>,
}

impl Record {
    /// The text of the first line with this field code.
    fn field(&self, code: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| field == code)
            .map(|(_, text)| text.as_str())
    }

    /// The text of `D`, which `records` has checked is present.
    fn date_text(&self) -> &str {
        self.field("D").unwrap_or_default()
    }

    /// The record's row on `posted_date`: the amount from `T`, or from `U` when there is no
    /// `T`; the description `P`, then a space and `M`. A `T` and a `U` that read differently
    /// send the row to review.
    fn reading(&self, posted_date: ::time::Date) -> RowReading {
        let (total, other) = (self.field("T"), self.field("U"));
        let amount = match (total, other) {
            (Some(total), Some(other)) if qif_amount(total) != qif_amount(other) => {
                AmountReading::NeedsReview("qif.amount_conflict")
            }
            // `records` has checked that a `T` or a `U` is present.
            _ => qif_amount(total.or(other).unwrap_or_default()),
        };
        match amount {
            AmountReading::Minor(amount_minor) => RowReading::Parsed(ParsedRow {
                row: self.number,
                posted_date,
                transaction_date: None,
                amount_minor,
                description: self.description(),
                source_id: None,
            }),
            AmountReading::NeedsReview(reason) => RowReading::NeedsReview {
                row: self.number,
                reason,
            },
        }
    }

    /// `P`, then a space and `M` when `M` is not blank; `M` alone when `P` is absent or blank;
    /// otherwise empty. The texts are kept as written.
    fn description(&self) -> String {
        let text = |code| self.field(code).filter(|text| !text.trim().is_empty());
        match (text("P"), text("M")) {
            (Some(payee), Some(memo)) => format!("{payee} {memo}"),
            (Some(text), None) | (None, Some(text)) => text.to_string(),
            (None, None) => String::new(),
        }
    }

    /// `import.qif.record` or `import.qif.dates` for this record, with its number and the
    /// shape of each field.
    fn failure(&self, code: &'static str) -> Error {
        ImportFailure {
            row: Some(self.number),
            fields: field_shapes(&self.fields),
            ..qif_failure("qif.records", code)
        }
        .into_error()
    }
}

/// Where the reader stands in the file's lines.
enum Place {
    /// No list of records has started.
    BeforeList,
    /// Inside an `!Account` block, up to its `^`.
    Account,
    /// In the list of records.
    List,
}

/// The records of the file's one list, judged line by line. Lines are trimmed of line endings
/// only, and blank lines are skipped. `!Type:Bank`, `!Type:CCard` and `!Type:Cash` start the
/// list; `!Option:` and `!Clear:` lines are skipped; after `!Account`, lines up to the next `^`
/// are skipped. Any other `!Type:` or `!` line, a second list, an `!Account` after the list has
/// started, a record before the list or a file with no list is `import.qif.type`. A record is
/// the lines up to `^`; one with no `D`, with neither `T` nor `U`, with two `D`, `T` or `U`
/// lines, or not ended by `^` before a `!` line or the end of the file is `import.qif.record`.
fn records(text: &str) -> Result<Vec<Record>> {
    let type_failure = || qif_failure("qif.type", "import.qif.type").into_error();
    let mut place = Place::BeforeList;
    let mut records = Vec::new();
    let mut open: Option<Record> = None;
    let mut number: u32 = 0;
    for (_, line) in lines(text) {
        if line.trim().is_empty() {
            continue;
        }
        if let Place::Account = place {
            if line.starts_with('^') {
                place = Place::BeforeList;
            }
            continue;
        }
        if line.starts_with('!') {
            if let Some(record) = open {
                return Err(record.failure("import.qif.record"));
            }
            match (header(line), &place) {
                (Header::Skipped, _) => {}
                (Header::List, Place::BeforeList) => place = Place::List,
                (Header::Account, Place::BeforeList) => place = Place::Account,
                _ => return Err(type_failure()),
            }
            continue;
        }
        if !matches!(place, Place::List) {
            return Err(type_failure());
        }
        if line.starts_with('^') {
            let record = open.take().unwrap_or_else(|| {
                number = number.saturating_add(1);
                Record {
                    number,
                    fields: Vec::new(),
                }
            });
            check_record(&record)?;
            records.push(record);
            continue;
        }
        let record = open.get_or_insert_with(|| {
            number = number.saturating_add(1);
            Record {
                number,
                fields: Vec::new(),
            }
        });
        let mut chars = line.chars();
        let code = chars.next().map(String::from).unwrap_or_default();
        record.fields.push((code, chars.as_str().to_string()));
    }
    if let Some(record) = open {
        return Err(record.failure("import.qif.record"));
    }
    match place {
        Place::List => Ok(records),
        Place::BeforeList | Place::Account => Err(type_failure()),
    }
}

/// A whole record has exactly one `D`, and one `T`, one `U` or one of each. Two of a code
/// would mean a lost `^` between two records, and reading one of them would drop the other.
fn check_record(record: &Record) -> Result<()> {
    let count = |code: &str| {
        record
            .fields
            .iter()
            .filter(|(field, _)| field == code)
            .count()
    };
    let (dates, totals, others) = (count("D"), count("T"), count("U"));
    if dates != 1 || totals > 1 || others > 1 || totals + others == 0 {
        return Err(record.failure("import.qif.record"));
    }
    Ok(())
}

/// What a line starting `!` announces.
enum Header {
    /// `!Type:Bank`, `!Type:CCard` or `!Type:Cash`.
    List,
    /// `!Account`.
    Account,
    /// `!Option:…` or `!Clear:…`.
    Skipped,
    /// Any other line starting `!`, another `!Type:` among them.
    Other,
}

/// The keys are matched as written, as `sniff_kind` matches them; a list type's name is
/// compared without regard to ASCII case or the white space around it.
fn header(line: &str) -> Header {
    let line = line.trim_end();
    if let Some(name) = line.strip_prefix("!Type:") {
        let name = name.trim();
        if LIST_TYPES
            .iter()
            .any(|list| list.eq_ignore_ascii_case(name))
        {
            Header::List
        } else {
            Header::Other
        }
    } else if line == "!Account" {
        Header::Account
    } else if line.starts_with("!Option:") || line.starts_with("!Clear:") {
        Header::Skipped
    } else {
        Header::Other
    }
}

/// Every record's date, read in `order` when it is given and fits every date, otherwise in the
/// only order that fits every date; `None` when both fit and some date reads differently in
/// each. When no order fits every date, the failure names the first record after which none
/// fits the dates read so far: `import.qif.dates`.
fn dates(records: &[Record], order: Option<DateOrder>) -> Result<Option<Vec<::time::Date>>> {
    let mut fitting = match order {
        Some(order) => vec![order],
        None => vec![DateOrder::DayFirst, DateOrder::MonthFirst],
    };
    for record in records {
        fitting.retain(|&order| qif_date(record.date_text(), order).is_some());
        if fitting.is_empty() {
            return Err(record.failure("import.qif.dates"));
        }
    }
    // Every order left in `fitting` reads every date.
    let read = |order| {
        records
            .iter()
            .map(|record| qif_date(record.date_text(), order))
            .collect::<Option<Vec<_>>>()
    };
    Ok(match fitting.as_slice() {
        [one] => read(*one),
        _ => {
            let day_first = read(DateOrder::DayFirst);
            if day_first == read(DateOrder::MonthFirst) {
                day_first
            } else {
                None
            }
        }
    })
}

/// A date: three numbers divided by `/`, `-`, `.` or `'`, with white space allowed around them.
/// A first part of four digits is year, month, day. Otherwise day and month come in `order`,
/// each of one or two digits, and the year last, of four digits or of two meaning 2000 plus
/// it. Anything else, or a date that does not exist, is `None`.
fn qif_date(text: &str, order: DateOrder) -> Option<::time::Date> {
    let mut parts = text.split(['/', '-', '.', '\'']).map(str::trim);
    let (first, second, third) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let day_or_month = |part: &str| (1..=2).contains(&part.len());
    let (year, month, day) = if first.len() == 4 {
        (first, second, third)
    } else {
        let (month, day) = match order {
            DateOrder::DayFirst => (second, first),
            DateOrder::MonthFirst => (first, second),
        };
        (third, month, day)
    };
    if !day_or_month(month) || !day_or_month(day) {
        return None;
    }
    let year = match (year.len(), number(year)?) {
        (2, short) => 2000 + short,
        (4, full) => full,
        _ => return None,
    };
    crate::time::ymd(
        i32::try_from(year).ok()?,
        u8::try_from(number(month)?).ok()?,
        u8::try_from(number(day)?).ok()?,
    )
    .ok()
}

/// The value of one to four ASCII digits.
fn number(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(
        text.bytes()
            .fold(0, |value, b| value * 10 + u32::from(b - b'0')),
    )
}

/// An amount in minor units, read only when one reading is possible. After white space is
/// trimmed: an optional leading `-`, then digits with at most `,` and `.` as marks. No mark:
/// whole units. One kind of mark, once, followed by 1 or 2 digits: the decimal mark. Both kinds,
/// the later one once and followed by exactly 2 digits, the earlier one only between groups of
/// 3 digits after a first group of 1 to 3: the later is the decimal mark. One kind of mark,
/// once, followed by exactly 3 digits: `amount.ambiguous`. A value too large: `amount.overflow`.
/// Anything else: `amount.malformed`.
fn qif_amount(text: &str) -> AmountReading {
    match qif_minor(text) {
        Ok(minor) => AmountReading::Minor(minor),
        Err(reason) => AmountReading::NeedsReview(reason),
    }
}

fn qif_minor(text: &str) -> std::result::Result<i64, ReasonCode> {
    let text = text.trim();
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    if !body
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b',' || b == b'.')
    {
        return Err("amount.malformed");
    }
    let (whole, fraction) = match body.rfind([',', '.']) {
        None => (body, ""),
        Some(at) => {
            let (whole, fraction) = (&body[..at], &body[at + 1..]);
            let later = body.as_bytes()[at];
            let earlier = if later == b',' { '.' } else { ',' };
            if whole.bytes().any(|b| b == later) {
                return Err("amount.malformed");
            }
            if whole.contains(earlier) {
                if fraction.len() != 2 || !grouped(whole, earlier) {
                    return Err("amount.malformed");
                }
            } else if fraction.len() == 3 && !whole.is_empty() {
                return Err("amount.ambiguous");
            } else if !(1..=2).contains(&fraction.len()) {
                return Err("amount.malformed");
            }
            (whole, fraction)
        }
    };
    if whole.is_empty() {
        return Err("amount.malformed");
    }
    let digits = |text: &str| {
        text.bytes()
            .filter(u8::is_ascii_digit)
            .try_fold(0i64, |value, b| {
                value
                    .checked_mul(10)
                    .and_then(|value| value.checked_add(i64::from(b - b'0')))
            })
    };
    let cents = match fraction.len() {
        0 => Some(0),
        1 => digits(fraction).map(|tenths| tenths * 10),
        _ => digits(fraction),
    };
    let minor = digits(whole)
        .and_then(|units| units.checked_mul(100))
        .zip(cents)
        .and_then(|(units, cents)| units.checked_add(cents))
        .ok_or("amount.overflow")?;
    if negative { Ok(-minor) } else { Ok(minor) }
}

/// Digits divided by `mark` into a first group of 1 to 3 digits and later groups of exactly 3.
fn grouped(whole: &str, mark: char) -> bool {
    whole.split(mark).enumerate().all(|(index, group)| {
        let size_ok = if index == 0 {
            (1..=3).contains(&group.len())
        } else {
            group.len() == 3
        };
        size_ok && group.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The kind and shape of each field's text, which hold no value.
fn field_shapes(fields: &[(String, String)]) -> Vec<FieldShape> {
    fields
        .iter()
        .enumerate()
        .map(|(index, (_, text))| FieldShape {
            index,
            kind: field_kind(text),
            shape: shape(text),
        })
        .collect()
}

/// A failure of this reader, which names its profile.
fn qif_failure(stage: &'static str, code: &'static str) -> ImportFailure {
    ImportFailure {
        profile_id: Some(PROFILE_ID.to_string()),
        ..ImportFailure::new(stage, code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_read_only_when_one_reading_is_possible() {
        use AmountReading::{Minor, NeedsReview};
        assert_eq!(qif_amount("-4.50"), Minor(-450));
        assert_eq!(qif_amount("-1,234.56"), Minor(-123456));
        assert_eq!(qif_amount("1.234,56"), Minor(123456));
        assert_eq!(qif_amount("12"), Minor(1200));
        assert_eq!(qif_amount("1,234"), NeedsReview("amount.ambiguous"));
        assert_eq!(qif_amount("1.2.3"), NeedsReview("amount.malformed"));
    }

    fn read(text: &str, order: Option<DateOrder>) -> Result<QifOutcome> {
        read_qif(text.as_bytes(), order)
    }

    fn file(text: &str) -> ReadFile {
        match read(text, None).unwrap() {
            QifOutcome::Read(r) => r,
            QifOutcome::NeedsDateOrder => panic!("no order was needed"),
        }
    }

    fn failure(text: &str) -> ImportFailure {
        read(text, None)
            .unwrap_err()
            .import_failure()
            .unwrap()
            .clone()
    }

    fn ymd(year: i32, month: u8, day: u8) -> ::time::Date {
        crate::time::ymd(year, month, day).unwrap()
    }

    #[test]
    fn records_keep_every_line_and_read_their_fields() {
        let r = file(concat!(
            "!Type:CCard\r\n",
            "D2026-09-01\r\nU-4.50\r\nPBRASSFERN COFFEE\r\nMCARD 0009\r\nN101\r\nLDining\r\nSsplit\r\n^\r\n",
            "\r\n",
            "D 9/ 2'26\r\nT12\r\nM  memo only \r\n^\r\n",
            "D09/13/2026\r\nT-1.00\r\nU-1\r\nP \r\n^\r\n",
            "D09/14/2026\r\nT-1.00\r\nU-2.00\r\nPWRENFIELD BOOKS\r\n^\r\n",
            "D09/15/2026\r\nT1,234\r\n^\r\n",
        ));
        assert_eq!(
            (
                r.profile_id.as_str(),
                r.stable_ids,
                r.closing_balance,
                r.account_last4
            ),
            ("qif", false, None, None)
        );
        let field = |code: &str, text: &str| (code.to_string(), text.to_string());
        assert_eq!(
            r.raw[0].fields,
            [
                field("D", "2026-09-01"),
                field("U", "-4.50"),
                field("P", "BRASSFERN COFFEE"),
                field("M", "CARD 0009"),
                field("N", "101"),
                field("L", "Dining"),
                field("S", "split")
            ]
        );
        assert_eq!(r.raw[1].fields[2], field("M", "  memo only "));
        assert_eq!(
            r.raw.iter().map(|raw| raw.row).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5]
        );
        let row = |row, posted_date, amount_minor, description: &str| {
            RowReading::Parsed(ParsedRow {
                row,
                posted_date,
                transaction_date: None,
                amount_minor,
                description: description.to_string(),
                source_id: None,
            })
        };
        assert_eq!(
            r.rows,
            [
                // `U` when there is no `T`; `P`, a space and `M`.
                row(1, ymd(2026, 9, 1), -450, "BRASSFERN COFFEE CARD 0009"),
                // Spaces around the date's numbers and a two-digit year; `M` alone, as written.
                row(2, ymd(2026, 9, 2), 1200, "  memo only "),
                // A `T` and a `U` that read alike; a blank `P` is no description.
                row(3, ymd(2026, 9, 13), -100, ""),
                RowReading::NeedsReview {
                    row: 4,
                    reason: "qif.amount_conflict"
                },
                RowReading::NeedsReview {
                    row: 5,
                    reason: "amount.ambiguous"
                },
            ]
        );
    }

    #[test]
    fn one_list_after_skipped_headers_and_nothing_else() {
        let skipped = concat!(
            "!Option:AutoSwitch\n!Account\nNChecking\nTBank\n!Type:Invst\n^\n!Clear:AutoSwitch\n",
            "!Type: bank \nD2026-09-01\nT-1\n^\n!Option:AllXfr\n",
        );
        assert_eq!(file(skipped).rows.len(), 1);
        assert_eq!(file("!Type:Cash\n").rows, []);
        let record = "D2026-09-01\nT-1\n^\n";
        for text in [
            "!Type:Invst\nD2026-09-01\nT-1\n^\n".to_string(),
            "!Type:Cat\nNDining\n^\n".to_string(),
            "!TYPE:Bank\n".to_string(),
            "!Unknown\n!Type:Bank\n".to_string(),
            format!("!Type:Bank\n{record}!Type:Bank\n{record}"),
            format!("!Type:Bank\n{record}!Account\nNSavings\n^\n{record}"),
            record.to_string(),
            "!Option:AutoSwitch\n".to_string(),
            "!Account\nNChecking\nTBank\n".to_string(),
            format!("!Account\nNChecking\n!Type:Bank\n{record}"),
            String::new(),
        ] {
            let failure = failure(&text);
            assert_eq!(
                (
                    failure.code,
                    failure.stage,
                    failure.profile_id.as_deref(),
                    failure.row
                ),
                ("import.qif.type", "qif.type", Some("qif"), None),
                "{text:?}"
            );
        }
    }

    #[test]
    fn broken_records_fail_with_their_number_and_shapes_only() {
        let good = "!Type:Bank\nD2026-09-01\nT-1\n^\n";
        for (tail, code, row) in [
            ("T-4.50\nPCANARY-7QX2M9KA\n^\n", "import.qif.record", 2),
            ("D2026-09-02\nPCANARY-7QX2M9KA\n^\n", "import.qif.record", 2),
            (
                "D2026-09-02\nT-4.50\nD2026-09-03\nT-5.00\n^\n",
                "import.qif.record",
                2,
            ),
            ("D2026-09-02\nT-4.50\nT-5.00\n^\n", "import.qif.record", 2),
            ("D2026-09-02\nU-4.50\nU-5.00\n^\n", "import.qif.record", 2),
            ("^\n", "import.qif.record", 2),
            ("D2026-09-02\nT-4.50\n", "import.qif.record", 2),
            (
                "D2026-09-02\nT-4.50\n!Option:AutoSwitch\n^\n",
                "import.qif.record",
                2,
            ),
            ("D2026-02-30\nT-4.50\n^\n", "import.qif.dates", 2),
            ("D09/02\nT-4.50\n^\n", "import.qif.dates", 2),
            (
                "D13/02/2026\nT-4.50\n^\nD02/13/2026\nT-4.50\n^\n",
                "import.qif.dates",
                3,
            ),
        ] {
            let text = format!("{good}{tail}");
            let err = read(&text, None).unwrap_err();
            let failure = err.import_failure().unwrap();
            assert_eq!(
                (
                    failure.code,
                    failure.stage,
                    failure.profile_id.as_deref(),
                    failure.row
                ),
                (code, "qif.records", Some("qif"), Some(row)),
                "{tail:?}"
            );
            let shown = format!("{err} {err:?}");
            for value in ["CANARY", "7QX2M9KA", "4.50", "2026", "13/02"] {
                assert!(!shown.contains(value), "{tail:?}");
            }
        }
        let failure = failure(&format!("{good}T-4.50\nPCANARY-7QX2M9KA\n^\n"));
        assert_eq!(
            failure.fields,
            [
                FieldShape {
                    index: 0,
                    kind: crate::import::FieldKind::Number,
                    shape: "-d.dd".to_string()
                },
                FieldShape {
                    index: 1,
                    kind: crate::import::FieldKind::Text,
                    shape: "A{6}-dAAdAdAA".to_string()
                }
            ]
        );
    }

    #[test]
    fn dates_in_every_written_form_and_the_order_they_need() {
        use DateOrder::{DayFirst, MonthFirst};
        for order in [DayFirst, MonthFirst] {
            assert_eq!(qif_date("2026-09-01", order), Some(ymd(2026, 9, 1)));
            assert_eq!(qif_date(" 2026 / 9 / 1 ", order), Some(ymd(2026, 9, 1)));
            for text in [
                "1/2/026",
                "1/2/6",
                "1/2/2026/1",
                "123/1/2026",
                "1/2",
                "a/2/2026",
                "2026/13/01",
                "1/2/20261",
                "",
            ] {
                assert_eq!(qif_date(text, order), None, "{text}");
            }
        }
        assert_eq!(qif_date("1/2/26", DayFirst), Some(ymd(2026, 2, 1)));
        assert_eq!(qif_date("1/2/26", MonthFirst), Some(ymd(2026, 1, 2)));
        assert_eq!(qif_date("02.03.2026", DayFirst), Some(ymd(2026, 3, 2)));
        assert_eq!(qif_date("02-03-2026", MonthFirst), Some(ymd(2026, 2, 3)));
        assert_eq!(qif_date(" 9/ 2'26", MonthFirst), Some(ymd(2026, 9, 2)));
        assert_eq!(qif_date("31/04/2026", DayFirst), None);
        assert_eq!(qif_date("29/02/2026", DayFirst), None);
        // Dates that read alike in both orders need no order; a stated order is used.
        let alike = "!Type:Bank\nD2026-09-01\nT-1\n^\nD05/05/2026\nT-1\n^\n";
        assert_eq!(file(alike).rows.len(), 2);
        let ambiguous = "!Type:Bank\nD03/04/2026\nT-1\n^\n";
        assert_eq!(read(ambiguous, None).unwrap(), QifOutcome::NeedsDateOrder);
        let QifOutcome::Read(r) = read(ambiguous, Some(MonthFirst)).unwrap() else {
            panic!()
        };
        assert!(matches!(&r.rows[0], RowReading::Parsed(p) if p.posted_date == ymd(2026, 3, 4)));
        // A broken record is refused before any question is asked.
        assert_eq!(
            read("!Type:Bank\nD03/04/2026\n^\n", None)
                .unwrap_err()
                .code(),
            "import.qif.record"
        );
    }

    #[test]
    fn amounts_with_more_marks_signs_and_sizes() {
        use AmountReading::{Minor, NeedsReview};
        for (text, minor) in [
            ("4.5", 450),
            ("-0.05", -5),
            (" -4.50 ", -450),
            ("1.234.567,89", 123456789),
            ("4,5", 450),
        ] {
            assert_eq!(qif_amount(text), Minor(minor), "{text}");
        }
        assert_eq!(qif_amount("1234,567"), NeedsReview("amount.ambiguous"));
        for text in [
            "1,234,567",
            "1,23.45",
            "1234.567,89",
            "1,234.5",
            "12.",
            ".50",
            ",234",
            "+1.00",
            "$1.00",
            "1 234,56",
            "",
            "-",
            "--1",
            "1-",
        ] {
            assert_eq!(qif_amount(text), NeedsReview("amount.malformed"), "{text}");
        }
        assert_eq!(
            qif_amount("99999999999999999999"),
            NeedsReview("amount.overflow")
        );
    }

    #[test]
    fn text_is_utf8_or_windows_1252() {
        let mut bytes = b"!Type:Bank\nD2026-09-01\nT-1\nP\xC9PICERIE VAUCLOS\n^\n".to_vec();
        let QifOutcome::Read(r) = read_qif(&bytes, None).unwrap() else {
            panic!()
        };
        assert!(
            matches!(&r.rows[0], RowReading::Parsed(p) if p.description == "\u{c9}PICERIE VAUCLOS")
        );
        bytes.splice(0..0, [0xFF, 0xFE]);
        assert_eq!(
            read_qif(&bytes, None).unwrap_err().code(),
            "import.encoding"
        );
    }
}
