//! The error type of docs/plan.md section 5.3.
//!
//! Every variant carries only static names, numbers and an `std::io::ErrorKind`:
//! never a path, an operating-system message, SQL text, an amount or a secret.
//! `Display` prints the code, then ` name=value` for each field.
//! There is no `From<std::io::Error>`: each call site maps the error itself and names its `op`.

/// The result type of every fallible function in the core.
pub type Result<T> = std::result::Result<T, Error>;

/// One variant per failure a caller can act on. `code()` is stable.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A typed passphrase scores below the strength floor.
    #[error("vault.passphrase_too_weak")]
    PassphraseTooWeak,
    /// A hashing setting is below the floor or above the ceiling.
    #[error("vault.kdf_out_of_range field={field}")]
    KdfOutOfRange { field: &'static str },
    /// The Argon2 library itself failed.
    #[error("vault.kdf_failed")]
    KdfFailed,
    /// There is no vault in the folder.
    #[error("vault.not_found")]
    NotFound,
    /// There is already a vault in the folder.
    #[error("vault.already_exists")]
    AlreadyExists,
    /// The folder holds something other than a vault.
    #[error("vault.folder_not_empty")]
    FolderNotEmpty,
    /// The vault's folder cannot be used as named: `link`, it or a folder the swap names beside
    /// it is a symbolic link (added by the stage 1 security review, findings F19 and F26);
    /// `name`, its last part is not a name, such as `.` (findings F25 and F30).
    #[error("vault.folder_unusable reason={reason}")]
    FolderUnusable { reason: &'static str },
    /// The vault's folder holds a file or folder that is not the vault's own, which a rotation
    /// would discard with the old folder; nothing has been changed (added by the stage 1
    /// security review, finding F18). No field: such a name is the owner's.
    #[error("vault.folder_holds_other_files")]
    FolderHoldsOtherFiles,
    /// The header file cannot be read; `field` names the first bad field.
    #[error("vault.header_corrupt field={field}")]
    HeaderCorrupt { field: &'static str },
    /// The header was written by a later format.
    #[error("vault.unsupported_format")]
    UnsupportedFormat,
    /// The header check does not match after unwrapping.
    #[error("vault.header_tampered")]
    HeaderTampered,
    #[error("vault.wrong_passphrase")]
    WrongPassphrase,
    #[error("vault.wrong_recovery_key")]
    WrongRecoveryKey,
    /// A recovery key with the wrong number of characters.
    #[error("vault.recovery_key_length")]
    RecoveryKeyLength,
    /// The recovery key groups (numbered from 1) whose check character does not fit.
    #[error("vault.recovery_key_groups groups={}", join_numbers(.groups))]
    RecoveryKeyGroups { groups: Vec<u8> },
    /// The database holds another vault identifier than the header.
    #[error("vault.header_database_mismatch")]
    HeaderDatabaseMismatch,
    /// The database was upgraded by a later version of the app.
    #[error("vault.database_too_new")]
    DatabaseTooNew,
    /// An upgrade was refused because its backup could not be taken.
    #[error("vault.upgrade_needs_backup")]
    UpgradeNeedsBackup,
    /// Another program holds the vault.
    #[error("vault.in_use")]
    InUse,
    /// A development build was asked to open a real vault.
    #[error("vault.real_vault_in_dev_build")]
    RealVaultInDevBuild,
    /// An interrupted swap left a state the repair cannot decide on, or a folder the swap
    /// names that it did not make; `folder` names it: `root`, `old`, `rotating` or `trash` (the
    /// field was added by the stage 1 security review, finding F29).
    #[error("vault.repair_unclear folder={folder}")]
    RepairUnclear { folder: &'static str },
    #[error("vault.reauth_required")]
    ReauthRequired,
    #[error("vault.reauth_expired")]
    ReauthExpired,
    #[error("settings.out_of_range key={key}")]
    SettingOutOfRange { key: &'static str },
    #[error("document.too_large")]
    DocumentTooLarge,
    #[error("document.not_found")]
    DocumentNotFound,
    #[error("document.corrupt")]
    DocumentCorrupt,
    #[error("backup.invalid reason={reason}")]
    BackupInvalid { reason: &'static str },
    #[error("backup.already_exists")]
    BackupExists,
    #[error("backup.other_vault")]
    BackupOtherVault,
    /// Arithmetic on amounts would leave the range of a 64-bit whole number.
    #[error("money.overflow")]
    AmountOverflow,
    /// Two amounts in different currencies were combined.
    #[error("money.currency_mismatch")]
    CurrencyMismatch,
    /// A currency code other than `USD` and `EUR`. No field: the code may come from a file.
    #[error("money.unknown_currency")]
    UnknownCurrency,
    /// Date text that is not a real date in the form asked for. No field: the text may come
    /// from a file.
    #[error("time.invalid_date")]
    InvalidDate,
    /// An institution of that name is already stored with the other country.
    #[error("ledger.institution_country")]
    InstitutionCountry,
    /// A transaction was to be written with no split.
    #[error("ledger.no_splits")]
    NoSplits,
    /// The splits do not add up to the transaction's amount.
    #[error("ledger.split_sum")]
    SplitSum,
    /// The database refused a change to a transaction's original description (its trigger).
    #[error("ledger.original_description_fixed")]
    OriginalDescriptionFixed,
    /// The database refused to move a split to another transaction (its trigger).
    #[error("ledger.split_transaction_fixed")]
    SplitTransactionFixed,
    /// The database refused to delete a transaction's last split (its trigger).
    #[error("ledger.last_split")]
    LastSplit,
    /// An account number of more than four characters, or an empty one: only the last four
    /// are kept. No field: the text is the owner's.
    #[error("ledger.account_number")]
    AccountNumber,
    /// A settling account given for an account that is not a card, or in another currency.
    #[error("ledger.deferred_card")]
    DeferredCard,
    #[error("ledger.account_not_found")]
    AccountNotFound,
    #[error("ledger.transaction_not_found")]
    TransactionNotFound,
    /// A file was to be imported into an account that is closed.
    #[error("ledger.account_closed")]
    AccountClosed,
    /// No open review item has that id: there is none, or it has been answered.
    #[error("review.not_found")]
    ReviewNotFound,
    /// The answer does not fit the review item: its kind does not take it, or the rows it names
    /// no longer allow it.
    #[error("review.resolution_not_allowed")]
    ResolutionNotAllowed,
    /// No import batch has that id.
    #[error("import.batch_not_found")]
    BatchNotFound,
    /// The import batch has already been undone.
    #[error("import.already_undone")]
    BatchAlreadyUndone,
    /// A later import batch, not undone, changed a row this batch created or changed; `by` is
    /// the earliest such batch, which has to be undone first.
    #[error("import.undo_blocked by={}", .by.0)]
    UndoBlocked { by: crate::ledger::BatchId },
    /// `edited` rows this batch created were changed after the import; the undo needs the
    /// owner's confirmation, since it throws those changes away.
    #[error("import.undo_needs_confirmation edited={edited}")]
    UndoNeedsConfirmation { edited: u32 },
    /// The ledger rules do not hold; the report names the transactions by id only.
    #[error("ledger.invariant")]
    InvariantBroken(crate::ledger::InvariantReport),
    /// An import profile that cannot be used; `field` names the first bad field, `toml` when
    /// the text itself is refused. The library's message is dropped: it may quote the text.
    #[error("import.profile_invalid field={field}")]
    ProfileInvalid { field: &'static str },
    /// A bank file that is refused as a whole. The failure carries its code, the stage, the
    /// profile's id, the row number and the shape of each cell: never a value from the file.
    #[error("{code} stage={stage}", code = .0.code, stage = .0.stage)]
    ImportFailed(Box<crate::import::ImportFailure>),
    /// The operating system's randomness failed.
    #[error("system.random_unavailable")]
    Random,
    /// SQLite's extended result code, or -1 "not from SQLite", -2 "a setting differs",
    /// -3 "integrity check".
    #[error("database.failed code={code}")]
    Database { code: i32 },
    /// A file operation failed; `op` names it, `kind` prints as its Rust name.
    #[error("io.failed op={op} kind={kind:?}")]
    Io {
        op: &'static str,
        kind: std::io::ErrorKind,
    },
    /// A failure point armed by a test (debug builds only).
    #[error("test.injected_fault point={point}")]
    InjectedFault { point: &'static str },
}

impl Error {
    /// The stable code, e.g. `"vault.wrong_passphrase"`.
    pub fn code(&self) -> &'static str {
        match self {
            Error::PassphraseTooWeak => "vault.passphrase_too_weak",
            Error::KdfOutOfRange { .. } => "vault.kdf_out_of_range",
            Error::KdfFailed => "vault.kdf_failed",
            Error::NotFound => "vault.not_found",
            Error::AlreadyExists => "vault.already_exists",
            Error::FolderNotEmpty => "vault.folder_not_empty",
            Error::FolderUnusable { .. } => "vault.folder_unusable",
            Error::FolderHoldsOtherFiles => "vault.folder_holds_other_files",
            Error::HeaderCorrupt { .. } => "vault.header_corrupt",
            Error::UnsupportedFormat => "vault.unsupported_format",
            Error::HeaderTampered => "vault.header_tampered",
            Error::WrongPassphrase => "vault.wrong_passphrase",
            Error::WrongRecoveryKey => "vault.wrong_recovery_key",
            Error::RecoveryKeyLength => "vault.recovery_key_length",
            Error::RecoveryKeyGroups { .. } => "vault.recovery_key_groups",
            Error::HeaderDatabaseMismatch => "vault.header_database_mismatch",
            Error::DatabaseTooNew => "vault.database_too_new",
            Error::UpgradeNeedsBackup => "vault.upgrade_needs_backup",
            Error::InUse => "vault.in_use",
            Error::RealVaultInDevBuild => "vault.real_vault_in_dev_build",
            Error::RepairUnclear { .. } => "vault.repair_unclear",
            Error::ReauthRequired => "vault.reauth_required",
            Error::ReauthExpired => "vault.reauth_expired",
            Error::SettingOutOfRange { .. } => "settings.out_of_range",
            Error::DocumentTooLarge => "document.too_large",
            Error::DocumentNotFound => "document.not_found",
            Error::DocumentCorrupt => "document.corrupt",
            Error::BackupInvalid { .. } => "backup.invalid",
            Error::BackupExists => "backup.already_exists",
            Error::BackupOtherVault => "backup.other_vault",
            Error::AmountOverflow => "money.overflow",
            Error::CurrencyMismatch => "money.currency_mismatch",
            Error::UnknownCurrency => "money.unknown_currency",
            Error::InvalidDate => "time.invalid_date",
            Error::InstitutionCountry => "ledger.institution_country",
            Error::NoSplits => "ledger.no_splits",
            Error::SplitSum => "ledger.split_sum",
            Error::OriginalDescriptionFixed => "ledger.original_description_fixed",
            Error::SplitTransactionFixed => "ledger.split_transaction_fixed",
            Error::LastSplit => "ledger.last_split",
            Error::AccountNumber => "ledger.account_number",
            Error::DeferredCard => "ledger.deferred_card",
            Error::AccountNotFound => "ledger.account_not_found",
            Error::TransactionNotFound => "ledger.transaction_not_found",
            Error::AccountClosed => "ledger.account_closed",
            Error::ReviewNotFound => "review.not_found",
            Error::ResolutionNotAllowed => "review.resolution_not_allowed",
            Error::BatchNotFound => "import.batch_not_found",
            Error::BatchAlreadyUndone => "import.already_undone",
            Error::UndoBlocked { .. } => "import.undo_blocked",
            Error::UndoNeedsConfirmation { .. } => "import.undo_needs_confirmation",
            Error::InvariantBroken(_) => "ledger.invariant",
            Error::ProfileInvalid { .. } => "import.profile_invalid",
            Error::ImportFailed(failure) => failure.code,
            Error::Random => "system.random_unavailable",
            Error::Database { .. } => "database.failed",
            Error::Io { .. } => "io.failed",
            Error::InjectedFault { .. } => "test.injected_fault",
        }
    }
}

impl Error {
    /// What an import failure says about the file, for the safe diagnostic; `None` for any
    /// other error.
    pub fn import_failure(&self) -> Option<&crate::import::ImportFailure> {
        match self {
            Error::ImportFailed(failure) => Some(failure),
            _ => None,
        }
    }
}

/// `[3, 7]` prints as `3,7`.
fn join_numbers(numbers: &[u8]) -> String {
    numbers
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn display_is_code_and_field_names_only() {
        assert_eq!(Error::WrongPassphrase.to_string(), "vault.wrong_passphrase");
        // Stage 2, task 2.4: an import failure prints its code and stage, never the profile,
        // the row or the shapes it carries.
        let import = Error::ImportFailed(Box::new(crate::import::ImportFailure {
            stage: "csv.rows",
            code: "import.csv.date",
            profile_id: Some("inv-us-checking".to_string()),
            row: Some(7),
            fields: vec![crate::import::FieldShape {
                index: 0,
                kind: crate::import::FieldKind::Date,
                shape: "dd/dd/dddd".to_string(),
            }],
        }));
        assert_eq!(
            (import.code(), import.to_string()),
            (
                "import.csv.date",
                "import.csv.date stage=csv.rows".to_string()
            )
        );
        assert_eq!(import.import_failure().unwrap().row, Some(7));
        assert!(Error::WrongPassphrase.import_failure().is_none());
        assert_eq!(
            Error::ProfileInvalid {
                field: "amount.kind"
            }
            .to_string(),
            "import.profile_invalid field=amount.kind"
        );
        // Added by the stage 1 security review (finding F18, reopened): no field, so that no
        // name of the owner's files can reach the text.
        assert_eq!(
            (
                Error::FolderHoldsOtherFiles.code(),
                Error::FolderHoldsOtherFiles.to_string()
            ),
            (
                "vault.folder_holds_other_files",
                "vault.folder_holds_other_files".to_string()
            )
        );
        assert_eq!(
            Error::KdfOutOfRange {
                field: "memory_kib"
            }
            .to_string(),
            "vault.kdf_out_of_range field=memory_kib"
        );
        assert_eq!(
            Error::RecoveryKeyGroups { groups: vec![3, 7] }.to_string(),
            "vault.recovery_key_groups groups=3,7"
        );
        assert_eq!(
            Error::Database { code: 26 }.to_string(),
            "database.failed code=26"
        );
        // Stage 2, task 2.9b: an undo names the blocking batch and the number of edited rows.
        assert_eq!(
            Error::UndoBlocked {
                by: crate::ledger::BatchId(3)
            }
            .to_string(),
            "import.undo_blocked by=3"
        );
        assert_eq!(
            Error::UndoNeedsConfirmation { edited: 2 }.to_string(),
            "import.undo_needs_confirmation edited=2"
        );
        let io = Error::Io {
            op: "rename",
            kind: std::io::ErrorKind::NotFound,
        };
        assert_eq!(
            (io.code(), io.to_string()),
            ("io.failed", "io.failed op=rename kind=NotFound".to_string())
        );
    }

    /// One value of every variant.
    fn every_variant() -> Vec<Error> {
        vec![
            Error::PassphraseTooWeak,
            Error::KdfOutOfRange {
                field: "memory_kib",
            },
            Error::KdfFailed,
            Error::NotFound,
            Error::AlreadyExists,
            Error::FolderNotEmpty,
            Error::FolderUnusable { reason: "link" },
            Error::FolderHoldsOtherFiles,
            Error::HeaderCorrupt { field: "format" },
            Error::UnsupportedFormat,
            Error::HeaderTampered,
            Error::WrongPassphrase,
            Error::WrongRecoveryKey,
            Error::RecoveryKeyLength,
            Error::RecoveryKeyGroups { groups: vec![1] },
            Error::HeaderDatabaseMismatch,
            Error::DatabaseTooNew,
            Error::UpgradeNeedsBackup,
            Error::InUse,
            Error::RealVaultInDevBuild,
            Error::RepairUnclear { folder: "old" },
            Error::ReauthRequired,
            Error::ReauthExpired,
            Error::SettingOutOfRange {
                key: "idle_lock_minutes",
            },
            Error::DocumentTooLarge,
            Error::DocumentNotFound,
            Error::DocumentCorrupt,
            Error::BackupInvalid { reason: "manifest" },
            Error::BackupExists,
            Error::BackupOtherVault,
            Error::AmountOverflow,
            Error::CurrencyMismatch,
            Error::UnknownCurrency,
            Error::InvalidDate,
            Error::InstitutionCountry,
            Error::NoSplits,
            Error::SplitSum,
            Error::OriginalDescriptionFixed,
            Error::SplitTransactionFixed,
            Error::LastSplit,
            Error::AccountNumber,
            Error::DeferredCard,
            Error::AccountNotFound,
            Error::TransactionNotFound,
            Error::AccountClosed,
            Error::ReviewNotFound,
            Error::ResolutionNotAllowed,
            Error::BatchNotFound,
            Error::BatchAlreadyUndone,
            Error::UndoBlocked {
                by: crate::ledger::BatchId(2),
            },
            Error::UndoNeedsConfirmation { edited: 1 },
            Error::InvariantBroken(crate::ledger::InvariantReport::default()),
            Error::ProfileInvalid { field: "toml" },
            Error::ImportFailed(Box::new(crate::import::ImportFailure {
                stage: "file.size",
                code: "import.too_large",
                profile_id: None,
                row: None,
                fields: Vec::new(),
            })),
            Error::Random,
            Error::Database { code: -1 },
            Error::Io {
                op: "rename",
                kind: std::io::ErrorKind::NotFound,
            },
            Error::InjectedFault {
                point: "header.before_rename",
            },
        ]
    }

    #[test]
    fn codes_are_unique() {
        let codes: BTreeSet<&'static str> = every_variant().iter().map(Error::code).collect();
        assert_eq!(codes.len(), 58);
    }

    #[test]
    fn display_starts_with_the_code() {
        for e in every_variant() {
            let text = e.to_string();
            let rest = text.strip_prefix(e.code()).unwrap();
            assert!(rest.is_empty() || rest.starts_with(' '), "{text}");
        }
    }
}
