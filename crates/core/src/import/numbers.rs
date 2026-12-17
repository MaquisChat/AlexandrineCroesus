//! Reading an amount cell by the number format a profile states, never by a guess.
//!
//! The rules are applied in this order and there are no others (stage 2 plan, task 2.1):
//! trim; remove the account's own currency mark; find the sign; split at the decimal mark;
//! read the digit groups; build the number with checked arithmetic. Whatever the format does
//! not state is a review reason, never a second reading.

use crate::import::ReasonCode;
use crate::money::Currency;

/// The character between the whole part and the fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalMark {
    Dot,
    Comma,
}

/// A character that may divide the whole part into groups of three digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupMark {
    /// U+0020.
    Space,
    /// U+00A0.
    NoBreakSpace,
    /// U+202F.
    NarrowNoBreakSpace,
    /// U+0027.
    Apostrophe,
    Dot,
    Comma,
}

/// A way of writing a negative amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativeStyle {
    /// `-12.34`
    LeadingMinus,
    /// U+2212 in front: `−12.34`
    UnicodeMinus,
    /// `12.34-`
    TrailingMinus,
    /// `(12.34)`
    Parentheses,
}

/// How a profile writes numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberFormat {
    pub decimal: DecimalMark,
    pub grouping: Vec<GroupMark>,
    pub negative: Vec<NegativeStyle>,
}

/// The cells that carry one row's amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmountCells<'a> {
    /// One column, read as written.
    Signed(&'a str),
    /// One column with the opposite sign to the account's, as some card exports write it.
    Inverted(&'a str),
    /// Two unsigned columns, of which exactly one is filled.
    DebitCredit { debit: &'a str, credit: &'a str },
}

/// An amount in minor units, or why the row goes to review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmountReading {
    Minor(i64),
    NeedsReview(ReasonCode),
}

impl DecimalMark {
    fn char(self) -> char {
        match self {
            DecimalMark::Dot => '.',
            DecimalMark::Comma => ',',
        }
    }
}

impl GroupMark {
    fn char(self) -> char {
        match self {
            GroupMark::Space => ' ',
            GroupMark::NoBreakSpace => '\u{a0}',
            GroupMark::NarrowNoBreakSpace => '\u{202f}',
            GroupMark::Apostrophe => '\'',
            GroupMark::Dot => '.',
            GroupMark::Comma => ',',
        }
    }
}

/// The currency marks a cell may carry at either end; where one mark ends another, the
/// longer comes first.
const CURRENCY_MARKS: [(&str, Currency); 5] = [
    ("US$", Currency::Usd),
    ("USD", Currency::Usd),
    ("$", Currency::Usd),
    ("EUR", Currency::Eur),
    ("\u{20ac}", Currency::Eur),
];

/// Reads one amount cell in `format`, for an account in `currency` (rules 1 to 6).
pub fn parse_amount(text: &str, format: &NumberFormat, currency: Currency) -> AmountReading {
    reading(signed_minor(text, format, currency))
}

/// Reads the amount a row's cells carry (rule 7): `Signed` as `parse_amount`, `Inverted`
/// negated, `DebitCredit` from exactly one unsigned cell, negative for a debit.
pub fn read_amount(
    cells: AmountCells<'_>,
    format: &NumberFormat,
    currency: Currency,
) -> AmountReading {
    let minor = match cells {
        AmountCells::Signed(text) => signed_minor(text, format, currency),
        AmountCells::Inverted(text) => signed_minor(text, format, currency).and_then(negate),
        AmountCells::DebitCredit { debit, credit } => match (is_blank(debit), is_blank(credit)) {
            (true, true) => Err("amount.empty"),
            (false, false) => Err("amount.both_columns"),
            (false, true) => unsigned_minor(debit, format, currency).and_then(negate),
            (true, false) => unsigned_minor(credit, format, currency),
        },
    };
    reading(minor)
}

fn reading(minor: Result<i64, ReasonCode>) -> AmountReading {
    match minor {
        Ok(minor) => AmountReading::Minor(minor),
        Err(reason) => AmountReading::NeedsReview(reason),
    }
}

fn negate(minor: i64) -> Result<i64, ReasonCode> {
    minor.checked_neg().ok_or("amount.overflow")
}

/// Nothing but white space, U+00A0 and U+202F included.
fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

