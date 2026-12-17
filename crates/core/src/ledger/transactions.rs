//! The only writer of transactions and splits (stage 2 plan, task 2.2).
//!
//! Every transaction has at least one split, and its splits add up to its amount (docs/design.md
//! section 12). `insert`, `set_splits`, `set_amount` and `restore_splits` check both before they
//! write anything, and every write here happens inside a savepoint of the caller's database
//! transaction, so a write that fails part way leaves that transaction as it was. The original
//! description is never written after `insert` (the database refuses it too).

use std::collections::BTreeSet;

use rusqlite::{OptionalExtension, ToSql, params};

use super::{
    AccountId, BatchId, CategoryId, SourceKind, SplitId, Status, SystemCategory, TransactionId,
};
use crate::error::{Error, Result};
use crate::money::checked_sum;
use crate::time::date_to_text;
use crate::vault::db::{NOT_SQLITE, map_sqlite};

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
/// the old ones deleted, so the transaction is never without a split; and sets its `updated_at`
/// to `at` (in the form of `time::now_utc_text`), since new splits are a change to the row that
/// an undo of its batch must ask about (stage 2 plan, task 2.9b, step 3). A transaction that does
/// not exist is `ledger.transaction_not_found`; the checks of `insert` apply against its stored
/// amount, before anything is written.
pub fn set_splits(
    tx: &rusqlite::Transaction<'_>,
    id: TransactionId,
    splits: &[NewSplit],
    at: &str,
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
        tx.execute(
            "UPDATE transactions SET updated_at = ?2 WHERE id = ?1",
            params![id, at],
        )
        .map_err(from_sqlite)?;
        replace_splits(tx, id, splits)
    })
}

/// Gives transaction `id` a new amount and, in the same step, `splits` in place of its own, as
/// `set_splits` replaces them: the new splits get new ids, so an undo can put the old ones back
/// by theirs (stage 2 plan, task 2.9b). Used when a pending row takes its posted version's
/// amount (task 2.9a). A transaction that does not exist is `ledger.transaction_not_found`; the
/// checks of `insert` apply against `amount_minor`, before anything is written.
pub fn set_amount(
    tx: &rusqlite::Transaction<'_>,
    id: TransactionId,
    amount_minor: i64,
    splits: &[NewSplit],
) -> Result<()> {
    check_splits(amount_minor, splits)?;
    all_or_nothing(tx, || {
        let changed = tx
            .execute(
                "UPDATE transactions SET amount_minor = ?2 WHERE id = ?1",
                params![id, amount_minor],
            )
            .map_err(from_sqlite)?;
        if changed == 0 {
            return Err(Error::TransactionNotFound);
        }
        replace_splits(tx, id, splits)
    })
}

/// A column of `transactions` that an import may write over a stored row when it merges into it
/// (stage 2 plan, task 2.9a, step 6), or that an undo puts back (task 2.9b). Each is named as in
/// the table and in `import_changes.field`. The original description, the amount and the splits
/// (`set_amount`, `restore_splits`) are not among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Status,
    PostedDate,
    TransactionDate,
    CleanedDescription,
    SourceKind,
    SourceId,
    Fingerprint,
    FingerprintOrdinal,
    TransferPartnerId,
    UpdatedAt,
}

impl Column {
    /// The column's name in the table.
    pub fn name(self) -> &'static str {
        match self {
            Column::Status => "status",
            Column::PostedDate => "posted_date",
            Column::TransactionDate => "transaction_date",
            Column::CleanedDescription => "cleaned_description",
            Column::SourceKind => "source_kind",
            Column::SourceId => "source_id",
            Column::Fingerprint => "fingerprint",
            Column::FingerprintOrdinal => "fingerprint_ordinal",
            Column::TransferPartnerId => "transfer_partner_id",
            Column::UpdatedAt => "updated_at",
        }
    }
}

