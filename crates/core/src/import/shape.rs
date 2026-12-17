//! A value's shape and kind, with no value in them: what the safe diagnostic and a mapping
//! proposal show of a cell (docs/design.md section 9.9). `char_class` is also the one
//! definition of a character's class for the layout sample (stage 2 plan, task 2.14).

use super::FieldKind;

/// What kind of character it is, and all that a shape keeps of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharClass {
    /// `char::is_numeric`, in any script.
    Digit,
    /// Alphabetic and upper-case.
    Upper,
    /// Any other alphabetic character, caseless scripts included.
    Lower,
    /// White space, ASCII punctuation and the closed list `° € £ « » ’ −`: kept as written.
    Kept,
    Other,
}

/// Characters other than white space and ASCII punctuation that a shape keeps as written.
const KEPT: [char; 7] = [
    '\u{b0}', '\u{20ac}', '\u{a3}', '\u{ab}', '\u{bb}', '\u{2019}', '\u{2212}',
];

/// The class of `c`, judged in this order: numeric, upper-case alphabetic, other alphabetic,
/// kept, other.
pub fn char_class(c: char) -> CharClass {
    if c.is_numeric() {
        CharClass::Digit
    } else if c.is_alphabetic() && c.is_uppercase() {
        CharClass::Upper
    } else if c.is_alphabetic() {
        CharClass::Lower
    } else if c.is_whitespace() || c.is_ascii_punctuation() || KEPT.contains(&c) {
        CharClass::Kept
    } else {
        CharClass::Other
    }
}

/// `text` with each character replaced by its class: `d`, `A` or `a`; white space as one
/// space; other kept characters as written; anything else `?`. A run of five or more of the
/// same `d`, `A` or `a` is written `d{n}`, `A{n}` or `a{n}`.
pub fn shape(text: &str) -> String {
    let mut out = String::new();
    let mut run: Option<(char, usize)> = None;
    for c in text.chars() {
        let symbol = match char_class(c) {
            CharClass::Digit => 'd',
            CharClass::Upper => 'A',
            CharClass::Lower => 'a',
            CharClass::Kept if c.is_whitespace() => ' ',
            CharClass::Kept => c,
            CharClass::Other => '?',
        };
        match &mut run {
            Some((current, count)) if *current == symbol => *count += 1,
            _ => {
                if let Some(done) = run.take() {
                    write_run(&mut out, done);
                }
                run = Some((symbol, 1));
            }
        }
    }
    if let Some(done) = run {
        write_run(&mut out, done);
    }
    out
}

/// Writes `count` of `symbol`, shortened to `symbol{count}` for five or more class letters.
fn write_run(out: &mut String, (symbol, count): (char, usize)) {
    if count >= 5 && matches!(symbol, 'd' | 'A' | 'a') {
        out.push(symbol);
        out.push('{');
        out.push_str(&count.to_string());
        out.push('}');
    } else {
        out.extend(std::iter::repeat_n(symbol, count));
    }
}

/// What the cell holds, from its characters' classes before runs are shortened: `Empty` if
/// blank; `Date` for one or two digits, `/`, `.` or `-`, one or two digits, the same mark, two
/// or four digits, or for four digits, `-` or `/`, two digits, the same mark, two digits;
/// `Number` for a digit and nothing but digits, white space and `+ - − ( ) . , ' $ €`;
/// otherwise `Text`. Surrounding white space is ignored.
pub fn field_kind(text: &str) -> FieldKind {
    let text = text.trim();
    if text.is_empty() {
        return FieldKind::Empty;
    }
    let chars: Vec<char> = text.chars().collect();
    if is_date(&chars) {
        return FieldKind::Date;
    }
    let digit = |c: char| char_class(c) == CharClass::Digit;
    let number_mark = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '+' | '-' | '\u{2212}' | '(' | ')' | '.' | ',' | '\'' | '$' | '\u{20ac}'
            )
    };
    if chars.iter().any(|&c| digit(c)) && chars.iter().all(|&c| digit(c) || number_mark(c)) {
        return FieldKind::Number;
    }
    FieldKind::Text
}

/// Whether `chars` are digits in one of the two date patterns of `field_kind`.
fn is_date(chars: &[char]) -> bool {
    let parts: Vec<&[char]> = chars.split(|&c| matches!(c, '/' | '.' | '-')).collect();
    let [first, second, third] = parts.as_slice() else {
        return false;
    };
    let all_digits = |part: &[char]| part.iter().all(|&c| char_class(c) == CharClass::Digit);
    if ![first, second, third].iter().all(|part| all_digits(part)) {
        return false;
    }
    // The two marks are the characters just after the first and second parts.
    let mark_one = chars[first.len()];
    let mark_two = chars[first.len() + 1 + second.len()];
    if mark_one != mark_two {
        return false;
    }
    let day_first = (1..=2).contains(&first.len())
        && (1..=2).contains(&second.len())
        && matches!(third.len(), 2 | 4);
    let year_first =
        first.len() == 4 && second.len() == 2 && third.len() == 2 && matches!(mark_one, '-' | '/');
    day_first || year_first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_hold_no_value() {
        assert_eq!(shape("03/04/2026"), "dd/dd/dddd");
        assert_eq!(shape("-1.234,56"), "-d.ddd,dd");
        assert_eq!(shape("BOULANGERIEXX tourn"), "A{13} a{5}");
        assert_eq!(shape("Épicerie\u{a0}n°7"), "Aa{7} a°d");
        // Other scripts and digits keep only their class.
        assert_eq!(shape("東京メトロ שלום ١٢٣٤٥ ☕"), "a{5} aaaa d{5} ?");
        assert_eq!(field_kind("١٢٣٤٥"), FieldKind::Number);
        assert_eq!(field_kind("03/04/2026"), FieldKind::Date);
        assert_eq!(field_kind("(1,234.56)"), FieldKind::Number);
        assert_eq!(field_kind(" "), FieldKind::Empty);
        assert_eq!(field_kind("CB 1234"), FieldKind::Text);
    }
}