/// Rules 1 to 6 for a cell that may carry a sign.
fn signed_minor(text: &str, format: &NumberFormat, currency: Currency) -> Result<i64, ReasonCode> {
    let number = without_currency_mark(text, currency)?;
    let (sign, digits) = split_sign(number);
    let negative = match sign {
        Sign::None => false,
        Sign::One(style) if format.negative.contains(&style) => true,
        Sign::One(_) | Sign::Several => return Err("amount.sign_style"),
    };
    let size = unsigned_value(digits, format)?;
    if negative { negate(size) } else { Ok(size) }
}

/// Rules 1 to 6 for a debit or credit cell, which must carry no sign of any style.
fn unsigned_minor(
    text: &str,
    format: &NumberFormat,
    currency: Currency,
) -> Result<i64, ReasonCode> {
    let number = without_currency_mark(text, currency)?;
    match split_sign(number) {
        (Sign::None, digits) => unsigned_value(digits, format),
        (Sign::One(_) | Sign::Several, _) => Err("amount.sign_in_split_column"),
    }
}

/// Rules 1 and 2: trims white space (U+00A0 and U+202F included), then removes one currency
/// mark at either end with the white space beside it. The account's own mark is removed; the
/// other currency's is `amount.other_currency`.
fn without_currency_mark(text: &str, currency: Currency) -> Result<&str, ReasonCode> {
    let text = text.trim();
    if text.is_empty() {
        return Err("amount.empty");
    }
    for (mark, marked) in CURRENCY_MARKS {
        let rest = if let Some(rest) = text.strip_prefix(mark) {
            rest.trim_start()
        } else if let Some(rest) = text.strip_suffix(mark) {
            rest.trim_end()
        } else {
            continue;
        };
        return if marked == currency {
            Ok(rest)
        } else {
            Err("amount.other_currency")
        };
    }
    Ok(text)
}

/// The sign a cell carries.
enum Sign {
    None,
    One(NegativeStyle),
    Several,
}

/// Rule 3: finds parentheses around the cell, then a minus at the start of what they hold
/// and one at its end, and returns the sign with what is left.
fn split_sign(text: &str) -> (Sign, &str) {
    let mut found = Vec::new();
    let mut rest = text;
    if let Some(inner) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        found.push(NegativeStyle::Parentheses);
        rest = inner;
    }
    if let Some(inner) = rest.strip_prefix('-') {
        found.push(NegativeStyle::LeadingMinus);
        rest = inner;
    } else if let Some(inner) = rest.strip_prefix('\u{2212}') {
        found.push(NegativeStyle::UnicodeMinus);
        rest = inner;
    }
    if let Some(inner) = rest.strip_suffix('-') {
        found.push(NegativeStyle::TrailingMinus);
        rest = inner;
    }
    let sign = match found.as_slice() {
        [] => Sign::None,
        [style] => Sign::One(*style),
        _ => Sign::Several,
    };
    (sign, rest)
}

/// Rules 4 to 6 on what is left once the mark and the sign are gone.
fn unsigned_value(text: &str, format: &NumberFormat) -> Result<i64, ReasonCode> {
    let mut halves = text.split(format.decimal.char());
    let whole = halves.next().unwrap_or_default();
    let fraction = halves.next();
    if halves.next().is_some() {
        return Err("amount.malformed");
    }
    let cents = match fraction.map(str::as_bytes) {
        None => 0,
        Some(fraction) if fraction.is_empty() || !fraction.iter().all(u8::is_ascii_digit) => {
            return Err("amount.malformed");
        }
        Some([tenths]) => i64::from(tenths - b'0') * 10,
        Some([tenths, hundredths]) => i64::from(tenths - b'0') * 10 + i64::from(hundredths - b'0'),
        Some(_) => return Err("amount.too_many_decimals"),
    };
    whole_value(whole, format)?
        .checked_mul(100)
        .and_then(|minor| minor.checked_add(cents))
        .ok_or("amount.overflow")
}

/// Rule 5: digits, or groups of digits divided by one and the same mark from the format's
/// list, the first of 1 to 3 digits and every later one of exactly 3. Rule 6 builds the
/// value with checked arithmetic.
fn whole_value(whole: &str, format: &NumberFormat) -> Result<i64, ReasonCode> {
    let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) {
        let Some(divider) = whole.chars().find(|c| !c.is_ascii_digit()) else {
            return Err("amount.malformed");
        };
        if !format.grouping.iter().any(|mark| mark.char() == divider) {
            return Err("amount.malformed");
        }
        for (index, group) in whole.split(divider).enumerate() {
            let size_ok = if index == 0 {
                (1..=3).contains(&group.len())
            } else {
                group.len() == 3
            };
            if !size_ok || !all_digits(group) {
                return Err("amount.malformed");
            }
        }
    }
    whole
        .bytes()
        .filter(u8::is_ascii_digit)
        .try_fold(0i64, |value, b| {
            value
                .checked_mul(10)
                .and_then(|value| value.checked_add(i64::from(b - b'0')))
        })
        .ok_or("amount.overflow")
}

