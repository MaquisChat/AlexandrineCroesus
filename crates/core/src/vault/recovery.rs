//! The recovery key: 256 random bits, shown as 13 groups of five characters, each group ending
//! in a check character, and read back forgivingly (docs/plans/stage-1-vault.md, task 1.4).

use std::fmt;

use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::secret::SecretBytes;
use crate::error::{Error, Result};

/// The display alphabet. A character's value is its index, 0 to 31; there is no I, L, O or U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Groups in the display form, numbered from 1.
const GROUPS: usize = 13;
/// Four values and one check character per group.
const GROUP_LEN: usize = 5;
/// Five-bit values in the display form: 256 key bits followed by four zero bits.
const VALUES: usize = 52;
/// Bits in the key.
const KEY_BITS: usize = 256;
/// 13 groups of 5 characters joined by "-".
const DISPLAY_LEN: usize = GROUPS * GROUP_LEN + GROUPS - 1;
/// What a typed character outside the alphabet is read as.
const NOT_IN_ALPHABET: u8 = 0xff;

/// A recovery key. Wiped on drop, not `Clone`, and `Debug` prints nothing of it.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct RecoveryKey {
    key: SecretBytes<32>,
}

impl RecoveryKey {
    /// 32 bytes of the operating system's randomness.
    pub fn generate() -> Result<Self> {
        Ok(Self {
            key: SecretBytes::random()?,
        })
    }

    /// Reads a typed key. Full-width ASCII is read as ASCII; white space, dashes and invisible
    /// characters (`is_dropped`) are dropped; ASCII letters are made upper case, and `O` is read
    /// as `0`, `I` and `L` as `1`. Anything but 65 remaining characters is `RecoveryKeyLength`;
    /// otherwise every wrong group is named, numbered from 1.
    pub fn parse(text: &str) -> Result<Self> {
        let mut chars = Zeroizing::new([0u8; GROUPS * GROUP_LEN]);
        let mut count = 0;
        for c in text.chars().map(narrow).filter(|&c| !is_dropped(c)) {
            if count == chars.len() {
                return Err(Error::RecoveryKeyLength);
            }
            chars[count] = value_of(c);
            count += 1;
        }
        if count != chars.len() {
            return Err(Error::RecoveryKeyLength);
        }
        let groups: Vec<u8> = (1..=GROUPS)
            .zip(chars.chunks_exact(GROUP_LEN))
            .filter(|(g, group)| !group_is_right(*g, group))
            .map(|(g, _)| u8::try_from(g).expect("13 groups fit in u8"))
            .collect();
        if !groups.is_empty() {
            return Err(Error::RecoveryKeyGroups { groups });
        }
        let mut key = Zeroizing::new([0u8; 32]);
        for bit in 0..KEY_BITS {
            // Value `bit / 5` is the `(bit / 5) % 4`-th value of group `bit / 20`.
            let value = chars[bit / 20 * GROUP_LEN + bit / 5 % 4];
            key[bit / 8] |= (value >> (4 - bit % 5) & 1) << (7 - bit % 8);
        }
        // Copied from the wiped buffer straight into the wiped buffer of `SecretBytes`.
        SecretBytes::from_slice(&key[..])
            .map(|key| Self { key })
            .ok_or(Error::RecoveryKeyLength)
    }

    /// 13 groups of 5 characters joined by "-": 77 characters.
    pub fn to_display(&self) -> String {
        let key = self.key.expose();
        let mut values = Zeroizing::new([0u8; VALUES]);
        for bit in 0..KEY_BITS {
            values[bit / 5] |= (key[bit / 8] >> (7 - bit % 8) & 1) << (4 - bit % 5);
        }
        // Sized in advance: a buffer that grew would leave an unwiped copy behind.
        let mut out = String::with_capacity(DISPLAY_LEN);
        for (g, group) in (1..=GROUPS).zip(values.chunks_exact(GROUP_LEN - 1)) {
            if g > 1 {
                out.push('-');
            }
            for &v in group {
                out.push(char::from(ALPHABET[usize::from(v)]));
            }
            out.push(char::from(ALPHABET[usize::from(check(g, group))]));
        }
        out
    }

    /// Takes the key by value, so the caller's copy is not wiped; `parse` does not use it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only tests use it since the review of tasks 1.1a to 1.4 (note 0010)"
        )
    )]
    pub(crate) fn from_bytes(b: [u8; 32]) -> Self {
        Self {
            key: SecretBytes::from_array(b),
        }
    }

    pub(crate) fn expose(&self) -> &[u8; 32] {
        self.key.expose()
    }
}

