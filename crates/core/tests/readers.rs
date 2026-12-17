//! The file readers (docs/plans/stage-2-ledger-import.md, tasks 2.4 to 2.6), on the invented
//! bank files under `fixtures/bank/`.

mod support;
use support::*;

use croesus_core::error::Result;
use croesus_core::import::csv::{CsvOutcome, read_csv};
use croesus_core::import::headings::Role;
use croesus_core::import::ofx::read_ofx;
use croesus_core::import::profile::built_in;
use croesus_core::import::qif::{DateOrder, QifOutcome, read_qif};
use croesus_core::import::{ParsedRow, ReadFile, RowReading};
use croesus_core::money::Currency;

fn read(file: &str, currency: Currency) -> Result<CsvOutcome> {
    read_csv(&fixture(file), &built_in(), currency)
}

fn rows(file: &str, currency: Currency) -> ReadFile {
    match read(file, currency).unwrap() {
        CsvOutcome::Read(r) => r,
        CsvOutcome::NeedsMapping(_) => panic!("no profile matched {file}"),
    }
}

fn parsed(r: &ReadFile) -> Vec<&ParsedRow> {
    r.rows
        .iter()
        .filter_map(|row| match row {
            RowReading::Parsed(p) => Some(p),
            _ => None,
        })
        .collect()
}

#[test]
fn four_invented_layouts_read_every_row_with_the_profiles_signs() {
    for (file, profile, currency) in [
        ("bank/us-checking-1.csv", "inv-us-checking", Currency::Usd),
        ("bank/us-card-1.csv", "inv-us-card", Currency::Usd),
        ("bank/fr-checking-1.csv", "inv-fr-checking", Currency::Eur),
        ("bank/fr-savings-1.csv", "inv-fr-savings", Currency::Eur),
    ] {
        let r = rows(file, currency);
        assert_eq!(r.profile_id, profile);
        assert_eq!(r.raw.len(), r.rows.len());
        assert_eq!(
            parsed(&r).len(),
            expected_rows(file.trim_start_matches("bank/"))
        );
    }
    let fr = rows("bank/fr-checking-1.csv", Currency::Eur);
    // Crédit column.
    assert!(
        parsed(&fr)
            .iter()
            .any(|p| p.posted_date == ymd(2026, 9, 17) && p.amount_minor == 100000)
    );
    // Débit column.
    assert!(
        parsed(&fr)
            .iter()
            .filter(|p| p.posted_date == ymd(2026, 9, 3))
            .all(|p| p.amount_minor < 0)
    );
    // Inverted column.
    assert!(
        parsed(&rows("bank/us-card-1.csv", Currency::Usd))
            .iter()
            .filter(|p| p.posted_date == ymd(2026, 9, 24))
            .all(|p| p.amount_minor < 0)
    );
    // "-1,085.00" in quotes.
    assert!(
        parsed(&rows("bank/us-checking-1.csv", Currency::Usd))
            .iter()
            .any(|p| p.posted_date == ymd(2026, 9, 15) && p.amount_minor == -108500)
    );
}

#[test]
fn byte_order_mark_is_skipped() {
    let r = rows("bank/fr-savings-1.csv", Currency::Eur);
    assert_eq!(r.raw[0].fields[0].0, "Date");
    assert!(r.stable_ids);
    assert!(parsed(&r).iter().all(|p| p.source_id.is_some()));
    assert!(parsed(&r).iter().any(|p| p.amount_minor == 240000));
}

#[test]
fn utf8_file_for_a_1252_profile_gets_a_mapping_proposal() {
    assert!(matches!(
        read("bank/broken/csv-utf8-not-1252.csv", Currency::Eur).unwrap(),
        CsvOutcome::NeedsMapping(_)
    ));
}

#[test]
fn reordered_columns_get_a_mapping_proposal_with_roles() {
    let CsvOutcome::NeedsMapping(p) =
        read("bank/broken/csv-columns-reordered.csv", Currency::Usd).unwrap()
    else {
        panic!()
    };
    assert_eq!((p.heading_row, p.separator), (Some(1), Some(',')));
    assert_eq!(
        p.columns.iter().map(|c| c.role).collect::<Vec<_>>(),
        [Role::Date, Role::Amount, Role::Description, Role::Balance]
    );
    assert!(p.columns.iter().all(|c| c.evidence == "heading"));
}

