//! The four invented CSV layouts. A layout is built as cells or lines first, so that the broken
//! set can change one thing and write the rest the same way.

use super::{
    FR_INCOME, OPENING_BANK_MINOR, Period, Row, Scenario, US_INCOME, What, dm, dmy, fr_amount, mdy,
    upper, us_amount, windows_1252, with_canary,
};

/// The wording of a US row: `POS DEBIT <MERCHANT> <reference>` on the checking account.
fn us_description(row: &Row, pos_debit: bool) -> String {
    let text = match row.what {
        What::Purchase(merchant) if pos_debit => {
            format!("POS DEBIT {} {}", upper(merchant), row.reference)
        }
        What::Purchase(merchant) => upper(merchant),
        What::Income => US_INCOME.to_string(),
        What::Fixed(text) => text.to_string(),
    };
    with_canary(text, row)
}

/// A cell as a comma-separated file writes it: in quotes when it holds a comma or a quote.
fn quoted(cell: &str) -> String {
    if cell.contains([',', '"']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_string()
    }
}

/// Lines joined by `eol`, each ending with it.
fn text(lines: &[String], eol: &str) -> String {
    lines.iter().map(|l| format!("{l}{eol}")).collect()
}

/// Cells joined into comma-separated lines.
pub(super) fn comma_lines(cells: &[Vec<String>]) -> Vec<String> {
    cells
        .iter()
        .map(|row| row.iter().map(|c| quoted(c)).collect::<Vec<_>>().join(","))
        .collect()
}

/// `us-checking`: `Date,Description,Amount,Balance`, dates month first, a signed amount and the
/// balance after the row, in UTF-8 with LF. The heading row, then one row per scenario row.
pub(super) fn us_checking(scenario: &Scenario, period: Period) -> Vec<Vec<String>> {
    let mut balance = scenario.balance_on(
        period.first.previous_day().expect("2026 has a day before"),
        OPENING_BANK_MINOR,
    );
    let mut cells = vec![
        ["Date", "Description", "Amount", "Balance"]
            .map(String::from)
            .to_vec(),
    ];
    for row in scenario.rows_in(period) {
        balance += row.minor;
        cells.push(vec![
            mdy(row.date),
            us_description(row, true),
            us_amount(row.minor),
            us_amount(balance),
        ]);
    }
    cells
}

pub(super) fn us_checking_bytes(cells: &[Vec<String>]) -> Vec<u8> {
    text(&comma_lines(cells), "\n").into_bytes()
}

/// `us-card`: `Transaction Date,Posted Date,Description,Amount`, purchases positive, in UTF-8
/// with LF.
pub(super) fn us_card(scenario: &Scenario, period: Period) -> Vec<u8> {
    let mut cells = vec![
        ["Transaction Date", "Posted Date", "Description", "Amount"]
            .map(String::from)
            .to_vec(),
    ];
    for row in scenario.rows_in(period) {
        cells.push(vec![
            mdy(row.transaction_date()),
            mdy(row.date),
            us_description(row, false),
            us_amount(-row.minor),
        ]);
    }
    text(&comma_lines(&cells), "\n").into_bytes()
}

/// Cells joined by `;`. No French wording holds a semicolon, so nothing is quoted.
fn semicolon_line(cells: &[String]) -> String {
    assert!(cells.iter().all(|c| !c.contains([';', '"'])));
    cells.join(";")
}

/// `fr-checking`: three preamble lines, `Date;Libellé;Débit;Crédit`, unsigned amounts in the
/// debit or the credit column, and a footer that counts the rows. Written in Windows-1252 with
/// CRLF (`fr_checking_bytes`).
pub(super) fn fr_checking(scenario: &Scenario, period: Period) -> Vec<String> {
    let number = scenario
        .number
        .as_deref()
        .expect("the French current account has an IBAN");
    let mut lines = vec![
        format!("{} - Relevé de compte", scenario.bank),
        format!("Titulaire : {}", scenario.person),
        format!(
            "Compte : {number} ; Période : {} - {}",
            dmy(period.first),
            dmy(period.last)
        ),
        "Date;Libellé;Débit;Crédit".to_string(),
    ];
    let mut count = 0;
    for row in scenario.rows_in(period) {
        let text = match row.what {
            What::Purchase(merchant) => format!(
                "CARTE X{} {} {}",
                scenario.card,
                dm(row.transaction_date()),
                upper(merchant)
            ),
            What::Income => FR_INCOME.to_string(),
            What::Fixed(text) => text.to_string(),
        };
        let amount = fr_amount(row.minor.abs(), ' ');
        let (debit, credit) = if row.minor < 0 {
            (amount, String::new())
        } else {
            (String::new(), amount)
        };
        lines.push(semicolon_line(&[
            dmy(row.date),
            with_canary(text, row),
            debit,
            credit,
        ]));
        count += 1;
    }
    lines.push(format!("Total des opérations : {count}"));
    lines
}

pub(super) fn fr_checking_bytes(lines: &[String]) -> Vec<u8> {
    windows_1252(&text(lines, "\r\n"))
}

/// `fr-savings`: `Date;Référence;Libellé;Montant;Devise`, a signed amount grouped with a narrow
/// no-break space and the currency of each row. The heading row, then one row per scenario
/// row; written in UTF-8 with a byte-order mark and LF (`fr_savings_bytes`).
pub(super) fn fr_savings(scenario: &Scenario, period: Period) -> Vec<Vec<String>> {
    let mut cells = vec![
        ["Date", "Référence", "Libellé", "Montant", "Devise"]
            .map(String::from)
            .to_vec(),
    ];
    for row in scenario.rows_in(period) {
        let text = match row.what {
            What::Purchase(merchant) => upper(merchant),
            What::Income => FR_INCOME.to_string(),
            What::Fixed(text) => text.to_string(),
        };
        cells.push(vec![
            dmy(row.date),
            row.id.clone(),
            with_canary(text, row),
            fr_amount(row.minor, '\u{202F}'),
            "EUR".to_string(),
        ]);
    }
    cells
}

pub(super) fn fr_savings_bytes(cells: &[Vec<String>]) -> Vec<u8> {
    let lines: Vec<String> = cells.iter().map(|c| semicolon_line(c)).collect();
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend(text(&lines, "\n").into_bytes());
    bytes
}

/// Lines joined by `eol`, each ending with it, in UTF-8: for the broken set.
pub(super) fn utf8(lines: &[String], eol: &str) -> Vec<u8> {
    text(lines, eol).into_bytes()
}
