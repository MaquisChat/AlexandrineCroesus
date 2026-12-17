//! Invented bank files in every format the importer reads, and the list of accounts later tests
//! build from them (docs/plans/stage-2-ledger-import.md, task 2.3).
//!
//! Nine families, each one invented account. A family's scenario is drawn once from its own
//! stream (`bank/<family>`) and feeds both of its files: file 1 covers 2026-09-01 to
//! 2026-09-30, file 2 covers 2026-09-21 to 2026-10-20, so the two share ten days row for row.
//! `bank/broken/` holds good files with one deliberate fault each; `bank/expected.json` holds
//! what the tests of later tasks count on.

mod broken;
mod csv;
mod ofx;
mod qif;

use std::collections::BTreeSet;

use time::{Date, Month};

use crate::accounts::{card_ending, fr_iban, us_account_number};
use crate::names::{Country, banks, merchants, people};
use crate::rng::{SplitMix64, canary, stream};

/// The layout a family's files are written in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    UsChecking,
    UsCard,
    FrChecking,
    FrSavings,
    FrOfxBank,
    FrOfxCard,
    UsOfx2Bank,
    UsQfxCard,
    UsQif,
}

/// One invented account and the shape of its files.
struct Family {
    key: &'static str,
    format: Format,
    country: Country,
    /// The account type as `expected.json` and the ledger write it.
    kind: &'static str,
    extension: &'static str,
}

impl Family {
    fn is_card(&self) -> bool {
        self.kind == "card"
    }
    fn is_french(&self) -> bool {
        matches!(self.country, Country::Fr)
    }
}

/// In `expected.json` order: a main account comes before the card it settles.
const FAMILIES: [Family; 9] = [
    family(
        "us-checking",
        Format::UsChecking,
        Country::Us,
        "checking",
        "csv",
    ),
    family("us-card", Format::UsCard, Country::Us, "card", "csv"),
    family(
        "fr-checking",
        Format::FrChecking,
        Country::Fr,
        "checking",
        "csv",
    ),
    family(
        "fr-savings",
        Format::FrSavings,
        Country::Fr,
        "savings",
        "csv",
    ),
    family(
        "fr-ofx-bank",
        Format::FrOfxBank,
        Country::Fr,
        "checking",
        "ofx",
    ),
    family("fr-ofx-card", Format::FrOfxCard, Country::Fr, "card", "ofx"),
    family(
        "us-ofx2-bank",
        Format::UsOfx2Bank,
        Country::Us,
        "savings",
        "ofx",
    ),
    family("us-qfx-card", Format::UsQfxCard, Country::Us, "card", "qfx"),
    family("us-qif", Format::UsQif, Country::Us, "checking", "qif"),
];

const fn family(
    key: &'static str,
    format: Format,
    country: Country,
    kind: &'static str,
    extension: &'static str,
) -> Family {
    Family {
        key,
        format,
        country,
        kind,
        extension,
    }
}

/// The days one file covers.
#[derive(Clone, Copy)]
struct Period {
    number: u8,
    first: Date,
    last: Date,
}

fn periods() -> [Period; 2] {
    [
        Period {
            number: 1,
            first: day(9, 1),
            last: day(9, 30),
        },
        Period {
            number: 2,
            first: day(9, 21),
            last: day(10, 20),
        },
    ]
}

/// A day of 2026.
pub(crate) fn day(month: u8, d: u8) -> Date {
    let month = Month::try_from(month).expect("a month from 1 to 12");
    Date::from_calendar_date(2026, month, d).expect("a day of 2026")
}

