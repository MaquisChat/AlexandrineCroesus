//! The review queue (docs/design.md section 11.1, step 5; stage 2 plan, task 2.9a): every
//! question the pipeline cannot answer alone, and the owner's answer to it.
//!
//! An item names its rows by id and carries a reason code, never a value from a file. Answering
//! `KeptBoth` or `Dismissed` only records the answer. Answering `Merged` joins a new row into the
//! stored row it may be (stage 2 plan, decision 32), and is written under the item's batch so
//! that an undo of that batch puts everything back (task 2.9b).

use rusqlite::{OptionalExtension, params};

use super::transactions::{self, from_sqlite};
use super::{BatchId, ReviewId, SourceKind, Status, TransactionId};
use crate::error::{Error, Result};
use crate::import::ReasonCode;
use crate::import::batch::{Taken, merge_into};
use crate::time::{date_from_text, now_utc_text};

/// What a review item asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewKind {
    /// A new row may be the same as a stored one (`candidate`).
    PossibleDuplicate,
    /// Two rows may be the two sides of one transfer (task 2.10).
    PossibleTransfer,
    /// A row of a file could not be read; its raw record is kept.
    UnreadableRow,
    /// A file's closing balance does not follow from the previous one.
    BalanceMismatch,
    /// A card settlement that nothing adds up to, or that is worded unlike one (task 2.10).
    CardSettlement,
}

stored_text!(ReviewKind {
    PossibleDuplicate => "possible_duplicate",
    PossibleTransfer => "possible_transfer",
    UnreadableRow => "unreadable_row",
    BalanceMismatch => "balance_mismatch",
    CardSettlement => "card_settlement",
});

/// The owner's answer to a review item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// The two rows are one transaction: the new one joins the stored one.
    Merged,
    /// The two rows are two transactions.
    KeptBoth,
    /// The two rows are the sides of one transfer (task 2.10).
    Linked,
    /// Nothing to do.
    Dismissed,
}

stored_text!(Resolution {
    Merged => "merged",
    KeptBoth => "kept_both",
    Linked => "linked",
    Dismissed => "dismissed",
});

/// A review item to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReviewItem {
    pub kind: ReviewKind,
    /// The row the question is about, if it has one.
    pub transaction: Option<TransactionId>,
    /// The stored row it may be the same as, or the other side of.
    pub candidate: Option<TransactionId>,
    /// The import batch that raised it, if any.
    pub batch: Option<BatchId>,
    /// The raw record it concerns: a row's own `raw_records.id`.
    pub raw_record: Option<i64>,
    pub reason: ReasonCode,
}

/// A stored review item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewItem {
    pub id: ReviewId,
    pub kind: ReviewKind,
    pub transaction: Option<TransactionId>,
    pub candidate: Option<TransactionId>,
    pub batch: Option<BatchId>,
    pub raw_record: Option<i64>,
    pub reason: String,
    pub created_at: String,
    pub resolved_at: Option<String>,
    pub resolution: Option<Resolution>,
}

/// The reason under which answering `Merged` also gives the candidate the new row's amount.
const PENDING_AMOUNT_CHANGED: &str = "match.pending_amount_changed";

/// Adds `item`, created at `at` (in the form of `time::now_utc_text`), and returns its id.
pub fn add(tx: &rusqlite::Transaction<'_>, item: &NewReviewItem, at: &str) -> Result<ReviewId> {
    tx.execute(
        "INSERT INTO review_items (kind, transaction_id, candidate_id, batch_id, raw_record_id, \
         reason, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            item.kind,
            item.transaction,
            item.candidate,
            item.batch,
            item.raw_record,
            item.reason,
            at
        ],
    )
    .map_err(from_sqlite)?;
    Ok(ReviewId(tx.last_insert_rowid()))
}

/// Every item not yet answered, oldest first.
pub fn open_items(conn: &rusqlite::Connection) -> Result<Vec<ReviewItem>> {
    conn.prepare(&format!(
        "SELECT {ITEM_COLUMNS} FROM review_items WHERE resolved_at IS NULL ORDER BY id"
    ))
    .map_err(from_sqlite)?
    .query_map([], item_from_row)
    .map_err(from_sqlite)?
    .collect::<rusqlite::Result<_>>()
    .map_err(from_sqlite)
}