#[cfg(test)]
mod tests {
    use super::*;
    use AmountReading::{Minor, NeedsReview};

    fn us() -> NumberFormat {
        NumberFormat {
            decimal: DecimalMark::Dot,
            grouping: vec![GroupMark::Comma],
            negative: vec![
                NegativeStyle::LeadingMinus,
                NegativeStyle::TrailingMinus,
                NegativeStyle::Parentheses,
            ],
        }
    }
    fn fr() -> NumberFormat {
        NumberFormat {
            decimal: DecimalMark::Comma,
            grouping: vec![
                GroupMark::Dot,
                GroupMark::Space,
                GroupMark::NoBreakSpace,
                GroupMark::NarrowNoBreakSpace,
            ],
            negative: vec![NegativeStyle::LeadingMinus, NegativeStyle::UnicodeMinus],
        }
    }
    fn usd(text: &str) -> AmountReading {
        parse_amount(text, &us(), Currency::Usd)
    }
    fn eur(text: &str) -> AmountReading {
        parse_amount(text, &fr(), Currency::Eur)
    }

    #[test]
    fn french_grouping_and_decimal_comma() {
        for text in ["1.234,56", "1\u{a0}234,56", "1\u{202f}234,56"] {
            assert_eq!(eur(text), Minor(123456));
        }
        assert_eq!(eur("12.345"), Minor(1234500));
        assert_eq!(eur("\u{2212}4,5"), Minor(-450));
        assert_eq!(eur("12"), Minor(1200));
    }

    #[test]
    fn us_parentheses_and_trailing_minus() {
        assert_eq!(usd("(12.34)"), Minor(-1234));
        assert_eq!(usd("12.34-"), Minor(-1234));
        assert_eq!(usd("1,234.56"), Minor(123456));
    }

    #[test]
    fn what_the_profile_does_not_state_goes_to_review() {
        assert_eq!(eur("1,234.56"), NeedsReview("amount.malformed"));
        assert_eq!(usd("12.345"), NeedsReview("amount.too_many_decimals"));
        assert_eq!(eur("(12,34)"), NeedsReview("amount.sign_style"));
        assert_eq!(usd("\u{2212}12.34"), NeedsReview("amount.sign_style"));
        assert_eq!(usd("1,23.45"), NeedsReview("amount.malformed"));
        assert_eq!(usd("+12.34"), NeedsReview("amount.malformed"));
        assert_eq!(usd(" "), NeedsReview("amount.empty"));
        assert_eq!(
            usd("99999999999999999999.00"),
            NeedsReview("amount.overflow")
        );
    }

    #[test]
    fn currency_mark_must_be_the_accounts() {
        assert_eq!(usd("$12.34"), Minor(1234));
        assert_eq!(eur("12,34 EUR"), Minor(1234));
        assert_eq!(eur("12,34\u{a0}€"), Minor(1234));
        assert_eq!(usd("€12.34"), NeedsReview("amount.other_currency"));
        assert_eq!(eur("12,34 USD"), NeedsReview("amount.other_currency"));
    }

    #[test]
    fn debit_and_credit_columns() {
        let cells = |debit, credit| {
            read_amount(
                AmountCells::DebitCredit { debit, credit },
                &fr(),
                Currency::Eur,
            )
        };
        assert_eq!(cells("4,50", ""), Minor(-450));
        assert_eq!(cells("", "1 000,00"), Minor(100000));
        assert_eq!(cells("4,50", "4,50"), NeedsReview("amount.both_columns"));
        assert_eq!(cells("", " "), NeedsReview("amount.empty"));
        assert_eq!(
            cells("-4,50", ""),
            NeedsReview("amount.sign_in_split_column")
        );
        // A card's inverted column.
        assert_eq!(
            read_amount(AmountCells::Inverted("12.34"), &us(), Currency::Usd),
            Minor(-1234)
        );
    }
}