#[test]
fn headingless_file_gets_a_proposal_from_shapes() {
    let CsvOutcome::NeedsMapping(p) = read("bank/broken/csv-unknown.csv", Currency::Usd).unwrap()
    else {
        panic!()
    };
    assert_eq!((p.heading_row, p.separator), (None, Some('\t')));
    assert_eq!(
        p.columns.iter().map(|c| c.role).collect::<Vec<_>>(),
        [Role::Date, Role::Description, Role::Amount]
    );
    assert!(
        p.columns
            .iter()
            .all(|c| c.evidence == "shape" && c.heading.is_none())
    );
}

#[test]
fn extra_preamble_lines_still_find_the_heading() {
    assert_eq!(
        parsed(&rows("bank/broken/csv-extra-preamble.csv", Currency::Eur)).len(),
        expected_rows("fr-checking-1.csv")
    );
}

#[test]
fn extra_footer_line_fails_the_whole_file() {
    let err = read("bank/broken/csv-extra-footer.csv", Currency::Eur)
        .err()
        .unwrap();
    assert_eq!(err.code(), "import.csv.column_count");
    let failure = err.import_failure().unwrap();
    assert_eq!(
        (failure.stage, failure.profile_id.as_deref()),
        ("csv.rows", Some("inv-fr-checking"))
    );
    assert!(failure.row.is_some());
}

#[test]
fn missing_footer_line_fails_the_whole_file() {
    let err = read("bank/broken/csv-missing-footer.csv", Currency::Eur)
        .err()
        .unwrap();
    assert_eq!(err.code(), "import.csv.footer");
    let failure = err.import_failure().unwrap();
    assert_eq!(
        (failure.stage, failure.profile_id.as_deref()),
        ("csv.rows", Some("inv-fr-checking"))
    );
    // The last row, which the profile would have dropped as its footer: three preamble lines,
    // the heading, then the rows.
    let last = 4 + u32::try_from(expected_rows("fr-checking-1.csv")).unwrap();
    assert_eq!((failure.row, failure.fields.len()), (Some(last), 4));
}

#[test]
fn day_first_dates_under_a_month_first_profile_fail_the_whole_file() {
    assert_eq!(
        read("bank/broken/csv-day-first.csv", Currency::Usd)
            .err()
            .unwrap()
            .code(),
        "import.csv.date"
    );
}

#[test]
fn amount_in_another_currency_goes_to_review() {
    let r = rows("bank/broken/csv-other-currency.csv", Currency::Eur);
    assert_eq!(
        r.rows
            .iter()
            .filter(|row| matches!(
                row,
                RowReading::NeedsReview {
                    reason: "amount.other_currency",
                    ..
                }
            ))
            .count(),
        1
    );
    // A fixed currency is judged once, for the whole file.
    assert_eq!(
        read("bank/us-checking-1.csv", Currency::Eur)
            .err()
            .unwrap()
            .code(),
        "import.csv.currency"
    );
}

fn ofx(file: &str, currency: Currency) -> Result<ReadFile> {
    read_ofx(&fixture(file), currency)
}

fn dated(r: &ReadFile) -> Vec<(time::Date, i64)> {
    parsed(r)
        .iter()
        .map(|p| (p.posted_date, p.amount_minor))
        .collect()
}

