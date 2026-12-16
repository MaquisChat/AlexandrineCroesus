//! The encrypted vault (docs/plan.md section 5.4).

mod kdf;
mod passphrase;
mod secret;
#[cfg(test)]
pub(crate) mod testkit;

pub use kdf::{KdfParams, calibrate};
pub use passphrase::{MIN_GUESSES_LOG10, Passphrase};
