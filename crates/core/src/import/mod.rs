//! Bank files: types shared by the readers.
//!
//! A reader turns a file's bytes into raw records, which keep every original field, and one
//! reading per record, without touching the database. A file refused as a whole is an
//! `ImportFailure`, which names the stage, the code, the profile, the row and the shape of each
//! cell, and never a value from the file (docs/design.md section 9.9).

pub mod batch;
pub mod csv;
pub mod detect;
pub mod headings;
pub mod matcher;
pub mod normalise;
pub mod numbers;
pub mod ofx;
pub mod profile;
pub mod qif;
pub mod shape;

use crate::error::{Error, Result};

/// Why a row or a file needs the owner, e.g. `"amount.malformed"`: stable text that never
/// carries a value from the file.
pub type ReasonCode = &'static str;

/// The largest file a reader accepts, in bytes.
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;

/// Refuses a file of more than `MAX_FILE_BYTES` before anything reads it:
/// `import.too_large`, stage `file.size`.
pub(crate) fn check_size(len: usize) -> Result<()> {
    if len > MAX_FILE_BYTES {
        return Err(ImportFailure::new("file.size", "import.too_large").into_error());
    }
    Ok(())
}

/// One record as the file wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRecord {
    /// The 1-based line (CSV) or record (OFX, QIF) number.
    pub row: u32,
    /// Every original field, in order: (heading or tag, text).
    pub fields: Vec<(String, String)>,
}

/// A record read into the ledger's terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRow {
    pub row: u32,
    pub posted_date: ::time::Date,
    pub transaction_date: Option<::time::Date>,
    /// Positive raises the account's balance, negative lowers it.
    pub amount_minor: i64,
    pub description: String,
    pub source_id: Option<String>,
}

/// One record's reading: a row, or the reason it goes to the review queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowReading {
    Parsed(ParsedRow),
    NeedsReview { row: u32, reason: ReasonCode },
}

/// A whole file, read. `raw` and `rows` have the same length and order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFile {
    pub profile_id: String,
    /// Whether the file's own identifiers can be trusted to name a transaction.
    pub stable_ids: bool,
    pub raw: Vec<RawRecord>,
    pub rows: Vec<RowReading>,
    /// The balance the file states and its date (OFX); `None` for CSV and QIF.
    pub closing_balance: Option<(::time::Date, i64)>,
    /// The last four characters of the account number the file states (OFX).
    pub account_last4: Option<String>,
}

/// What a cell holds, judged from its characters' classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Empty,
    Number,
    Date,
    Text,
}

/// A cell's kind and shape, which hold no value (`shape::shape`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldShape {
    /// The cell's place on its line or in its record, from 0.
    pub index: usize,
    pub kind: FieldKind,
    pub shape: String,
}

/// Why a file was refused as a whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFailure {
    /// One of `file.size`, `file.decode`, `csv.rows`, `ofx.header`, `ofx.markup`,
    /// `ofx.statement`, `ofx.rows`, `qif.type`, `qif.records`, `import.account`.
    pub stage: &'static str,
    /// The error code, e.g. `import.csv.date`.
    pub code: &'static str,
    /// The id of the profile that read the file: a built-in id or a mapping's
    /// `mapping-<hex>`, never text the owner typed.
    pub profile_id: Option<String>,
    pub row: Option<u32>,
    /// The shape of every cell of the row that failed.
    pub fields: Vec<FieldShape>,
}

/// The lower-case hex SHA-256 of `bytes`.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let digest = sha2::Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for &byte in digest.iter() {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

impl ImportFailure {
    /// A failure with no profile, row or fields.
    pub(crate) fn new(stage: &'static str, code: &'static str) -> ImportFailure {
        ImportFailure {
            stage,
            code,
            profile_id: None,
            row: None,
            fields: Vec::new(),
        }
    }

    pub(crate) fn into_error(self) -> Error {
        Error::ImportFailed(Box::new(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_limit_is_checked_before_reading() {
        check_size(MAX_FILE_BYTES).unwrap();
        let err = check_size(MAX_FILE_BYTES + 1).unwrap_err();
        assert_eq!(
            (err.code(), err.import_failure().unwrap().stage),
            ("import.too_large", "file.size")
        );
    }
}
