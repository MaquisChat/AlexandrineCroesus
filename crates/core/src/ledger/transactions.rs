//! The only writer of transactions and splits (stage 2 plan, task 2.2).
//!
//! Every transaction has at least one split, and its splits add up to its amount (docs/design.md
//! section 12). `insert` and `set_splits` check both before they write anything, and write
//! inside a savepoint of the caller's database transaction, so a write that fails part way
//! leaves that transaction as it was.

use rusqlite::{OptionalExtension, params};

use super::{
    AccountId, BatchId, CategoryId, SourceKind, SplitId, Status, SystemCategory, TransactionId,
};
use crate::error::{Error, Result};
use crate::money::checked_sum;
use crate::time::date_to_text;
use crate::vault::db::map_sqlite;

/// A transaction to write. `at` is the instant written as both `created_at` and `updated_at`,
/// in the form of `time::now_utc_text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTransaction {
    pub account: AccountId,
    pub posted_date: time::Date,
    pub transaction_date: Option<time::Date>,
    pub amount_minor: i64,
    pub original_description: String,
    pub cleaned_description: String,
    pub status: Status,
    pub source_kind: SourceKind,
    pub source_id: Option<String>,
    pub fingerprint: String,
    pub fingerprint_ordinal: u32,
    pub batch: Option<BatchId>,
    pub at: String,
}

/// One split of a transaction: an amount in one category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSplit {
    pub category: CategoryId,
    pub amount_minor: i64,
    pub note: Option<String>,
}

/// Writes `new` with `splits` and returns its id. No split is `ledger.no_splits`; splits that do
/// not add up to `new.amount_minor` are `ledger.split_sum` (`money.overflow` when their sum does
/// not fit); in both cases nothing is written.
pub fn insert(
    tx: &rusqlite::Transaction<'_>,
    new: &NewTransaction,
    splits: &[NewSplit],
) -> Result<TransactionId> {
    check_splits(new.amount_minor, splits)?;
    all_or_nothing(tx, || {
        tx.execute(
            "INSERT INTO transactions (account_id, posted_date, transaction_date, amount_minor, \
             original_description, cleaned_description, status, source_kind, source_id, \
             fingerprint, fingerprint_ordinal, import_batch_id, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
            params![
                new.account,
                date_to_text(new.posted_date),
                new.transaction_date.map(date_to_text),
                new.amount_minor,
                new.original_description,
                new.cleaned_description,
                new.status,
                new.source_kind,
                new.source_id,
                new.fingerprint,
                new.fingerprint_ordinal,
                new.batch,
                new.at,
            ],
        )
        .map_err(from_sqlite)?;
        let id = TransactionId(tx.last_insert_rowid());
        insert_splits(tx, id, splits)?;
        Ok(id)
    })
}

