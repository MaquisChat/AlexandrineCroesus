//! Fixed-size secret bytes that are wiped on drop, the operating system's randomness, and hex.

use std::fmt;

use rand::TryRng;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Error, Result};

/// `N` secret bytes. Wiped on drop, not `Clone`, and `Debug` prints no byte.
///
/// The bytes live in one heap buffer that is allocated holding zeros and filled in place, so
/// moving a `SecretBytes` (or a session or recovery key that holds one) copies only the
/// buffer's address and leaves no copy of the key behind; the drop wipes the one buffer
/// (added by the stage 1 security review, finding F5).
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SecretBytes<const N: usize>(HeapBytes<N>);

/// The heap buffer of a `SecretBytes`. Its `Zeroize` wipes the buffer in place (the array's
/// own `Zeroize`, volatile writes); the `Drop` that calls it is the one `SecretBytes` derives.
struct HeapBytes<const N: usize>(Box<[u8; N]>);

impl<const N: usize> Zeroize for HeapBytes<N> {
    fn zeroize(&mut self) {
        self.0.as_mut().zeroize();
    }
}

impl<const N: usize> SecretBytes<N> {
    /// A buffer of `N` zero bytes on the heap.
    fn zeroed() -> Self {
        Self(HeapBytes(Box::new([0; N])))
    }

    /// `N` bytes from the operating system, written straight into the wiped buffer.
    pub(crate) fn random() -> Result<Self> {
        let mut secret = Self::zeroed();
        fill_random(secret.0.0.as_mut())?;
        Ok(secret)
    }

    /// Takes the array by value: the caller's copy is not wiped (this function's own copy is).
    /// Code that makes a key copies it from a wiped buffer with `from_slice` instead.
    pub(crate) fn from_array(mut b: [u8; N]) -> Self {
        let mut secret = Self::zeroed();
        secret.0.0.copy_from_slice(&b);
        b.zeroize();
        secret
    }

    /// A copy of exactly `N` bytes, written straight into the wiped buffer; `None` for any
    /// other length.
    pub(crate) fn from_slice(b: &[u8]) -> Option<Self> {
        if b.len() != N {
            return None;
        }
        let mut secret = Self::zeroed();
        secret.0.0.copy_from_slice(b);
        Some(secret)
    }

    pub(crate) fn expose(&self) -> &[u8; N] {
        &self.0.0
    }
}

impl<const N: usize> fmt::Debug for SecretBytes<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretBytes<{N}>(..)")
    }
}

/// `N` bytes from the operating system's randomness (`rand::rngs::SysRng`).
pub(crate) fn random_array<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0; N];
    fill_random(&mut out)?;
    Ok(out)
}

fn fill_random(out: &mut [u8]) -> Result<()> {
    rand::rngs::SysRng
        .try_fill_bytes(out)
        .map_err(|_| Error::Random)
}

/// Lower-case hex.
pub(crate) fn to_hex(b: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(b.len() * 2);
    for &byte in b {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

/// The bytes of lower-case hex of even length; anything else is `None`.
pub(crate) fn from_hex(s: &str) -> Option<Vec<u8>> {
    fn digit(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        }
    }
    let s = s.as_bytes();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    s.chunks_exact(2)
        .map(|pair| Some((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_types_are_wiped_on_drop() {
        fn wiped<T: zeroize::ZeroizeOnDrop>() {}
        wiped::<SecretBytes<32>>();
        wiped::<crate::vault::passphrase::Passphrase>();
        wiped::<crate::vault::recovery::RecoveryKey>();
    }

    // The marker above comes from `#[derive(Zeroize, ZeroizeOnDrop)]`, whose `Drop` runs the
    // same per-field wiping as `zeroize()`; this checks that wiping clears every byte.
    #[test]
    fn wiping_clears_every_secret_type() {
        use crate::vault::passphrase::Passphrase;
        use crate::vault::recovery::RecoveryKey;
        use crate::vault::testkit::P1;
        let mut s = SecretBytes::from_array([0xab; 32]);
        s.zeroize();
        assert_eq!(s.expose(), &[0; 32]);
        let mut p = Passphrase::new(P1);
        p.zeroize();
        assert!(p.expose().is_empty());
        let mut k = RecoveryKey::from_bytes([0xab; 32]);
        k.zeroize();
        assert_eq!(k.expose(), &[0; 32]);
    }

    #[test]
    fn from_slice_takes_exactly_n_bytes() {
        assert_eq!(
            SecretBytes::<4>::from_slice(&[1, 2, 3, 4])
                .unwrap()
                .expose(),
            &[1, 2, 3, 4]
        );
        assert!(SecretBytes::<4>::from_slice(&[1, 2, 3]).is_none());
        assert!(SecretBytes::<4>::from_slice(&[0; 5]).is_none());
    }

    // Added by the stage 1 security review (finding F5): a session, a recovery key or a key is
    // moved as a matter of course (returned, boxed, put in a tuple), and a move must not leave
    // a copy of the key behind that `lock` and the drop never wipe. The bytes live in one heap
    // buffer, so a move copies only its address.
    #[test]
    fn moving_a_secret_copies_no_key_byte() {
        assert_eq!(
            std::mem::size_of::<SecretBytes<32>>(),
            std::mem::size_of::<usize>()
        );
        let secret = SecretBytes::<32>::random().unwrap();
        let at = secret.expose().as_ptr();
        let moved = Box::new(secret);
        assert_eq!(moved.expose().as_ptr(), at);
        let key = crate::vault::recovery::RecoveryKey::from_bytes([0xab; 32]);
        let at = key.expose().as_ptr();
        let moved = Box::new(key);
        assert_eq!(moved.expose().as_ptr(), at);
    }

    #[test]
    fn debug_shows_no_bytes() {
        assert_eq!(
            format!("{:?}", SecretBytes::from_array([0xab; 32])),
            "SecretBytes<32>(..)"
        );
    }

    #[test]
    fn random_values_differ() {
        assert_ne!(random_array::<32>().unwrap(), random_array::<32>().unwrap());
    }

    #[test]
    fn random_secrets_differ() {
        let (a, b) = (
            SecretBytes::<32>::random().unwrap(),
            SecretBytes::<32>::random().unwrap(),
        );
        assert_ne!(a.expose(), b.expose());
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(to_hex(&[0x00, 0xab, 0xff]), "00abff");
        assert_eq!(from_hex("00abff"), Some(vec![0x00, 0xab, 0xff]));
        for bad in ["0", "0g", "AB"] {
            assert_eq!(from_hex(bad), None);
        }
    }
}
