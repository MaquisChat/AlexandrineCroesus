//! Importing a bank file as one batch (docs/design.md sections 11.1 and 12; stage 2 plan, task
//! 2.9a): read, normalise, match and write, all in one database transaction, so a file is
//! imported whole or not at all.
//!
//! Every row of the file keeps its raw record. A new row is written through
//! `ledger::transactions`; a merge into a stored row leaves a `matched` change row and one change
//! row per field it changes, holding the old value, so that the batch can be undone exactly
//! (task 2.9b). A row that cannot be read, a possible duplicate and a closing balance that does
//! not follow from the previous one become review items. Nothing here prints or logs a value from
//! the file: the log row holds the batch's id only.

use rusqlite::types::Value;
use rusqlite::{OptionalExtension, ToSql, params};

use super::csv::{CsvOutcome, MappingProposal, read_csv};
use super::detect::{FileKind, sniff_kind};
use super::matcher::{Decision, Incoming, Stored, decide};
use super::normalise::{clean_description, fingerprint, ordinals};
use super::ofx::read_ofx;
use super::profile::{built_in, saved_mappings};
use super::qif::{DateOrder, QifOutcome, read_qif};
use super::{ImportFailure, ParsedRow, RawRecord, ReadFile, RowReading, check_size, sha256_hex};
use crate::error::{Error, Result};
use crate::ledger::accounts::{Account, account};
use crate::ledger::review::{self, NewReviewItem, ReviewKind};
use crate::ledger::transactions::{
    self, Column, NewSplit, NewTransaction, from_sqlite, lowest_free_ordinal, set_amount,
    set_columns, system_category,
};
use crate::ledger::{
    AccountId, BatchId, CategoryId, SourceKind, Status, SystemCategory, TransactionId,
    check_invariants,
};
use crate::log::{self, LogCode};
use crate::money::{Currency, checked_sum};
use crate::settings::Settings;
use crate::time::{date_from_text, date_to_text, now_utc_text};

/// A file to import into one account.
#[derive(Clone)]
pub struct ImportRequest<'a> {
    pub account: AccountId,
    /// The file's bytes, exactly as read from disk.
    pub bytes: &'a [u8],
    /// The order of day and month for a QIF file whose dates fit both; `None` otherwise.
    pub qif_date_order: Option<DateOrder>,
}

/// Prints the size of the file, never its bytes.
impl std::fmt::Debug for ImportRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportRequest")
            .field("account", &self.account)
            .field("bytes_len", &self.bytes.len())
            .field("qif_date_order", &self.qif_date_order)
            .finish()
    }
}

/// What one import did, in counts. `rows` counts every record of the file; `created` and
/// `merged` count file rows only; `review` counts every review item the import added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchReport {
    pub batch: BatchId,
    pub rows: u32,
    pub created: u32,
    pub merged: u32,
    pub review: u32,
    /// Pairs of transfers linked (task 2.10); 0 until then.
    pub transfers_linked: u32,
}

/// What came of asking to import a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportOutcome {
    Imported(BatchReport),
    /// The same bytes are already imported, by `batch`, which is not undone: nothing was done.
    AlreadyImported {
        batch: BatchId,
    },
    /// No profile reads this CSV file: nothing was imported, and the proposal is the start of a
    /// mapping (`profile::save_mapping`).
    NeedsMapping(MappingProposal),
    /// This QIF file's dates fit both orders: nothing was imported until the order is given.
    NeedsDateOrder,
}

