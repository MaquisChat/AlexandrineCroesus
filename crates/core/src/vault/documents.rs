//! Documents: one `age` file per document under `vault/`, encrypted to a random document key
//! that is kept inside the database (docs/design.md section 9.3).
//!
//! Task 1.6b writes only the document key; task 1.7 adds the store.

use age::secrecy::ExposeSecret;
use zeroize::Zeroizing;

/// The `secrets` row that holds the document key.
pub(crate) const DOCUMENT_KEY_NAME: &str = "document-key";

/// A new random document key: an `age` X25519 identity in its text form, 74 characters
/// starting `AGE-SECRET-KEY-`. The text is copied from `age`'s wiped buffer into a wiped buffer
/// of its exact size; the identity itself is wiped when it is dropped.
// age 0.13.0 marks x25519::Identity::generate as deprecated in favour of age::pq; X25519 is
// the format decided for this stage (docs/plans/stage-1-vault.md, decision 19).
#[allow(deprecated)]
pub(crate) fn new_document_key() -> Zeroizing<String> {
    let identity = age::x25519::Identity::generate();
    let text = identity.to_string();
    Zeroizing::new(text.expose_secret().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    // Not in the plan's list: pins the form the plan records ("seen with age 0.13.0").
    #[test]
    fn document_key_is_an_age_identity() {
        let key = new_document_key();
        assert_eq!(key.len(), 74);
        assert!(key.starts_with("AGE-SECRET-KEY-"));
        assert!(age::x25519::Identity::from_str(&key).is_ok());
        assert_ne!(*key, *new_document_key());
    }
}
