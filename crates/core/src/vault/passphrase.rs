//! Passphrases: one text form (NFC) and the strength floor for typed ones.

use std::fmt;

use unicode_normalization::UnicodeNormalization;
use zeroize::{ZeroizeOnDrop, Zeroizing};

use crate::error::{Error, Result};

/// The strength floor for a typed passphrase: `zxcvbn`'s `guesses_log10`.
pub const MIN_GUESSES_LOG10: f64 = 15.0;

/// A passphrase in NFC. Wiped on drop, not `Clone`, and `Debug` prints nothing of it.
pub struct Passphrase {
    text: Zeroizing<String>,
    generated: bool,
}

// The text lives in `Zeroizing`, which wipes its whole buffer on drop.
impl ZeroizeOnDrop for Passphrase {}

impl Passphrase {
    /// NFC and nothing else: no trimming, no change of case.
    pub fn new(text: &str) -> Self {
        Self {
            text: nfc(text),
            generated: false,
        }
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

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "first used outside tests by task 1.2")
    )]
    pub(crate) fn expose(&self) -> &[u8] {
        self.text.as_bytes()
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Passphrase(..)")
    }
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
}