/// Imports `request.bytes` into `request.account`, in this order:
/// 1. the size (`import.too_large`); the account (`ledger.account_not_found`, and
///    `ledger.account_closed` when it is closed); a batch of any account with the same SHA-256
///    and no undo: `AlreadyImported`, since one statement belongs to one account;
/// 2. the file is read by its kind: CSV with the built-in profiles, then the saved mappings;
///    OFX and QFX; QIF with `request.qif_date_order`. `NeedsMapping` and `NeedsDateOrder` are
///    returned as they are. A file that names the last four characters of an account number
///    other than the account's is `import.account_mismatch`, stage `import.account`;
/// 3. one database transaction writes the batch (`write_batch`), runs `check_invariants` and
///    logs `import.committed` with the batch's id. Any error rolls the whole of it back.
pub fn import_file(
    conn: &mut rusqlite::Connection,
    request: &ImportRequest<'_>,
    settings: &Settings,
) -> Result<ImportOutcome> {
    check_size(request.bytes.len())?;
    let account = account(conn, request.account)?;
    if account.closed {
        return Err(Error::AccountClosed);
    }
    let sha256 = sha256_hex(request.bytes);
    let earlier: Option<BatchId> = conn
        .query_row(
            "SELECT id FROM import_batches WHERE file_sha256 = ?1 AND undone_at IS NULL \
             ORDER BY id LIMIT 1",
            [&sha256],
            |r| r.get(0),
        )
        .optional()
        .map_err(from_sqlite)?;
    if let Some(batch) = earlier {
        return Ok(ImportOutcome::AlreadyImported { batch });
    }
    let file = match read_file(conn, request, account.currency)? {
        Reading::File(file) => file,
        Reading::Stop(outcome) => return Ok(outcome),
    };
    if let (Some(in_file), Some(own)) = (&file.account_last4, &account.number_last4)
        && !in_file.eq_ignore_ascii_case(own)
    {
        return Err(ImportFailure {
            profile_id: Some(file.profile_id.clone()),
            ..ImportFailure::new("import.account", "import.account_mismatch")
        }
        .into_error());
    }
    let tx = conn.transaction().map_err(from_sqlite)?;
    let at = now_utc_text();
    let report = write_batch(&tx, &account, &file, &sha256, settings, &at)?;
    tx.commit().map_err(from_sqlite)?;
    Ok(ImportOutcome::Imported(report))
}

/// A file read, or the outcome that stops the import before anything is written.
enum Reading {
    File(ReadFile),
    Stop(ImportOutcome),
}

fn read_file(
    conn: &rusqlite::Connection,
    request: &ImportRequest<'_>,
    currency: Currency,
) -> Result<Reading> {
    Ok(match sniff_kind(request.bytes) {
        FileKind::Csv => {
            let mut profiles = built_in();
            profiles.extend(saved_mappings(conn)?);
            match read_csv(request.bytes, &profiles, currency)? {
                CsvOutcome::Read(file) => Reading::File(file),
                CsvOutcome::NeedsMapping(proposal) => {
                    Reading::Stop(ImportOutcome::NeedsMapping(proposal))
                }
            }
        }
        FileKind::Ofx => Reading::File(read_ofx(request.bytes, currency)?),
        FileKind::Qif => match read_qif(request.bytes, request.qif_date_order)? {
            QifOutcome::Read(file) => Reading::File(file),
            QifOutcome::NeedsDateOrder => Reading::Stop(ImportOutcome::NeedsDateOrder),
        },
    })
}

