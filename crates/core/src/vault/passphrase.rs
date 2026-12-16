//! Passphrases: one text form (NFC), the strength floor for typed ones, and the six-word
//! generator over the EFF large word list.

use std::fmt;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::{Error, Result};
use crate::vault::secret::random_array;

/// The strength floor for a typed passphrase: `zxcvbn`'s `guesses_log10`.
pub const MIN_GUESSES_LOG10: f64 = 15.0;

/// The EFF large word list, unchanged (`data/wordlists/README.md`): `digits<tab>word` lines.
const WORD_LIST: &str = include_str!("../../../../data/wordlists/eff_large_wordlist.txt");

/// The number of words in the list: 6^5.
const WORD_COUNT: usize = 7776;

/// 8 × 7,776, the largest multiple of the list's length a 16-bit draw can reach. Draws at or
/// above it are discarded, so every word is exactly as likely as every other.
const DRAW_LIMIT: u16 = 62_208;

/// The number of words in a generated passphrase (design 9.2).
const GENERATED_WORDS: usize = 6;

/// A passphrase in NFC. Wiped on drop, not `Clone`, and `Debug` prints nothing of it.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Passphrase {
    text: Zeroizing<String>,
    generated: bool,
}

impl Passphrase {
    /// NFC and nothing else: no trimming, no change of case.
    pub fn new(text: &str) -> Self {
        Self {
            text: nfc(text),
            generated: false,
        }
    }

    /// Six words from the list, each drawn from the operating system's randomness, joined by
    /// single spaces. The words are lower-case ASCII and `-`, so the text is already NFC.
    pub fn generate() -> Result<Self> {
        let picked = pick_words(GENERATED_WORDS, &mut || {
            Ok(u16::from_be_bytes(random_array::<2>()?))
        })?;
        // Sized in advance: a buffer that grew would leave an unwiped copy of the words behind.
        let len = picked.iter().map(|w| w.len()).sum::<usize>() + picked.len() - 1;
        let mut text = Zeroizing::new(String::with_capacity(len));
        for (i, word) in picked.iter().enumerate() {
            if i > 0 {
                text.push(' ');
            }
            text.push_str(word);
        }
        Ok(Self {
            text,
            generated: true,
        })
    }

    /// The words of a generated passphrase, to show once. A typed one cannot be read back.
    pub fn reveal_generated(&self) -> Option<&str> {
        self.generated.then_some(self.text.as_str())
    }

    /// A generated passphrase passes. A typed one must reach `MIN_GUESSES_LOG10`.
    pub fn check_strength(&self) -> Result<()> {
        if self.generated || zxcvbn::zxcvbn(&self.text, &[]).guesses_log10() >= MIN_GUESSES_LOG10 {
            Ok(())
        } else {
            Err(Error::PassphraseTooWeak)
        }
    }

    pub(crate) fn expose(&self) -> &[u8] {
        self.text.as_bytes()
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Passphrase(..)")
    }
}

/// The 7,776 words of the list, in its order, parsed once: a word is the last
/// whitespace-separated field of each non-empty line.
pub(crate) fn words() -> &'static [&'static str] {
    static WORDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| {
        WORD_LIST
            .lines()
            .filter_map(|line| line.split_whitespace().next_back())
            .collect()
    })
}

/// `n` words, each chosen by rejection: a draw of `DRAW_LIMIT` or more is discarded and drawn
/// again; any other draw picks `words()[draw % 7776]`. A failed draw is returned as it is.
pub(crate) fn pick_words(
    n: usize,
    draw: &mut dyn FnMut() -> Result<u16>,
) -> Result<Vec<&'static str>> {
    let list = words();
    let mut picked = Vec::with_capacity(n);
    while picked.len() < n {
        let value = draw()?;
        if value < DRAW_LIMIT {
            picked.push(list[usize::from(value) % WORD_COUNT]);
        }
    }
    Ok(picked)
}

/// The NFC form in a buffer sized exactly in advance: a buffer that grew would leave
/// an unwiped copy of the text behind.
fn nfc(text: &str) -> Zeroizing<String> {
    let len = text.nfc().map(char::len_utf8).sum();
    let mut out = Zeroizing::new(String::with_capacity(len));
    out.extend(text.nfc());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::secret::to_hex;
    use crate::vault::testkit::{P1, P2, P3};

    #[test]
    fn two_keyboard_forms_give_the_same_passphrase() {
        assert_eq!(
            Passphrase::new("cre\u{300}me bru\u{302}le\u{301}e").expose(),
            Passphrase::new("cr\u{e8}me br\u{fb}l\u{e9}e").expose()
        );
    }

    #[test]
    fn nothing_but_normalisation_changes() {
        assert_eq!(Passphrase::new(" Ab  c ").expose(), b" Ab  c ");
    }

    #[test]
    fn typed_passphrase_cannot_be_read_back() {
        assert!(Passphrase::new(P1).reveal_generated().is_none());
        assert_eq!(format!("{:?}", Passphrase::new(P1)), "Passphrase(..)");
    }

    #[test]
    fn strength_floor() {
        for weak in [
            "password",
            "hunter2hunter2",
            "Tr0ub4dor&3",
            "olive kettle dragon",
        ] {
            assert!(matches!(
                Passphrase::new(weak).check_strength(),
                Err(Error::PassphraseTooWeak)
            ));
        }
        for strong in [
            P1,
            P2,
            P3,
            "cr\u{e8}me br\u{fb}l\u{e9}e fa\u{e7}ade na\u{ef}ve",
        ] {
            Passphrase::new(strong).check_strength().unwrap();
        }
    }

    #[test]
    fn word_list_is_the_eff_large_list() {
        let w = words();
        assert_eq!(w.len(), 7776);
        assert_eq!(
            (w[0], w[1], w[2], w[7775]),
            ("abacus", "abdomen", "abdominal", "zoom")
        );
        assert!(w.iter().all(|x| (3..=9).contains(&x.len())
            && x.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')));
        assert_eq!(
            w.iter().collect::<std::collections::HashSet<_>>().len(),
            7776
        );
    }

    #[test]
    fn word_list_file_is_unchanged() {
        assert_eq!(WORD_LIST.len(), 108_800);
        assert_eq!(
            to_hex(&<sha2::Sha256 as sha2::Digest>::digest(
                WORD_LIST.as_bytes()
            )),
            "addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e"
        );
    }

    #[test]
    fn word_choice_is_uniform_by_rejection() {
        let mut v = [0u16, 7775, 7776, 62207, 62208, 65535, 1].into_iter();
        assert_eq!(
            pick_words(5, &mut || Ok(v.next().unwrap())).unwrap(),
            ["abacus", "zoom", "abacus", "zoom", "abdomen"]
        );
    }

    #[test]
    fn generated_passphrase_has_six_list_words() {
        let p = Passphrase::generate().unwrap();
        let t = p.reveal_generated().unwrap();
        assert_eq!(t.split(' ').count(), 6);
        assert!(t.split(' ').all(|x| words().contains(&x)));
        p.check_strength().unwrap();
    }
}
