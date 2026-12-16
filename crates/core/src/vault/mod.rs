//! The encrypted vault (docs/plan.md section 5.4).

use std::fmt;

mod kdf;
mod passphrase;
mod secret;
#[cfg(test)]
pub(crate) mod testkit;
mod wrap;

pub use kdf::{KdfParams, calibrate};
pub use passphrase::{MIN_GUESSES_LOG10, Passphrase};

/// The header format this program writes and reads.
#[expect(dead_code, reason = "first used by the header, task 1.3b")]
pub(crate) const FORMAT: u32 = 1;

/// Whether a vault holds real data or invented data. Development builds, the test server
/// and every test open only invented vaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultKind {
    Real,
    Invented,
}

impl VaultKind {
    /// The byte bound into both wrapped keys: 0x01 real, 0x02 invented.
    pub(crate) fn byte(self) -> u8 {
        match self {
            VaultKind::Real => 0x01,
            VaultKind::Invented => 0x02,
        }
    }
}

/// A vault's random identifier. Shown as 32 lower-case hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VaultId(pub(crate) [u8; 16]);

impl fmt::Display for VaultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&secret::to_hex(&self.0))
    }
}