impl fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryKey(..)")
    }
}

/// The dashes of Unicode's general category Pd, `-` among them (Unicode 15.1, as Python 3.13's
/// `unicodedata` lists them; read on 2026-12-17).
const DASHES: &[char] = &[
    '\u{2d}',
    '\u{58a}',
    '\u{5be}',
    '\u{1400}',
    '\u{1806}',
    '\u{2010}',
    '\u{2011}',
    '\u{2012}',
    '\u{2013}',
    '\u{2014}',
    '\u{2015}',
    '\u{2e17}',
    '\u{2e1a}',
    '\u{2e3a}',
    '\u{2e3b}',
    '\u{2e40}',
    '\u{2e5d}',
    '\u{301c}',
    '\u{3030}',
    '\u{30a0}',
    '\u{fe31}',
    '\u{fe32}',
    '\u{fe58}',
    '\u{fe63}',
    '\u{ff0d}',
    '\u{10ead}',
];

/// What a copy from a document or a notes app may put between the characters of a key: any
/// Unicode white space (`char::is_whitespace`: spaces, no-break spaces, tabs, line ends), a dash
/// (`DASHES`), the minus sign U+2212, the soft hyphen U+00AD, and the invisible U+200B to
/// U+200D, U+2060 and U+FEFF (added by the stage 1 security review, finding F33; before it,
/// only space, tab, line ends and `-`).
fn is_dropped(c: char) -> bool {
    c.is_whitespace()
        || DASHES.contains(&c)
        || matches!(
            c,
            '\u{2212}' | '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}'
        )
}

/// A full-width form (U+FF01 to U+FF5E) as the ASCII character it stands for; any other
/// character unchanged.
fn narrow(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c),
        _ => c,
    }
}

/// The value of a typed character, after upper case and the readings O → 0, I and L → 1;
/// `NOT_IN_ALPHABET` for any other character.
fn value_of(c: char) -> u8 {
    let c = match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    };
    ALPHABET
        .iter()
        .position(|&a| char::from(a) == c)
        .map_or(NOT_IN_ALPHABET, |i| {
            u8::try_from(i).expect("32 characters fit in u8")
        })
}

/// A group is right when every character is in the alphabet, its check character fits, and
/// (group 13 only) the four padding bits at the end of its fourth value are zero.
fn group_is_right(g: usize, group: &[u8]) -> bool {
    group.iter().all(|&v| v != NOT_IN_ALPHABET)
        && check(g, &group[..GROUP_LEN - 1]) == group[GROUP_LEN - 1]
        && (g != GROUPS || group[GROUP_LEN - 2] & 0x0f == 0)
}

/// Multiplies by x in GF(32) with the polynomial x^5 + x^2 + 1.
fn mul_x(v: u8) -> u8 {
    let s = v << 1;
    if s & 0x20 != 0 { s ^ 0x25 } else { s }
}