/// Writes the batch of `file` for `account` inside `tx`, every write at the instant `at`:
/// the batch row; one `Incoming` per parsed row, matched by `decide` against the account's
/// stored rows dated within `loose_match_days` of the file's first and last posted dates; then,
/// in the file's order, each record's raw record and what its decision says (a new row with one
/// Uncategorised split and the lowest free ordinal, with a `PossibleDuplicate` item for a
/// question; a merge, `merge_into`; an `UnreadableRow` item for a row that could not be read);
/// the closing-balance check (`balance_follows`); the counts; `check_invariants`, whose failure
/// is `ledger.invariant` and rolls everything back; and the log row.
fn write_batch(
    tx: &rusqlite::Transaction<'_>,
    account: &Account,
    file: &ReadFile,
    sha256: &str,
    settings: &Settings,
    at: &str,
) -> Result<BatchReport> {
    let (closing_date, closing_minor) = match file.closing_balance {
        Some((date, minor)) => (Some(date_to_text(date)), Some(minor)),
        None => (None, None),
    };
    tx.execute(
        "INSERT INTO import_batches (account_id, file_sha256, profile_id, rows_read, \
         closing_balance_minor, closing_balance_date, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            account.id,
            sha256,
            file.profile_id,
            count_of(file.raw.len()),
            closing_minor,
            closing_date,
            at
        ],
    )
    .map_err(from_sqlite)?;
    let batch = BatchId(tx.last_insert_rowid());

    let parsed: Vec<&ParsedRow> = file
        .rows
        .iter()
        .filter_map(|reading| match reading {
            RowReading::Parsed(row) => Some(row),
            RowReading::NeedsReview { .. } => None,
        })
        .collect();
    let incoming = incoming_rows(account.id, &parsed);
    let stored = stored_rows(tx, account.id, &incoming, &file.profile_id, settings)?;
    let decisions = decide(&incoming, &stored, file.stable_ids, settings);
    let uncategorised = system_category(tx, SystemCategory::Uncategorised)?;

    debug_assert_eq!(file.raw.len(), file.rows.len());
    let mut report = BatchReport {
        batch,
        rows: count_of(file.raw.len()),
        created: 0,
        merged: 0,
        review: 0,
        transfers_linked: 0,
    };
    let mut matched = parsed.iter().zip(incoming.iter()).zip(decisions);
    for (raw, reading) in file.raw.iter().zip(&file.rows) {
        if let RowReading::NeedsReview { reason, .. } = reading {
            let raw_record = insert_raw(tx, batch, raw, "review", None)?;
            let item = NewReviewItem {
                kind: ReviewKind::UnreadableRow,
                transaction: None,
                candidate: None,
                batch: Some(batch),
                raw_record: Some(raw_record),
                reason,
            };
            review::add(tx, &item, at)?;
            report.review = report.review.saturating_add(1);
            continue;
        }
        let Some(((row, row_in), decision)) = matched.next() else {
            // `parsed` holds every parsed reading, in the same order.
            return Err(Error::Database {
                code: crate::vault::db::NOT_SQLITE,
            });
        };
        match decision {
            Decision::Merge { into, .. } => {
                insert_raw(tx, batch, raw, "merged", Some(into))?;
                let taken = Taken {
                    status: row_in.status,
                    source_kind: SourceKind::File,
                    posted_date: row.posted_date,
                    transaction_date: row.transaction_date,
                    cleaned: &row_in.cleaned,
                    source_id: row.source_id.as_deref(),
                    fingerprint: &row_in.fingerprint,
                    amount_minor: None,
                };
                merge_into(tx, Some(batch), into, &taken, at)?;
                report.merged = report.merged.saturating_add(1);
            }
            Decision::Create | Decision::CreateAndReview { .. } => {
                let id = create(tx, account.id, batch, row, row_in, uncategorised, at)?;
                let raw_record = insert_raw(tx, batch, raw, "created", Some(id))?;
                report.created = report.created.saturating_add(1);
                if let Decision::CreateAndReview { candidate, reason } = decision {
                    let item = NewReviewItem {
                        kind: ReviewKind::PossibleDuplicate,
                        transaction: Some(id),
                        candidate: Some(candidate),
                        batch: Some(batch),
                        raw_record: Some(raw_record),
                        reason,
                    };
                    review::add(tx, &item, at)?;
                    report.review = report.review.saturating_add(1);
                }
            }
        }
    }

    if let Some((date, minor)) = file.closing_balance
        && !balance_follows(tx, account.id, batch, date, minor)?
    {
        let item = NewReviewItem {
            kind: ReviewKind::BalanceMismatch,
            transaction: None,
            candidate: None,
            batch: Some(batch),
            raw_record: None,
            reason: "balance.mismatch",
        };
        review::add(tx, &item, at)?;
        report.review = report.review.saturating_add(1);
    }

    tx.execute(
        "UPDATE import_batches SET rows_created = ?2, rows_merged = ?3, rows_review = ?4 \
         WHERE id = ?1",
        params![batch, report.created, report.merged, report.review],
    )
    .map_err(from_sqlite)?;
    let rules = check_invariants(tx)?;
    if !rules.is_clean() {
        return Err(Error::InvariantBroken(rules));
    }
    log::record(tx, LogCode::ImportCommitted, &[batch.0])?;
    Ok(report)
}

