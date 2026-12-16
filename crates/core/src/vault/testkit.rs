//! Shared test values and helpers (test builds only).

/// Invented passphrases; each scores 19.27 in `zxcvbn` 3.1.1.
pub const P1: &str = "invented fixture passphrase only";
pub const P2: &str = "second invented passphrase here";
pub const P3: &str = "a third invented passphrase now";

/// The bytes `start, start + 1, start + 2, …` (wrapping), as many as `N`.
pub fn seq<const N: usize>(start: u8) -> [u8; N] {
    let mut out = [0; N];
    let mut next = start;
    for byte in &mut out {
        *byte = next;
        next = next.wrapping_add(1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seq_counts_up_from_its_start() {
        assert_eq!(seq::<4>(0x10), [0x10, 0x11, 0x12, 0x13]);
        assert_eq!(seq::<3>(0xfe), [0xfe, 0xff, 0x00]);
    }
}