/// The check value of group `g` (1 to 13) over its four values `d`.
fn check(g: usize, d: &[u8]) -> u8 {
    let mut c = u8::try_from(g).expect("13 groups fit in u8");
    for &v in d {
        c = mul_x(c) ^ v;
    }
    mul_x(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::testkit::seq;

    const K_TEXT: &str =
        "C1GPG-4RV4N-CNK62-ET39Z-D9NPA-RVBEM-DXR77-2WKKP-EHTQ3-CXVRW-F5X7H-PZ3XB-FSZGQ";

    #[test]
    fn known_displays() {
        assert_eq!(RecoveryKey::from_bytes(seq(0x60)).to_display(), K_TEXT);
        assert_eq!(
            RecoveryKey::from_bytes([0x00; 32]).to_display(),
            "00005-0000A-0000F-0000M-0000H-0000Y-0000V-0000D-00008-00007-00002-0000S-0000W"
        );
        assert_eq!(
            RecoveryKey::from_bytes([0xff; 32]).to_display(),
            "ZZZZ8-ZZZZ7-ZZZZ2-ZZZZS-ZZZZW-ZZZZK-ZZZZP-ZZZZ0-ZZZZ5-ZZZZA-ZZZZF-ZZZZM-ZZZGF"
        );
    }

    #[test]
    fn round_trip() {
        for _ in 0..100 {
            let k = RecoveryKey::generate().unwrap();
            assert_eq!(
                RecoveryKey::parse(&k.to_display()).unwrap().expose(),
                k.expose()
            );
        }
    }

    /// `Debug` prints nothing of the key (plan task 1.4; stage 1 security review, finding F11).
    #[test]
    fn debug_prints_nothing_of_the_key() {
        assert_eq!(
            format!("{:?}", RecoveryKey::from_bytes(seq(0x60))),
            "RecoveryKey(..)"
        );
    }

    #[test]
    fn forgiving_input_parses() {
        for typed in [
            K_TEXT.to_lowercase(),
            K_TEXT.replace('-', " "),
            K_TEXT.replace('-', ""),
            format!("  {}\n", K_TEXT.replace('-', " - ")),
            K_TEXT.replacen('1', "l", 1),
            K_TEXT.replacen('1', "I", 1),
        ] {
            assert_eq!(
                RecoveryKey::parse(&typed).unwrap().expose(),
                &seq::<32>(0x60)
            );
        }
        assert_eq!(
            RecoveryKey::parse(
                "oooo5 OOOOa 0000f 0000m 0000h 0000y 0000v 0000d 00008 00007 00002 0000s 0000w"
            )
            .unwrap()
            .expose(),
            &[0u8; 32]
        );
    }

    /// A key copied from a document or a notes app: its dashes and spaces replaced by others
    /// that look alike, invisible characters added, or every character in its full-width
    /// form (stage 1 security review, finding F33).
    #[test]
    fn a_copied_key_with_other_dashes_and_spaces_parses() {
        let full_width: String = K_TEXT
            .chars()
            .map(|c| char::from_u32(u32::from(c) + 0xfee0).unwrap())
            .collect();
        let mut typed = vec![
            full_width,
            format!("\u{feff}{K_TEXT}"),
            K_TEXT.replace('-', "-\u{200b}"),
            K_TEXT.replace('-', "\u{ad}"),
        ];
        for other in [
            '\u{2010}', '\u{2011}', '\u{2012}', '\u{2013}', '\u{2014}', '\u{2212}', '\u{a0}',
            '\u{202f}', '\u{2009}', '\u{3000}', '\u{ff0d}',
        ] {
            typed.push(K_TEXT.replace('-', &other.to_string()));
        }
        for t in &typed {
            assert_eq!(
                RecoveryKey::parse(t).unwrap().expose(),
                &seq::<32>(0x60),
                "{:x?}",
                t.chars().map(u32::from).collect::<Vec<_>>()
            );
        }
        // A wrong group is still named, and anything else outside the alphabet still counts.
        assert!(matches!(
            RecoveryKey::parse(&K_TEXT.replace('-', "\u{2013}").replacen('C', "U", 1)),
            Err(Error::RecoveryKeyGroups { groups }) if groups == vec![1]
        ));
        assert!(matches!(
            RecoveryKey::parse(&K_TEXT.replace('-', "_")),
            Err(Error::RecoveryKeyLength)
        ));
    }

    #[test]
    fn one_wrong_character_names_its_group() {
        let clean: Vec<char> = K_TEXT.replace('-', "").chars().collect();
        for i in 0..65 {
            for c in "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
                .chars()
                .filter(|c| *c != clean[i])
            {
                let mut t = clean.clone();
                t[i] = c;
                assert!(matches!(
                    RecoveryKey::parse(&t.iter().collect::<String>()),
                    Err(Error::RecoveryKeyGroups { groups }) if groups == vec![(i / 5 + 1) as u8]
                ));
            }
        }
    }

    #[test]
    fn swapped_neighbours_and_swapped_groups_are_caught() {
        assert!(matches!(
            RecoveryKey::parse(&K_TEXT.replacen("C1GPG", "1CGPG", 1)),
            Err(Error::RecoveryKeyGroups { groups }) if groups == vec![1]
        ));
        assert!(matches!(
            RecoveryKey::parse(&K_TEXT.replacen("C1GPG-4RV4N", "4RV4N-C1GPG", 1)),
            Err(Error::RecoveryKeyGroups { groups }) if groups == vec![1, 2]
        ));
    }

    #[test]
    fn other_bad_input() {
        assert!(matches!(
            RecoveryKey::parse("C1GPG-4RV4N"),
            Err(Error::RecoveryKeyLength)
        ));
        assert!(matches!(
            RecoveryKey::parse(&K_TEXT.replacen('C', "U", 1)),
            Err(Error::RecoveryKeyGroups { groups }) if groups == vec![1]
        ));
        // H = 17: a padding bit is set
        assert!(matches!(
            RecoveryKey::parse(&K_TEXT.replace("FSZGQ", "FSZHN")),
            Err(Error::RecoveryKeyGroups { groups }) if groups == vec![13]
        ));
    }
}
