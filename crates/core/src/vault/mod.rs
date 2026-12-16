//! The encrypted vault (docs/plan.md section 5.4).

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

pub(crate) mod db; // settings.rs, log.rs and later stages' migrations reach it
pub mod fault;
pub(crate) mod fsutil;
mod header;
mod kdf;
mod passphrase;
mod recovery;
mod secret;
#[cfg(test)]
pub(crate) mod testkit;
mod wrap;

pub use header::HeaderSource;
pub use kdf::{KdfParams, calibrate};
pub use passphrase::{MIN_GUESSES_LOG10, Passphrase};
pub use recovery::RecoveryKey;

/// The header format this program writes and reads.
// The header (used outside tests from task 1.6a) is its first user; remove this when clippy
// reports the expectation unfulfilled.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "first used outside tests by tasks 1.6a and 1.6b")
)]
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

    /// The header's text: `"real"` or `"invented"`.
    pub(crate) fn text(self) -> &'static str {
        match self {
            VaultKind::Real => "real",
            VaultKind::Invented => "invented",
        }
    }

    /// The kind a header's text names, or `None` for any other text.
    pub(crate) fn from_text(text: &str) -> Option<VaultKind> {
        match text {
            "real" => Some(VaultKind::Real),
            "invented" => Some(VaultKind::Invented),
            _ => None,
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

/// Where a vault's files are. The caller chooses the root folder; the core never works it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultPaths {
    /// The root folder, kept without a trailing separator.
    root: PathBuf,
}

impl VaultPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into().components().collect(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `<root>/vault.json`
    pub fn header(&self) -> PathBuf {
        self.root.join("vault.json")
    }

    /// `<root>/croesus.db`
    pub fn database(&self) -> PathBuf {
        self.root.join("croesus.db")
    }

    /// `<root>/vault/`
    pub fn documents(&self) -> PathBuf {
        self.root.join("vault")
    }

    /// `<root>/vault.json.prev`, the header kept from before the last write.
    pub fn header_prev(&self) -> PathBuf {
        self.root.join("vault.json.prev")
    }

    /// `<root>/vault.json.new`, the header being written.
    pub fn header_new(&self) -> PathBuf {
        self.root.join("vault.json.new")
    }

    /// `<root>/vault.lock`
    pub fn lock_file(&self) -> PathBuf {
        self.root.join("vault.lock")
    }

    /// `<root>.snapshots`, beside the root.
    pub fn snapshots(&self) -> PathBuf {
        self.sibling(".snapshots")
    }

    /// The root path with `suffix` appended to its last component, e.g. `<root>.old`.
    pub(crate) fn sibling(&self, suffix: &str) -> PathBuf {
        let mut path = OsString::from(self.root.as_os_str());
        path.push(suffix);
        PathBuf::from(path)
    }
}
