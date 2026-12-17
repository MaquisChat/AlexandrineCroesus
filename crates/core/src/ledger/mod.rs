//! The ledger: institutions, accounts, transactions and their splits, and the rules between
//! them (docs/design.md section 12; docs/plan.md section 5.5; stage 2 plan, task 2.2).
//!
//! `transactions` is the only code that writes transactions and splits; `review` holds the review
//! queue (task 2.9a). The database refuses three changes itself (its triggers, migration
//! `0002`): a changed original description, a split moved to another transaction, and the
//! deletion of a transaction's last split.
//! `check_invariants` looks for what the database cannot refuse alone. Every `rusqlite` error in
//! the ledger goes through `transactions::from_sqlite`.

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};

use crate::money::Currency;

pub mod accounts;
pub mod invariants;
pub mod transactions;

pub use invariants::{InvariantReport, check_invariants, verify};

/// A row id type: the table's `INTEGER PRIMARY KEY`, stored and read as that whole number.
macro_rules! row_id {
    ($($(#[$doc:meta])* $name:ident;)*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub i64);

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(ToSqlOutput::from(self.0))
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                i64::column_result(value).map($name)
            }
        }
    )*};
}

row_id! {
    /// A row of `institutions`.
    InstitutionId;
    /// A row of `accounts`.
    AccountId;
    /// A row of `transactions`.
    TransactionId;
    /// A row of `splits`.
    SplitId;
    /// A row of `categories`.
    CategoryId;
    /// A row of `import_batches`.
    BatchId;
    /// A row of the review queue (task 2.9a).
    ReviewId;
}

/// A field-less enum stored as fixed text: `as_str` gives the text, `from_stored` reads it
/// back, and the database binds and reads it as that text. Text that is not one of the listed
/// values reads as `FromSqlError::InvalidType`, which `from_sqlite` turns into
/// `database.failed code=-1`; nothing of the text is kept.
macro_rules! stored_text {
    ($name:ident { $($variant:ident => $text:literal,)* }) => {
        impl $name {
            /// The text the database stores.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)*
                }
            }

            /// The value stored as `text`, or `None` for any other text.
            pub fn from_stored(text: &str) -> Option<$name> {
                match text {
                    $($text => Some($name::$variant),)*
                    _ => None,
                }
            }
        }

        // Full paths, so that a child module (`review`) can use the macro with no imports.
        impl ::rusqlite::types::ToSql for $name {
            fn to_sql(&self) -> ::rusqlite::Result<::rusqlite::types::ToSqlOutput<'_>> {
                Ok(::rusqlite::types::ToSqlOutput::from(self.as_str()))
            }
        }

        impl ::rusqlite::types::FromSql for $name {
            fn column_result(
                value: ::rusqlite::types::ValueRef<'_>,
            ) -> ::rusqlite::types::FromSqlResult<Self> {
                $name::from_stored(value.as_str()?)
                    .ok_or(::rusqlite::types::FromSqlError::InvalidType)
            }
        }
    };
}

// Declared after `stored_text!`, which it uses.
pub mod review;

/// A currency is stored as its ISO 4217 code, `"USD"` or `"EUR"`; any other text reads as
/// `FromSqlError::InvalidType`.
impl ToSql for Currency {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.code()))
    }
}

impl FromSql for Currency {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Currency::from_code(value.as_str()?).map_err(|_| FromSqlError::InvalidType)
    }
}

/// The country an institution or account is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Country {
    Us,
    Fr,
}

stored_text!(Country {
    Us => "US",
    Fr => "FR",
});

/// What kind of account it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountType {
    Checking,
    Savings,
    Card,
    Cash,
    Loan,
    Investment,
    Other,
}

stored_text!(AccountType {
    Checking => "checking",
    Savings => "savings",
    Card => "card",
    Cash => "cash",
    Loan => "loan",
    Investment => "investment",
    Other => "other",
});

/// Whether the bank has settled a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Posted,
}

stored_text!(Status {
    Pending => "pending",
    Posted => "posted",
});

/// Where a transaction came from: a bank file, the owner's hand, or a bank connection
/// (stage 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    File,
    Manual,
    Connection,
}

stored_text!(SourceKind {
    File => "file",
    Manual => "manual",
    Connection => "connection",
});

/// The two categories every vault has from migration `0002` on. They are found by their
/// `system_key`, not their name, which the owner may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemCategory {
    Uncategorised,
    Transfer,
}

impl SystemCategory {
    /// The row's `system_key`: `"uncategorised"` or `"transfer"`.
    pub fn key(self) -> &'static str {
        match self {
            SystemCategory::Uncategorised => "uncategorised",
            SystemCategory::Transfer => "transfer",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_texts_round_trip_and_match_the_table_checks() {
        for (country, text) in [(Country::Us, "US"), (Country::Fr, "FR")] {
            assert_eq!(
                (country.as_str(), Country::from_stored(text)),
                (text, Some(country))
            );
        }
        let kinds = [
            AccountType::Checking,
            AccountType::Savings,
            AccountType::Card,
            AccountType::Cash,
            AccountType::Loan,
            AccountType::Investment,
            AccountType::Other,
        ];
        let texts: Vec<&str> = kinds.iter().map(|k| k.as_str()).collect();
        assert_eq!(
            texts,
            [
                "checking",
                "savings",
                "card",
                "cash",
                "loan",
                "investment",
                "other"
            ]
        );
        for kind in kinds {
            assert_eq!(AccountType::from_stored(kind.as_str()), Some(kind));
        }
        for status in [Status::Pending, Status::Posted] {
            assert_eq!(Status::from_stored(status.as_str()), Some(status));
        }
        for source in [SourceKind::File, SourceKind::Manual, SourceKind::Connection] {
            assert_eq!(SourceKind::from_stored(source.as_str()), Some(source));
        }
        assert_eq!(
            (
                SystemCategory::Uncategorised.key(),
                SystemCategory::Transfer.key()
            ),
            ("uncategorised", "transfer")
        );
        // Only the exact stored text reads back.
        assert_eq!(Country::from_stored("us"), None);
        assert_eq!(Status::from_stored("Posted"), None);
    }
}