/// Writes each value into its column of transaction `id`, all in one statement, so a fingerprint
/// and its ordinal change together under the table's unique index. No column: nothing is
/// written. A transaction that does not exist is `ledger.transaction_not_found`; a value the
/// table refuses is `database.failed`, and nothing is written.
pub fn set_columns(
    tx: &rusqlite::Transaction<'_>,
    id: TransactionId,
    values: &[(Column, &dyn ToSql)],
) -> Result<()> {
    if values.is_empty() {
        return Ok(());
    }
    let assignments: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(i, (column, _))| format!("{} = ?{}", column.name(), i + 2))
        .collect();
    let sql = format!(
        "UPDATE transactions SET {} WHERE id = ?1",
        assignments.join(", ")
    );
    let mut bound: Vec<&dyn ToSql> = Vec::with_capacity(values.len() + 1);
    bound.push(&id);
    bound.extend(values.iter().map(|(_, value)| *value));
    let changed = tx.execute(&sql, bound.as_slice()).map_err(from_sqlite)?;
    if changed == 0 {
        return Err(Error::TransactionNotFound);
    }
    Ok(())
}

/// Deletes transaction `id`; its splits go with it. A transaction that does not exist is
/// `ledger.transaction_not_found`; one that is still another's transfer partner is refused by
/// the database (`database.failed`).
pub fn delete(tx: &rusqlite::Transaction<'_>, id: TransactionId) -> Result<()> {
    let changed = tx
        .execute("DELETE FROM transactions WHERE id = ?1", [id])
        .map_err(from_sqlite)?;
    if changed == 0 {
        return Err(Error::TransactionNotFound);
    }
    Ok(())
}