/// `2026-09-03`.
pub(crate) fn iso(date: Date) -> String {
    format!(
        "{}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// `20260903`.
fn compact(date: Date) -> String {
    format!(
        "{}{:02}{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// `09/03/2026`.
fn mdy(date: Date) -> String {
    format!(
        "{:02}/{:02}/{}",
        u8::from(date.month()),
        date.day(),
        date.year()
    )
}

/// `03/09/2026`.
fn dmy(date: Date) -> String {
    format!(
        "{:02}/{:02}/{}",
        date.day(),
        u8::from(date.month()),
        date.year()
    )
}

/// `03/09`, as a French card line writes the day of the purchase.
fn dm(date: Date) -> String {
    format!("{:02}/{:02}", date.day(), u8::from(date.month()))
}

const LAST_DAY: (u8, u8) = (10, 20);
const LAST_PURCHASE_DAY: (u8, u8) = (10, 19);
const TWIN_DAY: (u8, u8) = (9, 24);
const INCOME_DAY: (u8, u8) = (9, 26);
const WEEKLY_DAYS: [(u8, u8); 2] = [(9, 28), (10, 2)];
const CANARY_DAYS: [(u8, u8); 3] = [(9, 5), (9, 23), (10, 7)];
/// The French families' row of this day is bought at the merchant whose name begins `Épicerie`.
const EPICERIE_DAY: (u8, u8) = (9, 3);
const TRANSFER_DAY: (u8, u8) = (9, 10);
const TRANSFER_IN_DAY: (u8, u8) = (9, 11);
const WIRE_DAY: (u8, u8) = (9, 15);
const WIRE_IN_DAY: (u8, u8) = (9, 17);
const SETTLEMENT_DAY: (u8, u8) = (9, 30);
/// The settlement covers the card rows dated up to this day.
const SETTLED_UP_TO: (u8, u8) = (9, 25);
/// From this day on the card's rows wait for the next settlement.
const NEXT_CYCLE_FROM: (u8, u8) = (9, 26);

const INCOME_MINOR: i64 = 240_000;
const TRANSFER_MINOR: i64 = 50_000;
const WIRE_OUT_MINOR: i64 = 108_500;
const WIRE_IN_MINOR: i64 = 100_000;
/// The opening balance of a bank account; a card opens at zero.
const OPENING_BANK_MINOR: i64 = 1_000_000;

const US_INCOME: &str = "DIRECT DEPOSIT PAYROLL";
const FR_INCOME: &str = "VIREMENT SALAIRE";
const SETTLEMENT_TEXT: &str = "PRELEVEMENT CARTE DEBIT DIFFERE";

fn on(date: Date, (month, d): (u8, u8)) -> bool {
    date == day(month, d)
}

/// What a row is, which decides its wording in each layout.
#[derive(Clone, PartialEq, Eq, Debug)]
enum What {
    /// A purchase at a merchant from the country's name table.
    Purchase(&'static str),
    /// The monthly income.
    Income,
    /// A row with fixed wording: a transfer, a wire, a card settlement.
    Fixed(&'static str),
}

/// One row of a family's scenario.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Row {
    /// The posted date.
    date: Date,
    /// Signed, in the smallest unit: money out is negative.
    minor: i64,
    what: What,
    /// Eight digits drawn for this row: a terminal reference, a check number.
    reference: String,
    canary: Option<String>,
    /// `INV<yyyymmdd><nnn>`: the OFX `FITID` and the savings `Référence`, unique in a family.
    id: String,
}

impl Row {
    /// The day the purchase was made: the day before it posted. Other rows have none of
    /// their own, and give the posted date.
    fn transaction_date(&self) -> Date {
        match self.what {
            What::Purchase(_) => self.date.previous_day().expect("2026 has a day before"),
            _ => self.date,
        }
    }
}

/// One family's account and every row dated 2026-09-01 to 2026-10-20, in date order.
struct Scenario {
    bank: &'static str,
    person: &'static str,
    /// The account number its files carry (an IBAN, a US account number or a card number).
    number: Option<String>,
    /// The ending of the card used in purchase wordings.
    card: String,
    rows: Vec<Row>,
}

impl Scenario {
    fn rows_in(&self, period: Period) -> impl Iterator<Item = &Row> {
        self.rows
            .iter()
            .filter(move |r| r.date >= period.first && r.date <= period.last)
    }

    /// The opening balance plus every row dated up to `last`.
    fn balance_on(&self, last: Date, opening: i64) -> i64 {
        opening
            + self
                .rows
                .iter()
                .filter(|r| r.date <= last)
                .map(|r| r.minor)
                .sum::<i64>()
    }

    fn last4(&self) -> Option<&str> {
        self.number.as_deref().map(|n| &n[n.len() - 4..])
    }
}

/// A merchant's name as the bank files write it: upper case, without full stops.
fn upper(merchant: &str) -> String {
    merchant.replace('.', "").to_uppercase()
}

/// `text`, then a space and the row's marker when it has one.
fn with_canary(text: String, row: &Row) -> String {
    match &row.canary {
        Some(marker) => format!("{text} {marker}"),
        None => text,
    }
}

/// `1234` as `1,234` (or with another grouping mark).
fn grouped(units: i64, mark: &str) -> String {
    let digits = units.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(mark);
        }
        out.push(c);
    }
    out
}

fn sign(minor: i64) -> &'static str {
    if minor < 0 { "-" } else { "" }
}

/// `-1,085.00`.
fn us_amount(minor: i64) -> String {
    let abs = minor.abs();
    format!(
        "{}{}.{:02}",
        sign(minor),
        grouped(abs / 100, ","),
        abs % 100
    )
}

/// `-1 085,00`, grouped with `mark`.
fn fr_amount(minor: i64, mark: char) -> String {
    let abs = minor.abs();
    format!(
        "{}{},{:02}",
        sign(minor),
        grouped(abs / 100, &mark.to_string()),
        abs % 100
    )
}

/// `-1085.00`, as OFX writes an amount.
fn plain_amount(minor: i64) -> String {
    let abs = minor.abs();
    format!("{}{}.{:02}", sign(minor), abs / 100, abs % 100)
}

/// Windows-1252, written by hand: ASCII and U+00A0 to U+00FF map to the same byte, `€` to
/// 0x80. Every name table and wording here fits; any other character is a bug in the
/// generator, not in a file.
fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '\u{0}'..='\u{7F}' | '\u{A0}'..='\u{FF}' => c as u32 as u8,
            '€' => 0x80,
            _ => panic!(
                "U+{:04X} is not in the generator's Windows-1252 table",
                c as u32
            ),
        })
        .collect()
}

