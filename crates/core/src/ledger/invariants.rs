//! The ledger rules the database cannot refuse alone, checked over every transaction (stage 2
//! plan, task 2.2). The check runs after every import (task 2.9a) and inside `vault verify`
//! through `verify` (task 2.15). Its report names transactions by id only.

use super::TransactionId;
use super::transactions::from_sqlite;
use crate::error::Result;
use crate::money::checked_sum;
use crate::vault::{VaultSession, VerifyReport};

/// The transactions that break a rule, each list in id order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvariantReport {
    /// Transactions with no split.
    pub no_split: Vec<TransactionId>,
    /// Transactions whose splits do not add up to their amount (a sum that does not fit in a
    /// 64-bit whole number does not add up).
    pub split_sum: Vec<TransactionId>,
    /// Transactions whose transfer partner does not point back, or is in the same account.
    pub one_way_transfer: Vec<TransactionId>,
    /// Card counter-entries (source `manual`, a `source_id` beginning `settlement:`, written only
    /// by task 2.10) with no partner.
    pub lone_counter_entry: Vec<TransactionId>,
}

impl InvariantReport {
    /// True when no rule is broken.
    pub fn is_clean(&self) -> bool {
        self.no_split.is_empty()
            && self.split_sum.is_empty()
            && self.one_way_transfer.is_empty()
            && self.lone_counter_entry.is_empty()
    }
}

/// Checks every transaction against the ledger rules.
pub fn check_invariants(conn: &rusqlite::Connection) -> Result<InvariantReport> {
    let mut report = InvariantReport::default();

    // Every transaction with each of its splits' amounts, one row per split, in id order; a
    // transaction with no split comes once, with no amount. The sums are taken here, not by
    // SQLite, whose `sum` fails the whole query on overflow.
    let rows: Vec<(TransactionId, i64, Option<i64>)> = conn
        .prepare(
            "SELECT t.id, t.amount_minor, s.amount_minor FROM transactions t \
             LEFT JOIN splits s ON s.transaction_id = t.id ORDER BY t.id",
        )
        .map_err(from_sqlite)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(from_sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(from_sqlite)?;
    for group in rows.chunk_by(|a, b| a.0 == b.0) {
        let (id, amount, _) = group[0];
        let parts: Vec<i64> = group.iter().filter_map(|row| row.2).collect();
        if parts.is_empty() {
            report.no_split.push(id);
        } else if checked_sum(parts).ok() != Some(amount) {
            report.split_sum.push(id);
        }
    }

    report.one_way_transfer = ids(
        conn,
        "SELECT t.id FROM transactions t LEFT JOIN transactions p ON p.id = t.transfer_partner_id \
         WHERE t.transfer_partner_id IS NOT NULL \
           AND (p.id IS NULL OR p.transfer_partner_id IS NOT t.id OR p.account_id = t.account_id) \
         ORDER BY t.id",
    )?;
    report.lone_counter_entry = ids(
        conn,
        "SELECT id FROM transactions \
         WHERE source_kind = 'manual' AND substr(source_id, 1, 11) = 'settlement:' \
           AND transfer_partner_id IS NULL \
         ORDER BY id",
    )?;
    Ok(report)
}

/// The core's full check: stage 1's `VaultSession::verify` (an error stops here), then
/// `check_invariants`. It sits outside the vault module so that the vault does not depend on
/// the ledger (stage 2 plan, decision 27).
pub fn verify(session: &VaultSession) -> Result<(VerifyReport, InvariantReport)> {
    let report = session.verify()?;
    let rules = check_invariants(session.conn())?;
    Ok((report, rules))
}

/// The transaction ids `sql` returns in its first column.
fn ids(conn: &rusqlite::Connection, sql: &str) -> Result<Vec<TransactionId>> {
    conn.prepare(sql)
        .map_err(from_sqlite)?
        .query_map([], |r| r.get(0))
        .map_err(from_sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(from_sqlite)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::testkit::up_to_date_conn;

    // Added beside the plan's tests: a split sum that overflows is named, not a failed check;
    // a partner in another account that points back is clean; a counter-entry needs the exact
    // lower-case prefix.
    #[test]
    fn overflow_pairs_and_prefixes() {
        let (_dir, conn) = up_to_date_conn();
        conn.execute_batch(
            "INSERT INTO institutions (name, country, created_at) VALUES ('Invented Bank US', 'US', 'x'); \
             INSERT INTO accounts (institution_id, name, type, currency, country, created_at) \
               VALUES (1, 'A', 'checking', 'USD', 'US', 'x'), (1, 'B', 'savings', 'USD', 'US', 'x'); \
             INSERT INTO transactions (id, account_id, posted_date, amount_minor, original_description, \
               cleaned_description, status, source_kind, source_id, fingerprint, fingerprint_ordinal, \
               created_at, updated_at) VALUES \
               (1, 1, '2026-09-01', 1, 'O', 'O', 'posted', 'file', NULL, 'f1', 0, 'x', 'x'), \
               (2, 1, '2026-09-01', -500, 'P', 'P', 'posted', 'file', NULL, 'f2', 0, 'x', 'x'), \
               (3, 2, '2026-09-01', 500, 'P', 'P', 'posted', 'file', NULL, 'f3', 0, 'x', 'x'), \
               (4, 2, '2026-09-01', 700, 'S', 'S', 'posted', 'manual', 'SETTLEMENT:1', 'f4', 0, 'x', 'x'); \
             UPDATE transactions SET transfer_partner_id = 3 WHERE id = 2; \
             UPDATE transactions SET transfer_partner_id = 2 WHERE id = 3; \
             INSERT INTO splits (transaction_id, category_id, amount_minor) VALUES \
               (1, 1, 9223372036854775807), (1, 1, 1), (2, 2, -500), (3, 2, 500), (4, 2, 700);",
        )
        .unwrap();
        assert_eq!(
            check_invariants(&conn).unwrap(),
            InvariantReport {
                split_sum: vec![TransactionId(1)],
                ..InvariantReport::default()
            }
        );
    }
}
