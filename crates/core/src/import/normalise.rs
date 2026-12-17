//! Normalising (docs/design.md section 11.1, step 2; stage 2 plan, task 2.7): the cleaned
//! description, the fingerprint of account, date, amount and cleaned description, and the
//! ordinal that lets two identical purchases on one day both survive.
//!
//! The original description is never changed; the cleaned one is derived from it. The cleaning
//! rules and the fingerprint's form are version 1 (stage 2 plan, decision 11): changing either
//! later means recomputing every stored cleaned description and fingerprint from the original
//! in the same change, with a decision note. Upper-casing follows the pinned toolchain's Unicode
//! tables, so a toolchain change is checked against the tests below as well.

use std::collections::HashMap;

use super::sha256_hex;
use crate::ledger::AccountId;
use crate::time::date_to_text;

// General knowledge of card-payment wording, not read from a source: see the decision note.
/// Words a bank puts before the merchant on a card payment, upper-case and longest first. Each
/// is removed only as whole words followed by a space, so a description that is only `VISA`
/// keeps it.
const NOISE_PREFIXES: [&str; 11] = [
    "DEBIT CARD PURCHASE",
    "PAIEMENT PAR CARTE",
    "POS PURCHASE",
    "PAIEMENT CB",
    "MASTERCARD",
    "POS DEBIT",
    "CHECKCARD",
    "ACHAT CB",
    "CARTE",
    "VISA",
    "CB",
];

/// The fingerprint's field separator: U+001F, which no field but the cleaned description can
/// hold, and which comes last.
const SEPARATOR: char = '\u{1f}';

/// The cleaned form of a description, used for fingerprints and matching, by the version 1 list:
/// (1) every run of white space becomes one space, and the ends are trimmed; (2) the text is
/// upper-cased; (3) while it starts with a noise prefix and a space, the prefix goes, then one
/// word of `X` or `*` and four digits, then one word of two digits, `/` and two digits; (4) while
/// the last word is six or more digits, or `#` and six or more digits, it goes; (5) if nothing
/// is left, the text of step 2 is the result. Digits are ASCII digits.
pub fn clean_description(original: &str) -> String {
    let upper = original
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase();
    let mut rest = upper.as_str();
    while let Some(after) = strip_noise_prefix(rest) {
        rest = strip_first_word_if(after, is_card_word);
        rest = strip_first_word_if(rest, is_day_and_month);
    }
    loop {
        let (head, last) = rest.rsplit_once(' ').unwrap_or(("", rest));
        if !is_reference_number(last) {
            break;
        }
        rest = head;
    }
    if rest.is_empty() {
        upper
    } else {
        rest.to_string()
    }
}

/// The lower-case hex SHA-256 of the account id in decimal, the posted date as `YYYY-MM-DD`, the
/// amount in decimal with a leading `-` when negative, and the cleaned description, joined by
/// U+001F.
pub fn fingerprint(
    account: AccountId,
    posted: ::time::Date,
    amount_minor: i64,
    cleaned: &str,
) -> String {
    let text = format!(
        "{}{SEPARATOR}{}{SEPARATOR}{amount_minor}{SEPARATOR}{cleaned}",
        account.0,
        date_to_text(posted)
    );
    sha256_hex(text.as_bytes())
}

/// For each fingerprint, how many equal fingerprints come before it in the list.
pub fn ordinals(fingerprints: &[String]) -> Vec<u32> {
    let mut seen: HashMap<&str, u32> = HashMap::new();
    fingerprints
        .iter()
        .map(|fingerprint| {
            let count = seen.entry(fingerprint.as_str()).or_insert(0);
            let ordinal = *count;
            // A file is at most 64 MiB, far fewer rows than `u32::MAX`; saturating leaves two
            // equal ordinals, which the database's unique index refuses, rather than wrapping.
            *count = count.saturating_add(1);
            ordinal
        })
        .collect()
}

/// The text after a leading noise prefix and its space, if it has one.
fn strip_noise_prefix(text: &str) -> Option<&str> {
    NOISE_PREFIXES.iter().find_map(|prefix| {
        text.strip_prefix(prefix)
            .and_then(|after| after.strip_prefix(' '))
    })
}

/// The text without its first word and that word's space, if the word passes `test`.
fn strip_first_word_if(text: &str, test: fn(&str) -> bool) -> &str {
    let (word, tail) = text.split_once(' ').unwrap_or((text, ""));
    if test(word) { tail } else { text }
}

