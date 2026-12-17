//! `rates/ecb-history-invented.csv`: an invented history of the central bank's euro reference
//! rates, in the layout this project assumes for the real file (stage 2 plan, task 2.11a, where
//! the layout is still to be confirmed): `Date` and one column per currency, each line ending
//! with a comma, newest day first, weekdays only.

use time::Weekday;

use crate::bank::{day, iso};
use crate::rng::stream;

const PATH: &str = "rates/ecb-history-invented.csv";
/// The one fixed rate: the day of the invented wire from the US account to the French one.
const WIRE_DAY: (u8, u8) = (9, 15);
const WIRE_DAY_USD: &str = "1.0850";
/// A day the file has no US dollar rate.
const GAP_DAY: (u8, u8) = (9, 22);

/// The file's path below `fixtures/` and its bytes: one line per weekday from 2026-10-20 back to
/// 2026-09-01. US dollars per euro lie from 1.0700 to 1.1000, exactly 1.0850 on 2026-09-15 and
/// `N/A` on 2026-09-22.
pub fn rate_file() -> (String, Vec<u8>) {
    let mut rng = stream(PATH);
    let mut out = String::from("Date,USD,JPY,GBP,\n");
    let first = day(9, 1);
    let mut date = day(10, 20);
    while date >= first {
        if !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
            let usd = if date == day(WIRE_DAY.0, WIRE_DAY.1) {
                WIRE_DAY_USD.to_string()
            } else if date == day(GAP_DAY.0, GAP_DAY.1) {
                "N/A".to_string()
            } else {
                let e4 = 10_700 + rng.below(301);
                format!("{}.{:04}", e4 / 10_000, e4 % 10_000)
            };
            let jpy = 15_500 + rng.below(1_001);
            let gbp = 8_300 + rng.below(201);
            out.push_str(&format!(
                "{},{usd},{}.{:02},0.{gbp:04},\n",
                iso(date),
                jpy / 100,
                jpy % 100
            ));
        }
        date = date.previous_day().expect("2026 has a day before");
    }
    (PATH.to_string(), out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Added beside the plan's tests: task 2.11a counts on these lines.
    #[test]
    fn one_line_per_weekday_newest_first_with_the_fixed_day_and_the_gap() {
        let (path, bytes) = rate_file();
        assert_eq!(path, "rates/ecb-history-invented.csv");
        let text = String::from_utf8(bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Date,USD,JPY,GBP,");
        assert_eq!(lines.len(), 37); // 36 weekdays from 2026-09-01 to 2026-10-20
        assert!(lines[1].starts_with("2026-10-20,") && lines[36].starts_with("2026-09-01,"));
        assert!(lines.iter().any(|l| l.starts_with("2026-09-22,N/A,")));
        assert!(lines.iter().any(|l| l.starts_with("2026-09-15,1.0850,")));
        for line in &lines[1..] {
            let usd = line.split(',').nth(1).unwrap();
            assert!(
                usd == "N/A" || ("1.0700"..="1.1000").contains(&usd),
                "{line}"
            );
            assert!(line.ends_with(','));
        }
    }
}