/// Records the owner's answer to the open item `id`, in one database transaction. An unknown or
/// already answered id is `review.not_found`. `KeptBoth` and `Dismissed` fit every item and only
/// record the answer. `Linked` is `review.resolution_not_allowed` until task 2.10.
///
/// `Merged` fits a `PossibleDuplicate` whose row and candidate both still exist, in the same
/// account, neither with a transfer partner, and no file has a raw record pointing at both (two
/// rows of one file never merge, docs/design.md section 11.1). Their amounts must be equal, or,
/// for `match.pending_amount_changed`, the candidate must still be pending with a single split.
/// Otherwise `review.resolution_not_allowed`, and nothing changes. The merge then, in order:
/// points every raw record of the row, and every `matched` and `review` change row, at the
/// candidate (raw records with outcome `merged`, keeping the fingerprint each was read as, so the
/// next file holding the row finds the candidate by it; a field's change row holds the row's own
/// old value and is deleted with it); has every other open question that named the row as its
/// candidate name the candidate instead, unless that question is about the candidate itself or
/// one file has raw records pointing at both (those keep the table's `ON DELETE SET NULL`);
/// records the answer with the item's row cleared, as the row's deletion would otherwise delete
/// the item; deletes the row; and gives the candidate the row's fields as an import merge does
/// (`import::batch::merge_into`), its amount too for a changed pending amount.
/// The `matched` row and every change row go under the item's batch, when it has one.
pub fn resolve(
    conn: &mut rusqlite::Connection,
    id: ReviewId,
    resolution: Resolution,
) -> Result<()> {
    let tx = conn.transaction().map_err(from_sqlite)?;
    let item: ReviewItem = tx
        .query_row(
            &format!(
                "SELECT {ITEM_COLUMNS} FROM review_items WHERE id = ?1 AND resolved_at IS NULL"
            ),
            [id],
            item_from_row,
        )
        .optional()
        .map_err(from_sqlite)?
        .ok_or(Error::ReviewNotFound)?;
    let at = now_utc_text();
    match resolution {
        Resolution::KeptBoth | Resolution::Dismissed => {
            record_answer(&tx, id, resolution, &at, false)?;
        }
        Resolution::Linked => return Err(Error::ResolutionNotAllowed),
        Resolution::Merged => merge_answer(&tx, &item, &at)?,
    }
    tx.commit().map_err(from_sqlite)
}

/// The columns `item_from_row` reads, in its order.
const ITEM_COLUMNS: &str = "id, kind, transaction_id, candidate_id, batch_id, raw_record_id, \
                            reason, created_at, resolved_at, resolution";

fn item_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReviewItem> {
    Ok(ReviewItem {
        id: r.get(0)?,
        kind: r.get(1)?,
        transaction: r.get(2)?,
        candidate: r.get(3)?,
        batch: r.get(4)?,
        raw_record: r.get(5)?,
        reason: r.get(6)?,
        created_at: r.get(7)?,
        resolved_at: r.get(8)?,
        resolution: r.get(9)?,
    })
}

/// Writes the answer on item `id`; with `clear_row`, also clears its row.
fn record_answer(
    tx: &rusqlite::Transaction<'_>,
    id: ReviewId,
    resolution: Resolution,
    at: &str,
    clear_row: bool,
) -> Result<()> {
    let sql = if clear_row {
        "UPDATE review_items SET resolved_at = ?2, resolution = ?3, transaction_id = NULL \
         WHERE id = ?1"
    } else {
        "UPDATE review_items SET resolved_at = ?2, resolution = ?3 WHERE id = ?1"
    };
    tx.execute(sql, params![id, at, resolution])
        .map_err(from_sqlite)?;
    Ok(())
}

/// What `Merged` reads of the item's row and of its candidate.
struct Side {
    account: i64,
    posted_date: String,
    transaction_date: Option<String>,
    amount_minor: i64,
    cleaned: String,
    status: Status,
    source_kind: SourceKind,
    source_id: Option<String>,
    fingerprint: String,
    partner: Option<TransactionId>,
}

fn side(tx: &rusqlite::Transaction<'_>, id: TransactionId) -> Result<Option<Side>> {
    tx.query_row(
        "SELECT account_id, posted_date, transaction_date, amount_minor, cleaned_description, \
         status, source_kind, source_id, fingerprint, transfer_partner_id \
         FROM transactions WHERE id = ?1",
        [id],
        |r| {
            Ok(Side {
                account: r.get(0)?,
                posted_date: r.get(1)?,
                transaction_date: r.get(2)?,
                amount_minor: r.get(3)?,
                cleaned: r.get(4)?,
                status: r.get(5)?,
                source_kind: r.get(6)?,
                source_id: r.get(7)?,
                fingerprint: r.get(8)?,
                partner: r.get(9)?,
            })
        },
    )
    .optional()
    .map_err(from_sqlite)
}