/// Replaces the splits of transaction `id` with `splits`: the new ones are written first, then
/// the old ones deleted, so the transaction is never without a split. A transaction that does
/// not exist is `ledger.transaction_not_found`; the checks of `insert` apply against its stored
/// amount, before anything is written.
pub fn set_splits(
    tx: &rusqlite::Transaction<'_>,
    id: TransactionId,
    splits: &[NewSplit],
) -> Result<()> {
    let amount: i64 = tx
        .query_row(
            "SELECT amount_minor FROM transactions WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()
        .map_err(from_sqlite)?
        .ok_or(Error::TransactionNotFound)?;
    check_splits(amount, splits)?;
    all_or_nothing(tx, || {
        let old: Vec<SplitId> = tx
            .prepare("SELECT id FROM splits WHERE transaction_id = ?1 ORDER BY id")
            .map_err(from_sqlite)?
            .query_map([id], |r| r.get(0))
            .map_err(from_sqlite)?
            .collect::<rusqlite::Result<_>>()
            .map_err(from_sqlite)?;
        insert_splits(tx, id, splits)?;
        for split in old {
            tx.execute("DELETE FROM splits WHERE id = ?1", [split])
                .map_err(from_sqlite)?;
        }
        Ok(())
    })
}

/// The id of a system category, found by its `system_key`.
pub fn system_category(conn: &rusqlite::Connection, which: SystemCategory) -> Result<CategoryId> {
    conn.query_row(
        "SELECT id FROM categories WHERE system_key = ?1",
        [which.key()],
        |r| r.get(0),
    )
    .map_err(from_sqlite)
}

/// The three refusals of migration `0002`'s triggers become their own variants:
/// `ledger.original_description_fixed`, `ledger.split_transaction_fixed` and
/// `ledger.last_split`. Every other error goes to stage 1's `map_sqlite`
/// (`database.failed code=<n>`), which keeps nothing of SQLite's message or the SQL text.
pub fn from_sqlite(err: rusqlite::Error) -> Error {
    if let rusqlite::Error::SqliteFailure(failure, Some(message)) = &err
        && failure.code == rusqlite::ErrorCode::ConstraintViolation
    {
        match message.as_str() {
            "ledger.original_description_fixed" => return Error::OriginalDescriptionFixed,
            "ledger.split_transaction_fixed" => return Error::SplitTransactionFixed,
            "ledger.last_split" => return Error::LastSplit,
            _ => {}
        }
    }
    map_sqlite(err)
}

/// `ledger.no_splits` for no split; `ledger.split_sum` when the splits do not add up to
/// `amount_minor`.
fn check_splits(amount_minor: i64, splits: &[NewSplit]) -> Result<()> {
    if splits.is_empty() {
        return Err(Error::NoSplits);
    }
    if checked_sum(splits.iter().map(|s| s.amount_minor))? != amount_minor {
        return Err(Error::SplitSum);
    }
    Ok(())
}

/// Writes `splits` for transaction `id`.
fn insert_splits(
    tx: &rusqlite::Transaction<'_>,
    id: TransactionId,
    splits: &[NewSplit],
) -> Result<()> {
    let mut statement = tx
        .prepare_cached(
            "INSERT INTO splits (transaction_id, category_id, amount_minor, note) \
             VALUES (?1, ?2, ?3, ?4)",
        )
        .map_err(from_sqlite)?;
    for split in splits {
        statement
            .execute(params![id, split.category, split.amount_minor, split.note])
            .map_err(from_sqlite)?;
    }
    Ok(())
}

/// Runs `write` inside the savepoint `ledger_write` of `tx`. When `write` fails, what it wrote is
/// rolled back and its error returned; the caller's transaction goes on as it was before.
fn all_or_nothing<T>(
    tx: &rusqlite::Transaction<'_>,
    write: impl FnOnce() -> Result<T>,
) -> Result<T> {
    tx.execute_batch("SAVEPOINT ledger_write")
        .map_err(from_sqlite)?;
    match write() {
        Ok(value) => {
            tx.execute_batch("RELEASE ledger_write")
                .map_err(from_sqlite)?;
            Ok(value)
        }
        Err(e) => {
            // The write's own error is the one that matters. Should the rollback fail too, the
            // caller's transaction is left to the caller's own rollback, as any failed write is.
            let _ignored = tx.execute_batch("ROLLBACK TO ledger_write; RELEASE ledger_write");
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::testkit::up_to_date_conn;

    fn count(conn: &rusqlite::Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// An account with id 1 in a fresh database.
    fn with_account(conn: &rusqlite::Connection) -> AccountId {
        conn.execute_batch(
            "INSERT INTO institutions (name, country, created_at) VALUES ('Invented Bank US', 'US', 'x'); \
             INSERT INTO accounts (institution_id, name, type, currency, country, created_at) \
             VALUES (1, 'A', 'checking', 'USD', 'US', 'x');",
        )
        .unwrap();
        AccountId(1)
    }

    fn new(account: AccountId, minor: i64, fingerprint: &str) -> NewTransaction {
        NewTransaction {
            account,
            posted_date: crate::time::ymd(2026, 9, 3).unwrap(),
            transaction_date: crate::time::ymd(2026, 9, 2).ok(),
            amount_minor: minor,
            original_description: "INVENTED SHOP".into(),
            cleaned_description: "INVENTED SHOP".into(),
            status: Status::Posted,
            source_kind: SourceKind::File,
            source_id: None,
            fingerprint: fingerprint.into(),
            fingerprint_ordinal: 0,
            batch: None,
            at: "2026-09-03T00:00:00.000000Z".into(),
        }
    }

    fn split(category: i64, minor: i64) -> NewSplit {
        NewSplit {
            category: CategoryId(category),
            amount_minor: minor,
            note: None,
        }
    }

    #[test]
    fn system_categories_are_found_by_key() {
        let (_dir, conn) = up_to_date_conn();
        assert_eq!(
            system_category(&conn, SystemCategory::Uncategorised).unwrap(),
            CategoryId(1)
        );
        assert_eq!(
            system_category(&conn, SystemCategory::Transfer).unwrap(),
            CategoryId(2)
        );
    }

    #[test]
    fn written_fields_read_back() {
        let (_dir, mut conn) = up_to_date_conn();
        let a = with_account(&conn);
        let tx = conn.transaction().unwrap();
        let id = insert(&tx, &new(a, -1234, "f1"), &[split(1, -1234)]).unwrap();
        let row: (String, Option<String>, String, String, i64, String, String) = tx
            .query_row(
                "SELECT posted_date, transaction_date, status, source_kind, fingerprint_ordinal, \
                 created_at, updated_at FROM transactions WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "2026-09-03".into(),
                Some("2026-09-02".into()),
                "posted".into(),
                "file".into(),
                0,
                "2026-09-03T00:00:00.000000Z".into(),
                "2026-09-03T00:00:00.000000Z".into()
            )
        );
    }

    // Added beside the plan's tests: a write that fails after its checks (here a category that
    // does not exist) leaves nothing of itself in the caller's transaction.
    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let (_dir, mut conn) = up_to_date_conn();
        let a = with_account(&conn);
        let tx = conn.transaction().unwrap();
        let err = insert(
            &tx,
            &new(a, -1234, "f1"),
            &[split(1, -1000), split(99, -234)],
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "database.failed code=787");
        assert_eq!(count(&tx, "SELECT count(*) FROM transactions"), 0);
        assert_eq!(count(&tx, "SELECT count(*) FROM splits"), 0);

        let t = insert(&tx, &new(a, -1234, "f1"), &[split(1, -1234)]).unwrap();
        let before = count(&tx, "SELECT max(id) FROM splits");
        let err = set_splits(&tx, t, &[split(1, -1000), split(99, -234)]).unwrap_err();
        assert_eq!(err.to_string(), "database.failed code=787");
        assert_eq!(count(&tx, "SELECT count(*) FROM splits"), 1);
        assert_eq!(count(&tx, "SELECT max(id) FROM splits"), before);

        // The same fingerprint and ordinal twice in one account: SQLite's own code, nothing more.
        let err = insert(&tx, &new(a, -1234, "f1"), &[split(1, -1234)]).unwrap_err();
        assert_eq!(err.to_string(), "database.failed code=2067");
        assert_eq!(count(&tx, "SELECT count(*) FROM transactions"), 1);
        tx.commit().unwrap();
    }

    #[test]
    fn missing_transaction_and_overflowing_splits_are_refused() {
        let (_dir, mut conn) = up_to_date_conn();
        let a = with_account(&conn);
        let tx = conn.transaction().unwrap();
        assert_eq!(
            set_splits(&tx, TransactionId(42), &[split(1, 1)])
                .unwrap_err()
                .code(),
            "ledger.transaction_not_found"
        );
        assert_eq!(
            insert(&tx, &new(a, 1, "f"), &[split(1, i64::MAX), split(1, 1)])
                .unwrap_err()
                .code(),
            "money.overflow"
        );
        assert_eq!(count(&tx, "SELECT count(*) FROM transactions"), 0);
    }

    #[test]
    fn errors_other_than_the_triggers_keep_no_text() {
        let message = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER),
            Some("ledger.last_split".into()),
        );
        assert_eq!(from_sqlite(message).code(), "ledger.last_split");
        // The same text with another code is not a trigger's refusal.
        let other = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
            Some("ledger.last_split".into()),
        );
        assert_eq!(from_sqlite(other).to_string(), "database.failed code=1");
        let unknown = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER),
            Some("CANARY-TRIG0001 something else".into()),
        );
        assert_eq!(
            from_sqlite(unknown).to_string(),
            "database.failed code=1811"
        );
        assert_eq!(
            from_sqlite(rusqlite::Error::QueryReturnedNoRows).to_string(),
            "database.failed code=-1"
        );
    }
}