/// `X` or `*` and four digits: a card number's last four, e.g. `X0004`.
fn is_card_word(word: &str) -> bool {
    match word.as_bytes() {
        [b'X' | b'*', a, b, c, d] => [a, b, c, d].iter().all(|digit| digit.is_ascii_digit()),
        _ => false,
    }
}

/// Two digits, `/` and two digits: a day and month, e.g. `02/09`.
fn is_day_and_month(word: &str) -> bool {
    match word.as_bytes() {
        [a, b, b'/', c, d] => [a, b, c, d].iter().all(|digit| digit.is_ascii_digit()),
        _ => false,
    }
}

/// Six or more digits, alone or after one `#`: a reference number, e.g. `#0041234567`.
fn is_reference_number(word: &str) -> bool {
    let digits = word.strip_prefix('#').unwrap_or(word);
    digits.len() >= 6 && digits.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning_is_the_closed_list_and_nothing_more() {
        for (original, cleaned) in [
            ("  Brassfern   Coffee\tCo.  ", "BRASSFERN COFFEE CO."),
            (
                "POS DEBIT Brassfern Coffee Co 00412345",
                "BRASSFERN COFFEE CO",
            ),
            (
                "CARTE X0004 02/09 Boulangerie Tournepierre",
                "BOULANGERIE TOURNEPIERRE",
            ),
            ("PAIEMENT CB *0004 Épicerie Vauclos", "ÉPICERIE VAUCLOS"),
            ("Marrowgate Pharmacy #212", "MARROWGATE PHARMACY #212"),
            (
                "Wrenfield Books CANARY-7QX2M9KA",
                "WRENFIELD BOOKS CANARY-7QX2M9KA",
            ),
            ("Okaloo Rideshare 20260903 #0041234567", "OKALOO RIDESHARE"),
            ("VISA", "VISA"),
            ("Carter's Diner", "CARTER'S DINER"),
            ("", ""),
        ] {
            assert_eq!(clean_description(original), cleaned);
        }
    }

    #[test]
    fn fingerprint_is_pinned() {
        assert_eq!(
            fingerprint(
                AccountId(7),
                crate::time::ymd(2026, 11, 3).unwrap(),
                -450,
                "BRASSFERN COFFEE CO"
            ),
            "d9c7f0db37bc231e2e19e2d8b0f7e87c2c2b2710eeb118ae776cdd5e99e6c0e7"
        );
    }

    #[test]
    fn ordinal_counts_earlier_equal_fingerprints() {
        let f = |s: &str| s.to_string();
        assert_eq!(
            ordinals(&[f("a"), f("b"), f("a"), f("a"), f("b")]),
            [0, 0, 1, 2, 1]
        );
    }

    // Tests added beside the plan's (note 0015).

    #[test]
    fn noise_prefixes_are_upper_case_single_spaced_and_longest_first() {
        for prefix in NOISE_PREFIXES {
            assert_eq!(prefix, prefix.to_uppercase());
            assert_eq!(
                prefix,
                prefix.split_whitespace().collect::<Vec<_>>().join(" ")
            );
        }
        assert!(
            NOISE_PREFIXES
                .windows(2)
                .all(|pair| pair[0].len() >= pair[1].len())
        );
    }

    #[test]
    fn every_noise_prefix_goes_only_as_whole_words() {
        for prefix in NOISE_PREFIXES {
            assert_eq!(
                clean_description(&format!("{prefix} Invented Shop")),
                "INVENTED SHOP"
            );
            assert_eq!(
                clean_description(&format!("{} Invented Shop", prefix.to_lowercase())),
                "INVENTED SHOP"
            );
            let joined = format!("{prefix}S INVENTED SHOP");
            assert_eq!(clean_description(&joined), joined);
        }
        for (original, cleaned) in [
            ("VISAGE STUDIO", "VISAGE STUDIO"),
            ("CBS STORE", "CBS STORE"),
            ("Invented Shop VISA", "INVENTED SHOP VISA"),
        ] {
            assert_eq!(clean_description(original), cleaned);
        }
    }

    #[test]
    fn prefixes_repeat_and_card_and_date_words_follow_only_a_prefix() {
        for (original, cleaned) in [
            ("POS DEBIT VISA X1234 Invented Shop", "INVENTED SHOP"),
            ("CB CB Invented Shop", "INVENTED SHOP"),
            ("CB X0004 CARTE 02/09 Invented Shop", "INVENTED SHOP"),
            ("carte x0004 02/09 invented shop", "INVENTED SHOP"),
            ("CB 02/09 Invented Shop", "INVENTED SHOP"),
            ("CB 02/09 X0004 Invented Shop", "X0004 INVENTED SHOP"),
            ("CB X0004 X0005 Invented Shop", "X0005 INVENTED SHOP"),
            ("CB 02/09 03/09 Invented Shop", "03/09 INVENTED SHOP"),
            ("X0004 02/09 Invented Shop", "X0004 02/09 INVENTED SHOP"),
            ("CARTE X00045 Invented Shop", "X00045 INVENTED SHOP"),
            ("CARTE X004 Invented Shop", "X004 INVENTED SHOP"),
            ("CARTE #0004 Invented Shop", "#0004 INVENTED SHOP"),
            ("CARTE 2/09 Invented Shop", "2/09 INVENTED SHOP"),
            ("CARTE 02-09 Invented Shop", "02-09 INVENTED SHOP"),
        ] {
            assert_eq!(clean_description(original), cleaned, "{original}");
        }
    }

    #[test]
    fn only_long_trailing_numbers_go() {
        for (original, cleaned) in [
            ("Invented Shop 12345", "INVENTED SHOP 12345"),
            ("Invented Shop #12345", "INVENTED SHOP #12345"),
            ("Invented Shop 123456", "INVENTED SHOP"),
            ("Invented Shop 123456 #1234567", "INVENTED SHOP"),
            ("Invented Shop 12345A", "INVENTED SHOP 12345A"),
            ("Invented Shop ##123456", "INVENTED SHOP ##123456"),
            ("Invented Shop 123456 Lyon", "INVENTED SHOP 123456 LYON"),
            ("Invented Shop 12 345678", "INVENTED SHOP 12"),
        ] {
            assert_eq!(clean_description(original), cleaned, "{original}");
        }
    }

    #[test]
    fn nothing_left_keeps_the_upper_cased_text() {
        for (original, cleaned) in [
            ("carte  X0004\t02/09", "CARTE X0004 02/09"),
            ("123456", "123456"),
            ("#0041234567 20260903", "#0041234567 20260903"),
            ("POS DEBIT 00412345", "POS DEBIT 00412345"),
            (" \t\n ", ""),
        ] {
            assert_eq!(clean_description(original), cleaned, "{original:?}");
        }
    }

    #[test]
    fn unicode_white_space_and_letters_are_handled() {
        for (original, cleaned) in [
            ("Invented\u{a0}\u{202f}Shop\r\n", "INVENTED SHOP"),
            ("Straße Inventée", "STRASSE INVENTÉE"),
            // Digits from another script are not reference numbers.
            (
                "Invented Shop \u{661}\u{662}\u{663}\u{664}\u{665}\u{666}",
                "INVENTED SHOP \u{661}\u{662}\u{663}\u{664}\u{665}\u{666}",
            ),
            (
                "CARTE X\u{661}\u{662}\u{663}\u{664} Shop",
                "X\u{661}\u{662}\u{663}\u{664} SHOP",
            ),
        ] {
            assert_eq!(clean_description(original), cleaned, "{original:?}");
        }
    }

    #[test]
    fn fingerprint_is_the_hash_of_the_four_fields_joined() {
        let date = crate::time::ymd(2026, 11, 3).unwrap();
        let base = fingerprint(AccountId(7), date, -450, "BRASSFERN COFFEE CO");
        assert_eq!(
            base,
            sha256_hex("7\u{1f}2026-11-03\u{1f}-450\u{1f}BRASSFERN COFFEE CO".as_bytes())
        );
        assert_eq!(
            fingerprint(AccountId(12), crate::time::ymd(2026, 1, 5).unwrap(), 9, "A"),
            sha256_hex("12\u{1f}2026-01-05\u{1f}9\u{1f}A".as_bytes())
        );
        for other in [
            fingerprint(AccountId(8), date, -450, "BRASSFERN COFFEE CO"),
            fingerprint(
                AccountId(7),
                crate::time::ymd(2026, 11, 4).unwrap(),
                -450,
                "BRASSFERN COFFEE CO",
            ),
            fingerprint(AccountId(7), date, 450, "BRASSFERN COFFEE CO"),
            fingerprint(AccountId(7), date, -450, "BRASSFERN COFFEE CO."),
        ] {
            assert_ne!(other, base);
        }
        assert!(
            base.len() == 64
                && base
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        );
    }

    #[test]
    fn ordinals_of_nothing_and_of_distinct_fingerprints() {
        assert!(ordinals(&[]).is_empty());
        let f = |s: &str| s.to_string();
        assert_eq!(ordinals(&[f("a"), f("b"), f("c")]), [0, 0, 0]);
        assert_eq!(ordinals(&[f("a"), f("a"), f("a")]), [0, 1, 2]);
    }
}