/// Deletes, in one statement, every transaction of import batch `batch` and the transactions
/// `also`, and returns how many went; their splits go with them (stage 2 plan, task 2.9b, step
/// 5). One statement, because the database checks a transfer partner at the end of each
/// statement and a pair refers both ways. A deleted transaction that a row left standing still
/// names as its transfer partner is refused by the database (`database.failed`), and nothing is
/// deleted.
pub fn delete_batch_rows(
    tx: &rusqlite::Transaction<'_>,
    batch: BatchId,
    also: &[TransactionId],
) -> Result<usize> {
    let ids = format!(
        "[{}]",
        also.iter()
            .map(|id| id.0.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    tx.execute(
        "DELETE FROM transactions WHERE import_batch_id = ?1 \
         OR id IN (SELECT value FROM json_each(?2))",
        params![batch, ids],
    )
    .map_err(from_sqlite)
}

/// A split as it was stored, with its own id: what an undo puts back (stage 2 plan, task 2.9b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSplit {
    pub id: SplitId,
    pub category: CategoryId,
    pub amount_minor: i64,
    /// The item the split points at (stage 7), if any.
    pub item: Option<i64>,
    pub note: Option<String>,
}

/// Puts back the amount and the splits transaction `id` had before a change (stage 2 plan, task
/// 2.9b, step 4): the amount is written, `splits` are inserted with their own ids, and then every
/// other split of the transaction is deleted, so it is never without a split. A transaction that
/// does not exist is `ledger.transaction_not_found`; the checks of `insert` apply against
/// `amount_minor`, before anything is written; a split id that is taken is refused by the
/// database (`database.failed`), and nothing is written.
pub fn restore_splits(
    tx: &rusqlite::Transaction<'_>,
    id: TransactionId,
    amount_minor: i64,
    splits: &[StoredSplit],
) -> Result<()> {
    check_parts(amount_minor, splits.iter().map(|s| s.amount_minor))?;
    all_or_nothing(tx, || {
        let changed = tx
            .execute(
                "UPDATE transactions SET amount_minor = ?2 WHERE id = ?1",
                params![id, amount_minor],
            )
            .map_err(from_sqlite)?;
        if changed == 0 {
            return Err(Error::TransactionNotFound);
        }
        let old = split_ids(tx, id)?;
        let mut statement = tx
            .prepare_cached(
                "INSERT INTO splits (id, transaction_id, category_id, amount_minor, item_id, note) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(from_sqlite)?;
        for split in splits {
            statement
                .execute(params![
                    split.id,
                    id,
                    split.category,
                    split.amount_minor,
                    split.item,
                    split.note
                ])
                .map_err(from_sqlite)?;
        }
        for split in old {
            tx.execute("DELETE FROM splits WHERE id = ?1", [split])
                .map_err(from_sqlite)?;
        }
        Ok(())
    })
}

/// The lowest fingerprint ordinal that no transaction of `account` with `fingerprint` uses, and
/// that no raw record of one of them was read as (task 2.9a: the fingerprint layer finds a row
/// by those too), leaving `except` and its raw records out: the ordinal a new row of that
/// fingerprint is stored with, and the one a row that takes the fingerprint moves to (stage 2
/// plan, decision 14).
pub fn lowest_free_ordinal(
    conn: &rusqlite::Connection,
    account: AccountId,
    fingerprint: &str,
    except: Option<TransactionId>,
) -> Result<u32> {
    let used: BTreeSet<u32> = conn
        .prepare_cached(
            "SELECT fingerprint_ordinal FROM transactions \
             WHERE account_id = ?1 AND fingerprint = ?2 AND id IS NOT ?3 \
             UNION SELECT r.fingerprint_ordinal FROM raw_records r \
             JOIN transactions t ON t.id = r.transaction_id \
             WHERE t.account_id = ?1 AND r.fingerprint = ?2 AND t.id IS NOT ?3",
        )
        .map_err(from_sqlite)?
        .query_map(params![account, fingerprint, except], |r| r.get(0))
        .map_err(from_sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(from_sqlite)?;
    // Every ordinal taken would need more rows than a database holds; it is not from SQLite.
    (0..=u32::MAX)
        .find(|ordinal| !used.contains(ordinal))
        .ok_or(Error::Database { code: NOT_SQLITE })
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
    check_parts(amount_minor, splits.iter().map(|s| s.amount_minor))
}

/// `check_splits` over the splits' amounts alone.
fn check_parts(amount_minor: i64, parts: impl IntoIterator<Item = i64>) -> Result<()> {
    let parts: Vec<i64> = parts.into_iter().collect();
    if parts.is_empty() {
        return Err(Error::NoSplits);
    }
    if checked_sum(parts)? != amount_minor {
        return Err(Error::SplitSum);
    }
    Ok(())
}

/// Writes `splits` for transaction `id`, then deletes the splits it had before.
fn replace_splits(
    tx: &rusqlite::Transaction<'_>,
    id: TransactionId,
    splits: &[NewSplit],
) -> Result<()> {
    let old = split_ids(tx, id)?;
    insert_splits(tx, id, splits)?;
    for split in old {
        tx.execute("DELETE FROM splits WHERE id = ?1", [split])
            .map_err(from_sqlite)?;
    }
    Ok(())
}

/// The ids of the splits of transaction `id`, in order.
fn split_ids(tx: &rusqlite::Transaction<'_>, id: TransactionId) -> Result<Vec<SplitId>> {
    tx.prepare("SELECT id FROM splits WHERE transaction_id = ?1 ORDER BY id")
        .map_err(from_sqlite)?
        .query_map([id], |r| r.get(0))
        .map_err(from_sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(from_sqlite)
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
        let err = set_splits(&tx, t, &[split(1, -1000), split(99, -234)], "y").unwrap_err();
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
            set_splits(&tx, TransactionId(42), &[split(1, 1)], "y")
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

    // Added for the review of tasks 2.9a and 2.9b (notes 0017 and 0018): new splits set
    // `updated_at`, so an undo asks about them; a fingerprint a raw record of one of the account's
    // rows was read as is a used ordinal, except for the row left out.
    #[test]
    fn new_splits_set_updated_at_and_raw_record_fingerprints_take_ordinals() {
        let (_dir, mut conn) = up_to_date_conn();
        let a = with_account(&conn);
        let tx = conn.transaction().unwrap();
        let t = insert(&tx, &new(a, -1234, "f1"), &[split(1, -1234)]).unwrap();
        let later = "2026-09-04T00:00:00.000000Z";
        set_splits(&tx, t, &[split(1, -1000), split(1, -234)], later).unwrap();
        assert_eq!(
            count(
                &tx,
                &format!(
                    "SELECT count(*) FROM transactions WHERE updated_at = '{later}' \
                     AND created_at = '2026-09-03T00:00:00.000000Z'"
                )
            ),
            1
        );
        tx.execute_batch(&format!(
            "INSERT INTO import_batches (account_id, file_sha256, profile_id, created_at) \
             VALUES (1, '{}', 'p', 'x'); \
             INSERT INTO raw_records (batch_id, row_number, fields, outcome, transaction_id, \
             fingerprint, fingerprint_ordinal) VALUES (1, 1, '[]', 'merged', {}, 'f7', 0);",
            "0".repeat(64),
            t.0
        ))
        .unwrap();
        assert_eq!(lowest_free_ordinal(&tx, a, "f7", None).unwrap(), 1);
        assert_eq!(lowest_free_ordinal(&tx, a, "f7", Some(t)).unwrap(), 0);
        assert_eq!(lowest_free_ordinal(&tx, a, "f1", None).unwrap(), 1);
    }

    // Added for task 2.9a: what a merge writes. A fingerprint and its ordinal change in one
    // statement under the unique index; a new amount replaces the splits, which get new ids; a
    // row that does not exist is named; a deleted row takes its splits with it.
    #[test]
    fn columns_amounts_ordinals_and_deletion() {
        let (_dir, mut conn) = up_to_date_conn();
        let a = with_account(&conn);
        let tx = conn.transaction().unwrap();
        let t1 = insert(&tx, &new(a, -1234, "f1"), &[split(1, -1234)]).unwrap();
        let t2 = insert(&tx, &new(a, -500, "f2"), &[split(1, -500)]).unwrap();
        assert_eq!(lowest_free_ordinal(&tx, a, "f1", None).unwrap(), 1);
        assert_eq!(lowest_free_ordinal(&tx, a, "f1", Some(t1)).unwrap(), 0);
        assert_eq!(lowest_free_ordinal(&tx, a, "f9", None).unwrap(), 0);

        // f1 with ordinal 0 is taken: the two columns must move together.
        let (print, ordinal, status) = ("f1".to_string(), 1i64, Status::Pending);
        set_columns(
            &tx,
            t2,
            &[
                (Column::Fingerprint, &print),
                (Column::FingerprintOrdinal, &ordinal),
                (Column::Status, &status),
            ],
        )
        .unwrap();
        assert_eq!(
            count(
                &tx,
                "SELECT count(*) FROM transactions WHERE fingerprint = 'f1' AND fingerprint_ordinal = 1 AND status = 'pending'"
            ),
            1
        );
        assert_eq!(lowest_free_ordinal(&tx, a, "f1", None).unwrap(), 2);
        set_columns(&tx, t2, &[]).unwrap();
        assert_eq!(
            set_columns(&tx, TransactionId(42), &[(Column::Status, &status)])
                .unwrap_err()
                .code(),
            "ledger.transaction_not_found"
        );

        let old_split = count(&tx, "SELECT id FROM splits WHERE transaction_id = 2");
        assert_eq!(
            set_amount(&tx, t2, -450, &[split(1, -500)])
                .unwrap_err()
                .code(),
            "ledger.split_sum"
        );
        assert_eq!(
            set_amount(&tx, TransactionId(42), -450, &[split(1, -450)])
                .unwrap_err()
                .code(),
            "ledger.transaction_not_found"
        );
        assert_eq!(
            count(&tx, "SELECT amount_minor FROM transactions WHERE id = 2"),
            -500
        );
        set_amount(&tx, t2, -450, &[split(1, -450)]).unwrap();
        assert_eq!(
            count(&tx, "SELECT amount_minor FROM transactions WHERE id = 2"),
            -450
        );
        assert_eq!(
            count(
                &tx,
                &format!(
                    "SELECT count(*) FROM splits WHERE transaction_id = 2 AND amount_minor = -450 AND id != {old_split}"
                )
            ),
            1
        );

        delete(&tx, t1).unwrap();
        assert_eq!(
            count(&tx, "SELECT count(*) FROM splits WHERE transaction_id = 1"),
            0
        );
        assert_eq!(
            delete(&tx, t1).unwrap_err().code(),
            "ledger.transaction_not_found"
        );
        assert_eq!(
            [
                Column::Status,
                Column::PostedDate,
                Column::TransactionDate,
                Column::CleanedDescription,
                Column::SourceKind,
                Column::SourceId,
                Column::Fingerprint,
                Column::FingerprintOrdinal,
                Column::TransferPartnerId,
                Column::UpdatedAt
            ]
            .map(Column::name),
            [
                "status",
                "posted_date",
                "transaction_date",
                "cleaned_description",
                "source_kind",
                "source_id",
                "fingerprint",
                "fingerprint_ordinal",
                "transfer_partner_id",
                "updated_at"
            ]
        );
    }

    // Added for task 2.9b: what an undo writes. Old splits come back under their own ids with
    // the old amount, after the checks of `insert`; a batch's rows and a partner outside it go
    // in one statement, and a partner left standing stops the whole statement.
    #[test]
    fn restored_splits_keep_their_ids_and_a_pair_goes_in_one_statement() {
        let (_dir, mut conn) = up_to_date_conn();
        let a = with_account(&conn);
        conn.execute_batch(
            "INSERT INTO accounts (institution_id, name, type, currency, country, created_at) \
             VALUES (1, 'B', 'savings', 'USD', 'US', 'x'); \
             INSERT INTO import_batches (account_id, file_sha256, profile_id, created_at) \
             VALUES (1, '0000000000000000000000000000000000000000000000000000000000000000', 'p', 'x');",
        )
        .unwrap();
        let tx = conn.transaction().unwrap();
        let t1 = insert(&tx, &new(a, -1234, "f1"), &[split(1, -1234)]).unwrap();
        let old = SplitId(count(&tx, "SELECT id FROM splits WHERE transaction_id = 1"));
        set_amount(&tx, t1, -1000, &[split(1, -1000)]).unwrap();
        let back = StoredSplit {
            id: old,
            category: CategoryId(1),
            amount_minor: -1234,
            item: None,
            note: Some("n".into()),
        };
        for (amount, splits, code) in [
            (-1000, vec![back.clone()], "ledger.split_sum"),
            (-1234, Vec::new(), "ledger.no_splits"),
        ] {
            assert_eq!(
                restore_splits(&tx, t1, amount, &splits).unwrap_err().code(),
                code
            );
        }
        assert_eq!(
            restore_splits(&tx, TransactionId(42), -1234, std::slice::from_ref(&back))
                .unwrap_err()
                .code(),
            "ledger.transaction_not_found"
        );
        restore_splits(&tx, t1, -1234, std::slice::from_ref(&back)).unwrap();
        assert_eq!(
            count(
                &tx,
                &format!(
                    "SELECT count(*) FROM splits WHERE transaction_id = 1 AND id = {} AND note = 'n' \
                     AND amount_minor = -1234 AND (SELECT amount_minor FROM transactions WHERE id = 1) = -1234",
                    old.0
                )
            ),
            1
        );
        assert_eq!(count(&tx, "SELECT count(*) FROM splits"), 1);
        // An id another transaction's split holds: refused, and nothing written.
        let mut other = new(a, -500, "f2");
        other.batch = Some(BatchId(1));
        let t2 = insert(&tx, &other, &[split(1, -500)]).unwrap();
        let taken = StoredSplit {
            amount_minor: -500,
            ..back
        };
        assert_eq!(
            restore_splits(&tx, t2, -500, &[taken])
                .unwrap_err()
                .to_string(),
            "database.failed code=1555"
        );
        assert_eq!(count(&tx, "SELECT count(*) FROM splits"), 2);

        let t3 = insert(&tx, &new(AccountId(2), 500, "f3"), &[split(1, 500)]).unwrap();
        tx.execute_batch(
            "UPDATE transactions SET transfer_partner_id = 3 WHERE id = 2; \
             UPDATE transactions SET transfer_partner_id = 2 WHERE id = 3;",
        )
        .unwrap();
        assert_eq!(
            delete_batch_rows(&tx, BatchId(1), &[])
                .unwrap_err()
                .to_string(),
            "database.failed code=787"
        );
        assert_eq!(count(&tx, "SELECT count(*) FROM transactions"), 3);
        assert_eq!(delete_batch_rows(&tx, BatchId(1), &[t3]).unwrap(), 2);
        assert_eq!(
            count(&tx, "SELECT count(*) FROM transactions WHERE id IN (2, 3)"),
            0
        );
        assert_eq!(
            count(
                &tx,
                "SELECT count(*) FROM splits WHERE transaction_id IN (2, 3)"
            ),
            0
        );
        assert_eq!(delete_batch_rows(&tx, BatchId(1), &[]).unwrap(), 0);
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
