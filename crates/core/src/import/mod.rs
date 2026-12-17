//! Bank files: types shared by the readers.

pub mod numbers;

/// Why a row or a file needs the owner, e.g. `"amount.malformed"`: stable text that never
/// carries a value from the file.
pub type ReasonCode = &'static str;