/// A purchase amount not taken yet and not in `avoid`, from 1.00 to `max_minor`, negative.
fn draw_amount(
    rng: &mut SplitMix64,
    max_minor: i64,
    taken: &mut BTreeSet<i64>,
    avoid: &BTreeSet<i64>,
) -> i64 {
    loop {
        let minor = -(100 + rng.below((max_minor - 99) as u64) as i64);
        if !taken.contains(&minor) && !avoid.contains(&minor) {
            taken.insert(minor);
            return minor;
        }
    }
}

/// The card's running total after each of its rows dated from `from` on.
fn running_totals(card_rows: &[Row], from: Date) -> BTreeSet<i64> {
    let mut total = 0;
    card_rows
        .iter()
        .filter(|r| r.date >= from)
        .map(|r| {
            total += r.minor;
            total
        })
        .collect()
}

/// The family's scenario. `card_rows` is the deferred-debit card's scenario, which the
/// French current account settles; every other family takes `None`.
fn draw(family: &Family, card_rows: Option<&[Row]>) -> Scenario {
    let mut rng = stream(&format!("bank/{}", family.key));
    let bank = *rng.pick(banks(family.country));
    let person = *rng.pick(people(family.country));
    let card = card_ending(&mut rng);
    let number = match family.format {
        Format::FrChecking | Format::FrOfxBank => Some(fr_iban(&mut rng)),
        Format::UsOfx2Bank => Some(us_account_number(&mut rng)),
        Format::FrOfxCard | Format::UsQfxCard => Some(format!("000000000000{card}")),
        _ => None,
    };
    let max_minor = if family.format == Format::FrOfxCard {
        4_999
    } else {
        19_999
    };
    let on_day = |(m, d): (u8, u8)| day(m, d);
    let mut fixed: Vec<(Date, i64, &'static str)> = match family.format {
        Format::UsChecking => vec![
            (on_day(TRANSFER_DAY), -TRANSFER_MINOR, "TRANSFER TO SAVINGS"),
            (on_day(WIRE_DAY), -WIRE_OUT_MINOR, "WIRE TO FR"),
        ],
        Format::UsOfx2Bank => vec![(
            on_day(TRANSFER_IN_DAY),
            TRANSFER_MINOR,
            "TRANSFER FROM CHECKING",
        )],
        Format::FrChecking => vec![(on_day(WIRE_IN_DAY), WIRE_IN_MINOR, "VIREMENT RECU")],
        _ => Vec::new(),
    };
    let mut taken: BTreeSet<i64> = fixed.iter().map(|f| f.1).collect();
    let mut avoid = BTreeSet::new();
    if let Some(card_rows) = card_rows {
        let settlement: i64 = card_rows
            .iter()
            .filter(|r| r.date <= on_day(SETTLED_UP_TO))
            .map(|r| r.minor)
            .sum();
        fixed.push((on_day(SETTLEMENT_DAY), settlement, SETTLEMENT_TEXT));
        taken.insert(settlement);
        avoid.extend(running_totals(card_rows, day(9, 1)));
        avoid.extend(running_totals(card_rows, on_day(NEXT_CYCLE_FROM)));
    }
    let epicerie = *merchants(Country::Fr)
        .iter()
        .find(|m| m.starts_with("Épicerie"))
        .expect("the French merchant table has an épicerie");

    let mut rows = Vec::new();
    let mut weekly: Option<(&'static str, i64)> = None;
    let mut date = day(9, 1);
    while date <= on_day(LAST_DAY) {
        let mut today: Vec<Row> = Vec::new();
        let row = |what: What, minor: i64, marker: Option<String>, rng: &mut SplitMix64| Row {
            date,
            minor,
            what,
            reference: rng.digits(8),
            canary: marker,
            id: String::new(),
        };
        if date.day() % 2 == 1 && date <= on_day(LAST_PURCHASE_DAY) {
            let merchant = if family.is_french() && on(date, EPICERIE_DAY) {
                epicerie
            } else {
                *rng.pick(merchants(family.country))
            };
            let minor = draw_amount(&mut rng, max_minor, &mut taken, &avoid);
            let marker = CANARY_DAYS
                .iter()
                .any(|d| on(date, *d))
                .then(|| canary(&mut rng));
            today.push(row(What::Purchase(merchant), minor, marker, &mut rng));
        }
        if on(date, TWIN_DAY) {
            let merchant = *rng.pick(merchants(family.country));
            let minor = draw_amount(&mut rng, max_minor, &mut taken, &avoid);
            let twin = row(What::Purchase(merchant), minor, None, &mut rng);
            today.push(twin.clone());
            today.push(twin);
        }
        if WEEKLY_DAYS.iter().any(|d| on(date, *d)) {
            let (merchant, minor) = match weekly {
                Some(drawn) => drawn,
                None => {
                    let merchant = *rng.pick(merchants(family.country));
                    let minor = draw_amount(&mut rng, max_minor, &mut taken, &avoid);
                    weekly = Some((merchant, minor));
                    (merchant, minor)
                }
            };
            today.push(row(What::Purchase(merchant), minor, None, &mut rng));
        }
        if on(date, INCOME_DAY) && !family.is_card() {
            today.push(row(What::Income, INCOME_MINOR, None, &mut rng));
        }
        for (_, minor, text) in fixed.iter().filter(|f| f.0 == date) {
            today.push(row(What::Fixed(text), *minor, None, &mut rng));
        }
        for (i, r) in today.iter_mut().enumerate() {
            r.id = format!("INV{}{:03}", compact(date), i + 1);
        }
        rows.extend(today);
        date = date.next_day().expect("2026 has a day after");
    }
    Scenario {
        bank,
        person,
        number,
        card,
        rows,
    }
}

/// Every family's scenario, in `FAMILIES` order.
fn scenarios() -> Vec<Scenario> {
    let card = FAMILIES
        .iter()
        .find(|f| f.format == Format::FrOfxCard)
        .expect("the deferred-debit card family");
    let card_rows = draw(card, None).rows;
    FAMILIES
        .iter()
        .map(|f| {
            let settles = (f.format == Format::FrChecking).then_some(card_rows.as_slice());
            draw(f, settles)
        })
        .collect()
}

/// One file of a family.
fn write(family: &Family, scenario: &Scenario, period: Period) -> Vec<u8> {
    match family.format {
        Format::UsChecking => csv::us_checking_bytes(&csv::us_checking(scenario, period)),
        Format::UsCard => csv::us_card(scenario, period),
        Format::FrChecking => csv::fr_checking_bytes(&csv::fr_checking(scenario, period)),
        Format::FrSavings => csv::fr_savings_bytes(&csv::fr_savings(scenario, period)),
        Format::FrOfxBank | Format::FrOfxCard | Format::UsOfx2Bank | Format::UsQfxCard => {
            ofx::bytes(family, scenario, period)
        }
        Format::UsQif => qif::bytes(&qif::records(scenario, period)),
    }
}

/// `bank/expected.json`, hand-formatted: one entry per family (key, type, currency, country,
/// last four characters of the account number its files carry, the account that settles it,
/// its two files, the rows in each, the rows of both together, the day of its twins), the two
/// transfers and the card settlement.
fn expected_json(scenarios: &[Scenario]) -> String {
    let mut out = String::from("{\"accounts\": [");
    for (i, (family, scenario)) in FAMILIES.iter().zip(scenarios).enumerate() {
        if i > 0 {
            out.push_str(",\n              ");
        }
        let (currency, country) = if family.is_french() {
            ("EUR", "FR")
        } else {
            ("USD", "US")
        };
        let last4 = scenario
            .last4()
            .map_or_else(|| "null".to_string(), |l| format!("\"{l}\""));
        let settled_by = if family.format == Format::FrOfxCard {
            "\"fr-checking\""
        } else {
            "null"
        };
        let [one, two] = periods();
        let name = |p: Period| format!("\"{}-{}.{}\"", family.key, p.number, family.extension);
        let (tm, td) = TWIN_DAY;
        out.push_str(&format!(
            "{{\"key\": \"{}\", \"type\": \"{}\", \"currency\": \"{currency}\", \"country\": \"{country}\", \"last4\": {last4}, \"settled_by\": {settled_by},\n               \"files\": [{}, {}], \"rows\": [{}, {}], \"distinct\": {}, \"twin_date\": \"{}\"}}",
            family.key,
            family.kind,
            name(one),
            name(two),
            scenario.rows_in(one).count(),
            scenario.rows_in(two).count(),
            scenario.rows.len(),
            iso(day(tm, td)),
        ));
    }
    let date = |(m, d): (u8, u8)| iso(day(m, d));
    out.push_str(&format!(
        "],\n \"transfers\": [{{\"out\": \"us-checking\", \"in\": \"us-ofx2-bank\", \"date_out\": \"{}\"}}, {{\"out\": \"us-checking\", \"in\": \"fr-checking\", \"date_out\": \"{}\"}}],\n \"settlement\": {{\"main\": \"fr-checking\", \"card\": \"fr-ofx-card\", \"date\": \"{}\"}}}}\n",
        date(TRANSFER_DAY),
        date(WIRE_DAY),
        date(SETTLEMENT_DAY),
    ));
    out
}

/// Every bank file: two per family, the broken set and `expected.json`, as (path below
/// `fixtures/`, bytes), sorted by path.
pub fn bank_files() -> Vec<(String, Vec<u8>)> {
    let scenarios = scenarios();
    let mut files = Vec::new();
    for (family, scenario) in FAMILIES.iter().zip(&scenarios) {
        for period in periods() {
            files.push((
                format!("bank/{}-{}.{}", family.key, period.number, family.extension),
                write(family, scenario, period),
            ));
        }
    }
    let of = |format: Format| {
        let i = FAMILIES
            .iter()
            .position(|f| f.format == format)
            .expect("every format has a family");
        (&FAMILIES[i], &scenarios[i])
    };
    let [first, _] = periods();
    files.extend(broken::files(&broken::Good {
        us_checking: csv::us_checking(of(Format::UsChecking).1, first),
        fr_checking: csv::fr_checking(of(Format::FrChecking).1, first),
        fr_savings: csv::fr_savings(of(Format::FrSavings).1, first),
        fr_ofx_bank: {
            let (family, scenario) = of(Format::FrOfxBank);
            ofx::text(family, scenario, first)
        },
        us_qif: qif::records(of(Format::UsQif).1, first),
    }));
    files.push((
        "bank/expected.json".to_string(),
        expected_json(&scenarios).into_bytes(),
    ));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rates::rate_file;

    fn file(name: &str) -> Vec<u8> {
        bank_files()
            .into_iter()
            .find(|(path, _)| path == name)
            .unwrap()
            .1
    }

    #[test]
    fn same_bytes_every_run_and_every_family_has_two_files_with_markers() {
        assert_eq!(bank_files(), bank_files());
        assert_eq!(rate_file(), rate_file());
        let names: Vec<String> = bank_files().into_iter().map(|(path, _)| path).collect();
        for family in [
            "us-checking",
            "us-card",
            "fr-checking",
            "fr-savings",
            "fr-ofx-bank",
            "fr-ofx-card",
            "us-ofx2-bank",
            "us-qfx-card",
            "us-qif",
        ] {
            assert_eq!(
                names
                    .iter()
                    .filter(|n| n.starts_with(&format!("bank/{family}-")))
                    .count(),
                2
            );
        }
        assert!(names.contains(&"bank/expected.json".to_string()));
        assert_eq!(
            names
                .iter()
                .filter(|n| n.starts_with("bank/broken/"))
                .count(),
            18
        );
        for (path, bytes) in bank_files() {
            if !path.ends_with(".json") && !path.contains("too-deep") {
                assert!(bytes.windows(7).any(|w| w == b"CANARY-"), "{path}");
            }
        }
    }

    #[test]
    fn encodings_are_as_stated() {
        let fr = file("bank/fr-checking-1.csv");
        assert!(std::str::from_utf8(&fr).is_err());
        assert!(fr.contains(&0xE9));
        assert!(fr.windows(2).any(|w| w == b"\r\n")); // Windows-1252 e-acute, CRLF
        assert!(file("bank/fr-savings-1.csv").starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(file("bank/fr-ofx-bank-1.ofx").starts_with(b"OFXHEADER:100"));
        assert!(file("bank/us-ofx2-bank-1.ofx").starts_with(b"<?xml"));
        assert!(file("bank/us-qif-1.qif").starts_with(b"!Type:Bank"));
    }

    // Added beside the plan's tests: the scenario's own promises, which later tasks count on.

    #[test]
    fn windows_1252_maps_the_upper_half_and_the_euro() {
        assert_eq!(
            windows_1252("aé É€\u{A0}"),
            [b'a', 0xE9, b' ', 0xC9, 0x80, 0xA0]
        );
        assert_eq!(us_amount(-108_500), "-1,085.00");
        assert_eq!(fr_amount(240_000, '\u{202F}'), "2\u{202F}400,00");
        assert_eq!(plain_amount(-450), "-4.50");
        assert_eq!(day(9, 1).weekday(), time::Weekday::Tuesday);
    }

    #[test]
    fn missing_footer_file_is_the_good_file_without_its_footer() {
        let good = file("bank/fr-checking-1.csv");
        let footer = b"Total des op\xE9rations : ";
        let start = good
            .windows(footer.len())
            .position(|w| w == footer)
            .unwrap();
        // The footer is the last line; the line before it, the last row, keeps its line ending.
        assert!(good[..start].ends_with(b"\r\n"));
        assert_eq!(good[start..].iter().filter(|&&b| b == b'\n').count(), 1);
        assert_eq!(file("bank/broken/csv-missing-footer.csv"), good[..start]);
    }

    #[test]
    fn every_family_keeps_the_scenario_rules() {
        let scenarios = scenarios();
        for (family, scenario) in FAMILIES.iter().zip(&scenarios) {
            let key = family.key;
            let rows = &scenario.rows;
            let ids: BTreeSet<&str> = rows.iter().map(|r| r.id.as_str()).collect();
            assert_eq!(ids.len(), rows.len(), "{key}");
            for row in rows {
                let others: Vec<&Row> = rows
                    .iter()
                    .filter(|r| r.minor == row.minor && r.id != row.id)
                    .collect();
                let shared_by_design =
                    on(row.date, TWIN_DAY) || WEEKLY_DAYS.iter().any(|d| on(row.date, *d));
                assert!(others.is_empty() || shared_by_design, "{key} {}", row.id);
            }
            let twins: Vec<&Row> = rows.iter().filter(|r| on(r.date, TWIN_DAY)).collect();
            assert_eq!(twins.len(), 2, "{key}");
            assert_eq!(
                (&twins[0].what, twins[0].minor, &twins[0].reference),
                (&twins[1].what, twins[1].minor, &twins[1].reference)
            );
            let weekly: Vec<&Row> = rows
                .iter()
                .filter(|r| WEEKLY_DAYS.iter().any(|d| on(r.date, *d)))
                .collect();
            assert_eq!(weekly.len(), 2, "{key}");
            assert_eq!(
                (&weekly[0].what, weekly[0].minor),
                (&weekly[1].what, weekly[1].minor)
            );
            let marked: Vec<Date> = rows
                .iter()
                .filter(|r| r.canary.is_some())
                .map(|r| r.date)
                .collect();
            assert_eq!(marked, CANARY_DAYS.map(|(m, d)| day(m, d)), "{key}");
            if family.is_french() {
                let first = rows.iter().find(|r| on(r.date, EPICERIE_DAY)).unwrap();
                assert!(matches!(first.what, What::Purchase(m) if m.starts_with("Épicerie")));
            }
            let income = rows.iter().filter(|r| r.what == What::Income).count();
            assert_eq!(income, usize::from(!family.is_card()), "{key}");
        }
        let at =
            |format: Format| &scenarios[FAMILIES.iter().position(|f| f.format == format).unwrap()];
        let (card, main) = (at(Format::FrOfxCard), at(Format::FrChecking));
        let owed: i64 = card
            .rows
            .iter()
            .filter(|r| r.date <= day(9, 25))
            .map(|r| r.minor)
            .sum();
        let settlement: Vec<&Row> = main
            .rows
            .iter()
            .filter(|r| r.what == What::Fixed(SETTLEMENT_TEXT))
            .collect();
        assert_eq!(settlement.len(), 1);
        assert_eq!(
            (settlement[0].date, settlement[0].minor),
            (day(9, 30), owed)
        );
        let mut totals = running_totals(&card.rows, day(9, 1));
        totals.extend(running_totals(&card.rows, day(9, 26)));
        for row in main.rows.iter().filter(|r| r.minor < 0 && r.minor != owed) {
            assert!(!totals.contains(&row.minor), "{}", row.id);
        }
        assert_ne!(at(Format::FrOfxBank).last4(), card.last4());
    }

    #[test]
    fn expected_rows_are_the_rows_each_file_holds() {
        let files = bank_files();
        let text = |name: &str| {
            let bytes = &files.iter().find(|(path, _)| path == name).unwrap().1;
            bytes.iter().map(|b| char::from(*b)).collect::<String>()
        };
        let scenarios = scenarios();
        for (family, scenario) in FAMILIES.iter().zip(&scenarios) {
            for period in periods() {
                let name = format!("bank/{}-{}.{}", family.key, period.number, family.extension);
                let content = text(&name);
                let held = match family.extension {
                    "csv" => content
                        .lines()
                        .filter(|l| {
                            l.len() > 10 && l.as_bytes()[2] == b'/' && l.as_bytes()[5] == b'/'
                        })
                        .count(),
                    "qif" => content.lines().filter(|l| *l == "^").count(),
                    _ => content.matches("<STMTTRN>").count(),
                };
                assert_eq!(held, scenario.rows_in(period).count(), "{name}");
            }
        }
        let json = text("bank/expected.json");
        assert!(json.contains("\"rows\": [21, 20], \"distinct\": 32"));
        assert!(json.ends_with("\"date\": \"2026-09-30\"}}\n"));
    }
}
