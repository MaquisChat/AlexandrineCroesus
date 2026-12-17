//! Dates and instants as text, and the closed list of date formats bank files use
//! (docs/plan.md section 5.5). The library of the same name is written `::time` here.
//!
//! Dates are read by hand, digit by digit, not with the library's format descriptions: the
//! library's `parsing` feature is on for RFC 3339 only (stage 1).

use crate::error::{Error, Result};

/// The date with this year, month (1 to 12) and day; `time.invalid_date` if there is none.
pub fn ymd(year: i32, month: u8, day: u8) -> Result<::time::Date> {
    let month = ::time::Month::try_from(month).map_err(|_| Error::InvalidDate)?;
    ::time::Date::from_calendar_date(year, month, day).map_err(|_| Error::InvalidDate)
}

/// A date as it is stored: `YYYY-MM-DD`, e.g. `"2026-04-03"`.
pub fn date_to_text(date: ::time::Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// A stored date: exactly `YYYY-MM-DD` in ASCII digits, and a real date;
/// anything else is `time.invalid_date`.
pub fn date_from_text(text: &str) -> Result<::time::Date> {
    let bytes = text.as_bytes();
    let shape_ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && [0, 1, 2, 3, 5, 6, 8, 9]
            .iter()
            .all(|&i| bytes[i].is_ascii_digit());
    if !shape_ok {
        return Err(Error::InvalidDate);
    }
    let year = digits(&text[0..4]).ok_or(Error::InvalidDate)?;
    let month = digits(&text[5..7]).ok_or(Error::InvalidDate)?;
    let day = digits(&text[8..10]).ok_or(Error::InvalidDate)?;
    ymd_from(year, month, day).ok_or(Error::InvalidDate)
}

/// Days from `from` to `to`: `to` minus `from`, negative when `to` is earlier.
pub fn days_between(from: ::time::Date, to: ::time::Date) -> i64 {
    i64::from(to.to_julian_day()) - i64::from(from.to_julian_day())
}

/// The present instant in UTC, as RFC 3339 text with exactly six fraction digits:
/// `"2026-12-11T09:30:00.123456Z"`, 27 characters. Fixed width, so it sorts as text.
pub fn now_utc_text() -> String {
    instant_text(::time::OffsetDateTime::now_utc())
}

/// Today's date in UTC.
pub fn today_utc() -> ::time::Date {
    ::time::OffsetDateTime::now_utc().date()
}

/// `at` in UTC in the form of `now_utc_text`.
fn instant_text(at: ::time::OffsetDateTime) -> String {
    let at = at.to_offset(::time::UtcOffset::UTC);
    format!(
        "{}T{:02}:{:02}:{:02}.{:06}Z",
        date_to_text(at.date()),
        at.hour(),
        at.minute(),
        at.second(),
        at.microsecond()
    )
}

/// The date formats a profile may name. There is no other, and none is ever guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateFormat {
    DmySlash,
    MdySlash,
    DmyDot,
    DmyDash,
    YmdDash,
    YmdSlash,
    YmdCompact,
    DmySlash2,
    MdySlash2,
}

/// Every format, in variant order.
const ALL_FORMATS: [DateFormat; 9] = [
    DateFormat::DmySlash,
    DateFormat::MdySlash,
    DateFormat::DmyDot,
    DateFormat::DmyDash,
    DateFormat::YmdDash,
    DateFormat::YmdSlash,
    DateFormat::YmdCompact,
    DateFormat::DmySlash2,
    DateFormat::MdySlash2,
];

/// Where the parts of a date stand.
#[derive(Clone, Copy)]
enum Order {
    DayMonthYear,
    MonthDayYear,
    YearMonthDay,
}

impl DateFormat {
    /// The format with this name, e.g. `"DD/MM/YYYY"`; `None` for any other text.
    pub fn from_name(name: &str) -> Option<DateFormat> {
        ALL_FORMATS.into_iter().find(|format| format.name() == name)
    }

    /// The name a profile writes: `DD/MM/YYYY`, `MM/DD/YYYY`, `DD.MM.YYYY`, `DD-MM-YYYY`,
    /// `YYYY-MM-DD`, `YYYY/MM/DD`, `YYYYMMDD`, `DD/MM/YY` or `MM/DD/YY`.
    pub fn name(self) -> &'static str {
        match self {
            DateFormat::DmySlash => "DD/MM/YYYY",
            DateFormat::MdySlash => "MM/DD/YYYY",
            DateFormat::DmyDot => "DD.MM.YYYY",
            DateFormat::DmyDash => "DD-MM-YYYY",
            DateFormat::YmdDash => "YYYY-MM-DD",
            DateFormat::YmdSlash => "YYYY/MM/DD",
            DateFormat::YmdCompact => "YYYYMMDD",
            DateFormat::DmySlash2 => "DD/MM/YY",
            DateFormat::MdySlash2 => "MM/DD/YY",
        }
    }

    /// The separator, the order of the parts and the number of year digits; `None` for
    /// `YYYYMMDD`, which has no separator.
    fn layout(self) -> Option<(char, Order, usize)> {
        match self {
            DateFormat::DmySlash => Some(('/', Order::DayMonthYear, 4)),
            DateFormat::MdySlash => Some(('/', Order::MonthDayYear, 4)),
            DateFormat::DmyDot => Some(('.', Order::DayMonthYear, 4)),
            DateFormat::DmyDash => Some(('-', Order::DayMonthYear, 4)),
            DateFormat::YmdDash => Some(('-', Order::YearMonthDay, 4)),
            DateFormat::YmdSlash => Some(('/', Order::YearMonthDay, 4)),
            DateFormat::YmdCompact => None,
            DateFormat::DmySlash2 => Some(('/', Order::DayMonthYear, 2)),
            DateFormat::MdySlash2 => Some(('/', Order::MonthDayYear, 2)),
        }
    }
}