#[test]
fn bank_and_card_statements_read_in_both_forms() {
    for (file, currency) in [
        ("bank/fr-ofx-bank-1.ofx", Currency::Eur),
        ("bank/fr-ofx-card-1.ofx", Currency::Eur),
        ("bank/us-ofx2-bank-1.ofx", Currency::Usd),
        ("bank/us-qfx-card-1.qfx", Currency::Usd),
    ] {
        let r = ofx(file, currency).unwrap();
        assert_eq!(r.profile_id, "ofx");
        assert!(r.stable_ids);
        assert!(r.closing_balance.is_some());
        assert_eq!(r.account_last4.as_ref().map(|s| s.len()), Some(4));
        assert_eq!(
            parsed(&r).len(),
            expected_rows(file.trim_start_matches("bank/"))
        );
        assert!(parsed(&r).iter().all(|p| p.source_id.is_some()));
    }
    // The charset comes from the header.
    assert!(
        parsed(&ofx("bank/fr-ofx-bank-1.ofx", Currency::Eur).unwrap())
            .iter()
            .any(|p| p.description.contains('É'))
    );
}

#[test]
fn broken_files_fail_or_degrade_as_stated() {
    let code = |file: &str| ofx(file, Currency::Eur).err().unwrap().code();
    let good = ofx("bank/fr-ofx-bank-1.ofx", Currency::Eur).unwrap();
    assert_eq!(
        code("bank/broken/ofx-truncated.ofx"),
        "import.ofx.truncated"
    );
    assert_eq!(code("bank/broken/ofx-too-deep.ofx"), "import.ofx.depth");
    assert_eq!(
        code("bank/broken/ofx-oversized-field.ofx"),
        "import.ofx.field_too_large"
    );
    assert_eq!(
        ofx("bank/fr-ofx-bank-1.ofx", Currency::Usd)
            .err()
            .unwrap()
            .code(),
        "import.ofx.currency"
    );
    let missing = ofx("bank/broken/ofx-missing-fitid.ofx", Currency::Eur).unwrap();
    assert!(!missing.stable_ids);
    assert_eq!(
        parsed(&missing)
            .iter()
            .filter(|p| p.source_id.is_none())
            .count(),
        1
    );
    let twice = ofx("bank/broken/ofx-duplicate-fitid.ofx", Currency::Eur).unwrap();
    assert!(!twice.stable_ids);
    // Every row is kept.
    assert_eq!(dated(&twice), dated(&good));
    assert_eq!(dated(&missing), dated(&good));
    for file in [
        "bank/broken/ofx-decimal-comma.ofx",
        "bank/broken/ofx-date-timezone.ofx",
    ] {
        assert_eq!(dated(&ofx(file, Currency::Eur).unwrap()), dated(&good));
    }
}

#[test]
fn bank_file_finds_its_own_date_order() {
    let QifOutcome::Read(r) = read_qif(&fixture("bank/us-qif-1.qif"), None).unwrap() else {
        panic!()
    };
    assert_eq!(r.profile_id, "qif");
    assert!(!r.stable_ids);
    assert_eq!(parsed(&r).len(), expected_rows("us-qif-1.qif"));
    assert!(parsed(&r).iter().any(|p| p.posted_date == ymd(2026, 9, 24)));
}

#[test]
fn ambiguous_dates_import_nothing_until_the_order_is_given() {
    let bytes = fixture("bank/broken/qif-ambiguous-dates.qif");
    assert!(matches!(
        read_qif(&bytes, None).unwrap(),
        QifOutcome::NeedsDateOrder
    ));
    let first = |order| match read_qif(&bytes, Some(order)).unwrap() {
        QifOutcome::Read(r) => parsed(&r)[0].posted_date,
        _ => panic!(),
    };
    assert_eq!(first(DateOrder::DayFirst), ymd(2026, 4, 3));
    assert_eq!(first(DateOrder::MonthFirst), ymd(2026, 3, 4));
}

#[test]
fn mixed_dates_and_other_types_fail() {
    assert_eq!(
        read_qif(&fixture("bank/broken/qif-mixed-dates.qif"), None)
            .err()
            .unwrap()
            .code(),
        "import.qif.dates"
    );
    assert_eq!(
        read_qif(&fixture("bank/broken/qif-investment.qif"), None)
            .err()
            .unwrap()
            .code(),
        "import.qif.type"
    );
    // A stated order that does not fit is refused, not bent.
    assert_eq!(
        read_qif(&fixture("bank/us-qif-1.qif"), Some(DateOrder::DayFirst))
            .err()
            .unwrap()
            .code(),
        "import.qif.dates"
    );
}
