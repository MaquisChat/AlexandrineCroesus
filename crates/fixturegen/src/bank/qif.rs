//! The invented QIF family: `!Type:Bank`, then one record per row, each line a field code and
//! its text, each record ending with `^`. UTF-8 (all of it ASCII) with LF.

use super::{Period, Scenario, US_INCOME, What, mdy, upper, us_amount, with_canary};
use crate::names::{Country, merchants};

/// A category for each merchant of the US table, in its order.
const CATEGORIES: [&str; 8] = [
    "Groceries",
    "Dining",
    "Transport",
    "Home",
    "Health",
    "Groceries",
    "Auto",
    "Books",
];

fn category(merchant: &str) -> &'static str {
    merchants(Country::Us)
        .iter()
        .position(|m| *m == merchant)
        .map_or("Other", |i| CATEGORIES[i])
}

/// One record per row of `period`, each the lines up to and including its `^`.
pub(super) fn records(scenario: &Scenario, period: Period) -> Vec<Vec<String>> {
    scenario
        .rows_in(period)
        .map(|row| {
            let mut lines = vec![
                format!("D{}", mdy(row.date)),
                format!("T{}", us_amount(row.minor)),
            ];
            match row.what {
                What::Purchase(merchant) => lines.extend([
                    format!("P{}", upper(merchant)),
                    format!("M{}", with_canary(format!("CARD {}", scenario.card), row)),
                    format!("N{}", &row.reference[..4]),
                    format!("L{}", category(merchant)),
                ]),
                What::Income => lines.extend([
                    format!("P{}", with_canary(US_INCOME.to_string(), row)),
                    "LSalary".to_string(),
                ]),
                What::Fixed(text) => lines.push(format!("P{}", with_canary(text.to_string(), row))),
            }
            lines.push("^".to_string());
            lines
        })
        .collect()
}

/// `type_line`, then every record.
pub(super) fn bytes_with_type(type_line: &str, records: &[Vec<String>]) -> Vec<u8> {
    let mut out = format!("{type_line}\n");
    for line in records.iter().flatten() {
        out.push_str(line);
        out.push('\n');
    }
    out.into_bytes()
}

pub(super) fn bytes(records: &[Vec<String>]) -> Vec<u8> {
    bytes_with_type("!Type:Bank", records)
}