/// Answers `item` with `Merged` (see `resolve`).
fn merge_answer(tx: &rusqlite::Transaction<'_>, item: &ReviewItem, at: &str) -> Result<()> {
    if item.kind != ReviewKind::PossibleDuplicate {
        return Err(Error::ResolutionNotAllowed);
    }
    let (Some(row_id), Some(candidate_id)) = (item.transaction, item.candidate) else {
        return Err(Error::ResolutionNotAllowed);
    };
    let (Some(row), Some(candidate)) = (side(tx, row_id)?, side(tx, candidate_id)?) else {
        return Err(Error::ResolutionNotAllowed);
    };
    if row_id == candidate_id
        || row.account != candidate.account
        || row.partner.is_some()
        || candidate.partner.is_some()
    {
        return Err(Error::ResolutionNotAllowed);
    }
    let one_file: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM raw_records a JOIN raw_records b \
             ON a.batch_id = b.batch_id WHERE a.transaction_id = ?1 AND b.transaction_id = ?2)",
            [row_id, candidate_id],
            |r| r.get(0),
        )
        .map_err(from_sqlite)?;
    if one_file {
        return Err(Error::ResolutionNotAllowed);
    }
    let takes_amount = item.reason == PENDING_AMOUNT_CHANGED;
    if takes_amount {
        let splits: i64 = tx
            .query_row(
                "SELECT count(*) FROM splits WHERE transaction_id = ?1",
                [candidate_id],
                |r| r.get(0),
            )
            .map_err(from_sqlite)?;
        if candidate.status != Status::Pending || splits != 1 {
            return Err(Error::ResolutionNotAllowed);
        }
    } else if row.amount_minor != candidate.amount_minor {
        return Err(Error::ResolutionNotAllowed);
    }

    tx.execute(
        "UPDATE raw_records SET transaction_id = ?2, outcome = 'merged' WHERE transaction_id = ?1",
        [row_id, candidate_id],
    )
    .map_err(from_sqlite)?;
    // A later file that merged into the row, or an answer that did, keeps its hold on what the
    // row became, so its batch still has to be undone first (task 2.9b, step 2). Only the rows
    // that hold no value of the row move: a change row of a field holds the deleted row's old
    // value, which undoing its batch would write over the candidate's own (note 0018); it goes
    // with the row.
    tx.execute(
        "UPDATE import_changes SET transaction_id = ?2 \
         WHERE transaction_id = ?1 AND field IN ('matched', 'review')",
        [row_id, candidate_id],
    )
    .map_err(from_sqlite)?;
    // Another open question that named the row now names the row it became (2026-12-17, note
    // 0017), so it can still be answered `Merged`. Not one about the candidate itself, and not
    // one that would pair two rows of one file, which never merge.
    tx.execute(
        "UPDATE review_items SET candidate_id = ?2 \
         WHERE candidate_id = ?1 AND resolved_at IS NULL AND id != ?3 \
           AND transaction_id IS NOT ?2 \
           AND NOT EXISTS (SELECT 1 FROM raw_records a JOIN raw_records b ON a.batch_id = b.batch_id \
                           WHERE a.transaction_id = review_items.transaction_id \
                             AND b.transaction_id = ?2)",
        params![row_id, candidate_id, item.id],
    )
    .map_err(from_sqlite)?;
    record_answer(tx, item.id, Resolution::Merged, at, true)?;
    transactions::delete(tx, row_id)?;

    let taken = Taken {
        status: row.status,
        source_kind: row.source_kind,
        posted_date: date_from_text(&row.posted_date)?,
        transaction_date: row
            .transaction_date
            .as_deref()
            .map(date_from_text)
            .transpose()?,
        cleaned: &row.cleaned,
        source_id: row.source_id.as_deref(),
        fingerprint: &row.fingerprint,
        amount_minor: takes_amount.then_some(row.amount_minor),
    };
    merge_into(tx, item.batch, candidate_id, &taken, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stored texts are the ones migration `0003` lets the table hold.
    #[test]
    fn stored_texts_match_the_table_checks() {
        let kinds = [
            ReviewKind::PossibleDuplicate,
            ReviewKind::PossibleTransfer,
            ReviewKind::UnreadableRow,
            ReviewKind::BalanceMismatch,
            ReviewKind::CardSettlement,
        ];
        assert_eq!(
            kinds.map(ReviewKind::as_str),
            [
                "possible_duplicate",
                "possible_transfer",
                "unreadable_row",
                "balance_mismatch",
                "card_settlement"
            ]
        );
        let answers = [
            Resolution::Merged,
            Resolution::KeptBoth,
            Resolution::Linked,
            Resolution::Dismissed,
        ];
        assert_eq!(
            answers.map(Resolution::as_str),
            ["merged", "kept_both", "linked", "dismissed"]
        );
        for kind in kinds {
            assert_eq!(ReviewKind::from_stored(kind.as_str()), Some(kind));
        }
        for answer in answers {
            assert_eq!(Resolution::from_stored(answer.as_str()), Some(answer));
        }
        assert_eq!(Resolution::from_stored("Merged"), None);
    }
}