/// One `Incoming` per parsed row, in order: the cleaned description, its fingerprint, the
/// ordinal among the file's rows with the same fingerprint, and status posted.
fn incoming_rows(account: AccountId, parsed: &[&ParsedRow]) -> Vec<Incoming> {
    let mut rows: Vec<Incoming> = parsed
        .iter()
        .map(|row| {
            let cleaned = clean_description(&row.description);
            Incoming {
                posted_date: row.posted_date,
                amount_minor: row.amount_minor,
                fingerprint: fingerprint(account, row.posted_date, row.amount_minor, &cleaned),
                cleaned,
                source_id: row.source_id.clone(),
                ordinal: 0,
                status: Status::Posted,
            }
        })
        .collect();
    let numbers = ordinals(
        &rows
            .iter()
            .map(|row| row.fingerprint.clone())
            .collect::<Vec<_>>(),
    );
    for (row, ordinal) in rows.iter_mut().zip(numbers) {
        row.ordinal = ordinal;
    }
    rows
}

/// The account's stored rows dated from `loose_match_days` before the file's first posted date
/// to as many after its last, in id order. A row is `same_source` when it is posted and a raw
/// record of a batch read with `profile_id` created it or merged into it (stage 2 plan, decision
/// 30), never judged by its `import_batch_id`, which a merged row does not carry.
fn stored_rows(
    tx: &rusqlite::Transaction<'_>,
    account: AccountId,
    incoming: &[Incoming],
    profile_id: &str,
    settings: &Settings,
) -> Result<Vec<Stored>> {
    let (Some(first), Some(last)) = (
        incoming.iter().map(|row| row.posted_date).min(),
        incoming.iter().map(|row| row.posted_date).max(),
    ) else {
        return Ok(Vec::new());
    };
    let days = ::time::Duration::days(i64::from(settings.loose_match_days));
    let from = first.checked_sub(days).unwrap_or(::time::Date::MIN);
    let to = last.checked_add(days).unwrap_or(::time::Date::MAX);
    let rows: Vec<(Stored, String)> = tx
        .prepare(
            "SELECT t.id, t.posted_date, t.amount_minor, t.cleaned_description, t.source_id, \
             t.fingerprint, t.fingerprint_ordinal, t.status, \
             t.status = 'posted' AND EXISTS (SELECT 1 FROM raw_records r \
               JOIN import_batches b ON b.id = r.batch_id \
               WHERE r.transaction_id = t.id AND r.outcome IN ('created','merged') \
                 AND b.profile_id = ?4) \
             FROM transactions t \
             WHERE t.account_id = ?1 AND t.posted_date BETWEEN ?2 AND ?3 ORDER BY t.id",
        )
        .map_err(from_sqlite)?
        .query_map(
            params![account, date_to_text(from), date_to_text(to), profile_id],
            |r| {
                Ok((
                    Stored {
                        id: r.get(0)?,
                        posted_date: ::time::Date::MIN,
                        amount_minor: r.get(2)?,
                        cleaned: r.get(3)?,
                        source_id: r.get(4)?,
                        fingerprint: r.get(5)?,
                        ordinal: r.get(6)?,
                        status: r.get(7)?,
                        same_source: r.get(8)?,
                    },
                    r.get(1)?,
                ))
            },
        )
        .map_err(from_sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(from_sqlite)?;
    rows.into_iter()
        .map(|(mut stored, posted)| {
            stored.posted_date = date_from_text(&posted)?;
            Ok(stored)
        })
        .collect()
}

/// Writes a new row of the file: source `file`, status posted, the lowest free ordinal of its
/// fingerprint, one Uncategorised split of the whole amount.
fn create(
    tx: &rusqlite::Transaction<'_>,
    account: AccountId,
    batch: BatchId,
    row: &ParsedRow,
    row_in: &Incoming,
    uncategorised: CategoryId,
    at: &str,
) -> Result<TransactionId> {
    let new = NewTransaction {
        account,
        posted_date: row.posted_date,
        transaction_date: row.transaction_date,
        amount_minor: row.amount_minor,
        original_description: row.description.clone(),
        cleaned_description: row_in.cleaned.clone(),
        status: Status::Posted,
        source_kind: SourceKind::File,
        source_id: row.source_id.clone(),
        fingerprint: row_in.fingerprint.clone(),
        fingerprint_ordinal: lowest_free_ordinal(tx, account, &row_in.fingerprint, None)?,
        batch: Some(batch),
        at: at.to_string(),
    };
    let split = NewSplit {
        category: uncategorised,
        amount_minor: row.amount_minor,
        note: None,
    };
    transactions::insert(tx, &new, &[split])
}

/// Stores a raw record of `batch`: its row number, every original field as a JSON array of
/// `[name, text]` pairs, the outcome and the row it went to. Returns its id.
fn insert_raw(
    tx: &rusqlite::Transaction<'_>,
    batch: BatchId,
    raw: &RawRecord,
    outcome: &str,
    transaction: Option<TransactionId>,
) -> Result<i64> {
    let fields = serde_json::to_string(&raw.fields).map_err(|_| Error::Database {
        code: crate::vault::db::NOT_SQLITE,
    })?;
    tx.execute(
        "INSERT INTO raw_records (batch_id, row_number, fields, outcome, transaction_id) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![batch, raw.row, fields, outcome, transaction],
    )
    .map_err(from_sqlite)?;
    Ok(tx.last_insert_rowid())
}

/// Whether `minor`, the closing balance a file of `batch` states for `date`, follows from the
/// anchor: the account's batch that is not undone with the latest closing-balance date before
/// `date` (the higher id on a tie), whose balance plus every posted transaction of the account
/// dated after it and up to `date` must equal `minor`. No anchor: nothing to check against, so
/// it follows. A sum too large for a 64-bit whole number does not.
fn balance_follows(
    tx: &rusqlite::Transaction<'_>,
    account: AccountId,
    batch: BatchId,
    date: ::time::Date,
    minor: i64,
) -> Result<bool> {
    let date = date_to_text(date);
    let anchor: Option<(i64, String)> = tx
        .query_row(
            "SELECT closing_balance_minor, closing_balance_date FROM import_batches \
             WHERE account_id = ?1 AND id != ?2 AND undone_at IS NULL \
               AND closing_balance_minor IS NOT NULL AND closing_balance_date < ?3 \
             ORDER BY closing_balance_date DESC, id DESC LIMIT 1",
            params![account, batch, date],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(from_sqlite)?;
    let Some((start, since)) = anchor else {
        return Ok(true);
    };
    let amounts: Vec<i64> = tx
        .prepare(
            "SELECT amount_minor FROM transactions WHERE account_id = ?1 AND status = 'posted' \
             AND posted_date > ?2 AND posted_date <= ?3",
        )
        .map_err(from_sqlite)?
        .query_map(params![account, since, date], |r| r.get(0))
        .map_err(from_sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(from_sqlite)?;
    let end = checked_sum(amounts)
        .ok()
        .and_then(|sum| start.checked_add(sum));
    Ok(end == Some(minor))
}

/// A count as stored: a file holds far fewer records than `u32::MAX`.
fn count_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// What a merge gives the stored row it joins: the fields of the incoming row (an import, step
/// 6) or of the row an answer deletes (`ledger::review::resolve`). `amount_minor` is set only
/// when the stored row also takes the amount (a pending row whose posted amount changed).
pub(crate) struct Taken<'a> {
    pub status: Status,
    pub source_kind: SourceKind,
    pub posted_date: ::time::Date,
    pub transaction_date: Option<::time::Date>,
    pub cleaned: &'a str,
    pub source_id: Option<&'a str>,
    pub fingerprint: &'a str,
    pub amount_minor: Option<i64>,
}

/// Merges `taken` into the stored row `into` (stage 2 plan, task 2.9a, step 6; decision 14).
/// Under `batch`, when there is one, it first writes a `matched` change row. A pending or manual
/// row takes the posted date, transaction date, cleaned description, fingerprint (with the
/// lowest ordinal free of it), source kind, source id and status; any other row only has a
/// missing transaction date or source id filled. With `taken.amount_minor`, the row also takes
/// the amount, its single split moving with it (several: `review.resolution_not_allowed`).
/// Every field that changes, and then `updated_at`, gets one change row holding the old value
/// as text (NULL for NULL; the splits as a JSON array of `[id, category_id, amount_minor,
/// item_id, note]`); a merge that changes nothing leaves `updated_at` as it was. The original
/// description is never touched.
pub(crate) fn merge_into(
    tx: &rusqlite::Transaction<'_>,
    batch: Option<BatchId>,
    into: TransactionId,
    taken: &Taken<'_>,
    at: &str,
) -> Result<()> {
    if let Some(batch) = batch {
        record_change(tx, batch, into, "matched", None)?;
    }
    let current = Current::read(tx, into)?;
    let mut changes: Vec<(Column, Option<String>, Value)> = Vec::new();
    let mut change = |column: Column, old: Option<String>, new: Value| {
        if value_text(&new) != old {
            changes.push((column, old, new));
        }
    };
    if current.status == Status::Pending || current.source_kind == SourceKind::Manual {
        let ordinal = lowest_free_ordinal(tx, current.account, taken.fingerprint, Some(into))?;
        change(
            Column::PostedDate,
            Some(current.posted_date.clone()),
            Value::Text(date_to_text(taken.posted_date)),
        );
        change(
            Column::TransactionDate,
            current.transaction_date.clone(),
            text_or_null(taken.transaction_date.map(date_to_text)),
        );
        change(
            Column::CleanedDescription,
            Some(current.cleaned.clone()),
            Value::Text(taken.cleaned.to_string()),
        );
        change(
            Column::Fingerprint,
            Some(current.fingerprint.clone()),
            Value::Text(taken.fingerprint.to_string()),
        );
        change(
            Column::FingerprintOrdinal,
            Some(current.ordinal.to_string()),
            Value::Integer(i64::from(ordinal)),
        );
        change(
            Column::SourceKind,
            Some(current.source_kind.as_str().to_string()),
            Value::Text(taken.source_kind.as_str().to_string()),
        );
        change(
            Column::SourceId,
            current.source_id.clone(),
            text_or_null(taken.source_id.map(str::to_string)),
        );
        change(
            Column::Status,
            Some(current.status.as_str().to_string()),
            Value::Text(taken.status.as_str().to_string()),
        );
    } else {
        if current.transaction_date.is_none()
            && let Some(date) = taken.transaction_date
        {
            change(
                Column::TransactionDate,
                None,
                Value::Text(date_to_text(date)),
            );
        }
        if current.source_id.is_none()
            && let Some(source_id) = taken.source_id
        {
            change(Column::SourceId, None, Value::Text(source_id.to_string()));
        }
    }
    let new_amount = taken
        .amount_minor
        .filter(|&amount| amount != current.amount_minor);
    if changes.is_empty() && new_amount.is_none() {
        return Ok(());
    }

    if let Some(batch) = batch {
        for (column, old, _) in &changes {
            record_change(tx, batch, into, column.name(), old.as_deref())?;
        }
    }
    let mut moved_split = None;
    if let Some(amount) = new_amount {
        let old_splits = current_splits(tx, into)?;
        let [(_, category, _, _, note)] = old_splits.as_slice() else {
            return Err(Error::ResolutionNotAllowed);
        };
        if let Some(batch) = batch {
            let splits = serde_json::Value::Array(
                old_splits
                    .iter()
                    .map(|(id, category, minor, item, note)| {
                        serde_json::json!([id, category, minor, item, note])
                    })
                    .collect(),
            );
            record_change(
                tx,
                batch,
                into,
                "amount_minor",
                Some(&current.amount_minor.to_string()),
            )?;
            record_change(tx, batch, into, "splits", Some(&splits.to_string()))?;
        }
        moved_split = Some((
            amount,
            NewSplit {
                category: CategoryId(*category),
                amount_minor: amount,
                note: note.clone(),
            },
        ));
    }
    if let Some(batch) = batch {
        record_change(tx, batch, into, "updated_at", Some(&current.updated_at))?;
    }
    let updated_at = Value::Text(at.to_string());
    let mut values: Vec<(Column, &dyn ToSql)> = changes
        .iter()
        .map(|(column, _, new)| (*column, new as &dyn ToSql))
        .collect();
    values.push((Column::UpdatedAt, &updated_at));
    set_columns(tx, into, &values)?;
    if let Some((amount, split)) = moved_split {
        set_amount(tx, into, amount, &[split])?;
    }
    Ok(())
}

/// Adds a change row of `batch` for transaction `id`: the field and its old value as text.
pub(crate) fn record_change(
    tx: &rusqlite::Transaction<'_>,
    batch: BatchId,
    id: TransactionId,
    field: &str,
    old_value: Option<&str>,
) -> Result<()> {
    tx.execute(
        "INSERT INTO import_changes (batch_id, transaction_id, field, old_value) \
         VALUES (?1, ?2, ?3, ?4)",
        params![batch, id, field, old_value],
    )
    .map_err(from_sqlite)?;
    Ok(())
}

/// A stored row's fields as a merge reads them, dates and instants as their stored text.
struct Current {
    account: AccountId,
    status: Status,
    source_kind: SourceKind,
    posted_date: String,
    transaction_date: Option<String>,
    amount_minor: i64,
    cleaned: String,
    source_id: Option<String>,
    fingerprint: String,
    ordinal: i64,
    updated_at: String,
}

impl Current {
    /// The row `id`; `ledger.transaction_not_found` when there is none.
    fn read(tx: &rusqlite::Transaction<'_>, id: TransactionId) -> Result<Current> {
        tx.query_row(
            "SELECT account_id, status, source_kind, posted_date, transaction_date, amount_minor, \
             cleaned_description, source_id, fingerprint, fingerprint_ordinal, updated_at \
             FROM transactions WHERE id = ?1",
            [id],
            |r| {
                Ok(Current {
                    account: r.get(0)?,
                    status: r.get(1)?,
                    source_kind: r.get(2)?,
                    posted_date: r.get(3)?,
                    transaction_date: r.get(4)?,
                    amount_minor: r.get(5)?,
                    cleaned: r.get(6)?,
                    source_id: r.get(7)?,
                    fingerprint: r.get(8)?,
                    ordinal: r.get(9)?,
                    updated_at: r.get(10)?,
                })
            },
        )
        .optional()
        .map_err(from_sqlite)?
        .ok_or(Error::TransactionNotFound)
    }
}

/// A split as a change row keeps it: id, category, amount, item and note.
type SplitRow = (i64, i64, i64, Option<i64>, Option<String>);

fn current_splits(tx: &rusqlite::Transaction<'_>, id: TransactionId) -> Result<Vec<SplitRow>> {
    tx.prepare(
        "SELECT id, category_id, amount_minor, item_id, note FROM splits \
         WHERE transaction_id = ?1 ORDER BY id",
    )
    .map_err(from_sqlite)?
    .query_map([id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    })
    .map_err(from_sqlite)?
    .collect::<rusqlite::Result<_>>()
    .map_err(from_sqlite)
}

/// `Some` text as text, `None` as NULL.
fn text_or_null(text: Option<String>) -> Value {
    text.map_or(Value::Null, Value::Text)
}

/// A value as a change row writes it: text as itself, a whole number in decimal, NULL as `None`.
/// `merge_into` writes no other kind of value.
fn value_text(value: &Value) -> Option<String> {
    match value {
        Value::Integer(n) => Some(n.to_string()),
        Value::Text(text) => Some(text.clone()),
        Value::Null | Value::Real(_) | Value::Blob(_) => None,
    }
}