/// Reads `text` in exactly the stated format, after trimming surrounding white space.
/// With a separator, day and month are one or two digits and the year exactly four (exactly
/// two for the `YY` names, meaning 2000 plus that number); `YYYYMMDD` is exactly eight
/// digits. Anything else, or a date that does not exist, is `None`.
pub fn parse_date(text: &str, format: DateFormat) -> Option<::time::Date> {
    let text = text.trim();
    let Some((separator, order, year_digits)) = format.layout() else {
        if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        return ymd_from(
            digits(&text[0..4])?,
            digits(&text[4..6])?,
            digits(&text[6..8])?,
        );
    };
    let mut parts = text.split(separator);
    let (first, second, third) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let (year, month, day) = match order {
        Order::DayMonthYear => (third, second, first),
        Order::MonthDayYear => (third, first, second),
        Order::YearMonthDay => (first, second, third),
    };
    let day_or_month = |part: &str| (1..=2).contains(&part.len());
    if year.len() != year_digits || !day_or_month(month) || !day_or_month(day) {
        return None;
    }
    let mut year = digits(year)?;
    if year_digits == 2 {
        year += 2000;
    }
    ymd_from(year, digits(month)?, digits(day)?)
}

/// The value of a short run of ASCII digits; `None` if any character is not one or the run is
/// empty. The callers pass at most four digits.
fn digits(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(
        text.bytes()
            .fold(0, |value, b| value * 10 + u32::from(b - b'0')),
    )
}

/// `ymd` for parts read from text; `None` when they make no date.
fn ymd_from(year: u32, month: u32, day: u32) -> Option<::time::Date> {
    ymd(
        i32::try_from(year).ok()?,
        u8::try_from(month).ok()?,
        u8::try_from(day).ok()?,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_text_reads_by_the_stated_order() {
        assert_eq!(
            parse_date("03/04/2026", DateFormat::DmySlash),
            Some(ymd(2026, 4, 3).unwrap())
        );
        assert_eq!(
            parse_date("03/04/2026", DateFormat::MdySlash),
            Some(ymd(2026, 3, 4).unwrap())
        );
        assert_eq!(
            parse_date("3/4/2026", DateFormat::MdySlash),
            Some(ymd(2026, 3, 4).unwrap())
        );
        assert_eq!(
            parse_date("03/04/26", DateFormat::DmySlash2),
            Some(ymd(2026, 4, 3).unwrap())
        );
        assert_eq!(
            parse_date("20260403", DateFormat::YmdCompact),
            Some(ymd(2026, 4, 3).unwrap())
        );
        for text in [
            "31/02/2026",
            "13/14/2026",
            "2026-04-03",
            "03/04/26",
            "03/04/2026 x",
        ] {
            assert_eq!(parse_date(text, DateFormat::DmySlash), None);
        }
        assert_eq!(
            date_from_text("2026-4-3").unwrap_err().code(),
            "time.invalid_date"
        );
        assert_eq!(now_utc_text().len(), 27);
    }

    #[test]
    fn text_forms_names_and_day_counts() {
        let date = ymd(2026, 4, 3).unwrap();
        assert_eq!(date_to_text(date), "2026-04-03");
        assert_eq!(date_from_text("2026-04-03").unwrap(), date);
        assert_eq!(ymd(2026, 13, 1).unwrap_err().code(), "time.invalid_date");
        assert_eq!(days_between(date, ymd(2026, 5, 1).unwrap()), 28);
        assert_eq!(days_between(ymd(2026, 5, 1).unwrap(), date), -28);
        let at =
            ::time::OffsetDateTime::from_unix_timestamp_nanos(1_796_979_600_000_005_000).unwrap();
        assert_eq!(instant_text(at), "2026-12-11T09:00:00.000005Z");
        assert_eq!(
            ALL_FORMATS.map(DateFormat::name),
            [
                "DD/MM/YYYY",
                "MM/DD/YYYY",
                "DD.MM.YYYY",
                "DD-MM-YYYY",
                "YYYY-MM-DD",
                "YYYY/MM/DD",
                "YYYYMMDD",
                "DD/MM/YY",
                "MM/DD/YY"
            ]
        );
        for format in ALL_FORMATS {
            assert_eq!(DateFormat::from_name(format.name()), Some(format));
        }
        assert_eq!(DateFormat::from_name("dd/mm/yyyy"), None);
    }
}
