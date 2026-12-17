//! Helpers shared by the core's integration tests from stage 2 on: an invented vault, dates,
//! counts, and transactions written through the ledger interface (or, to break a rule on
//! purpose, around it).
#![allow(dead_code)]

use croesus_core::ledger::accounts::{NewAccount, add_account, add_institution};
use croesus_core::ledger::transactions::{NewSplit, NewTransaction, insert};
use croesus_core::ledger::{
    AccountId, AccountType, CategoryId, Country, SourceKind, Status, TransactionId,
};
use croesus_core::money::Currency;
use croesus_core::time::{date_to_text, now_utc_text};
use croesus_core::vault::{self, KdfParams, Passphrase, VaultKind, VaultPaths, VaultSession};
use time::OffsetDateTime;

/// Stage 1's invented test passphrase.
pub const P1: &str = "invented fixture passphrase only";

/// The id migration `0002` gives the system category Uncategorised.
const UNCATEGORISED: CategoryId = CategoryId(1);

/// A new invented vault at the hashing floor in `<a new temporary folder>/v`, with the folder,
/// which is deleted when it is dropped.
pub fn invented_vault() -> (tempfile::TempDir, VaultSession) {
    let tmp = tempfile::tempdir().unwrap();
    let (s, _rk) = vault::create_at(
        &VaultPaths::new(tmp.path().join("v")),
        &Passphrase::new(P1),
        VaultKind::Invented,
        KdfParams::FLOOR,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    (tmp, s)
}

/// The date `y-m-d`, which must exist.
pub fn ymd(y: i32, m: u8, d: u8) -> time::Date {
    croesus_core::time::ymd(y, m, d).unwrap()
}

/// The whole number `sql` returns in its first row and column.
pub fn count(conn: &rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

/// A new open account named `name`, at "Invented Bank US" for dollars or "Invented Bank FR" for
/// euros, with no number and no settling account.
pub fn open_account(
    conn: &rusqlite::Connection,
    name: &str,
    kind: AccountType,
    currency: Currency,
) -> AccountId {
    let (bank, country) = match currency {
        Currency::Usd => ("Invented Bank US", Country::Us),
        Currency::Eur => ("Invented Bank FR", Country::Fr),
    };
    let institution = add_institution(conn, bank, country).unwrap();
    add_account(
        conn,
        &NewAccount {
            institution,
            name: name.to_string(),
            kind,
            currency,
            country,
            number_last4: None,
            settled_by: None,
        },
    )
    .unwrap()
}

/// One split of `minor` in Uncategorised, with no note.
pub fn split(minor: i64) -> NewSplit {
    NewSplit {
        category: UNCATEGORISED,
        amount_minor: minor,
        note: None,
    }
}

/// A posted manual transaction: the cleaned description is the text upper-cased, the
/// fingerprint `t:` followed by the date, the amount and the text, the ordinal 0.
pub fn new_transaction(
    account: AccountId,
    date: time::Date,
    minor: i64,
    description: &str,
) -> NewTransaction {
    NewTransaction {
        account,
        posted_date: date,
        transaction_date: None,
        amount_minor: minor,
        original_description: description.to_string(),
        cleaned_description: description.to_uppercase(),
        status: Status::Posted,
        source_kind: SourceKind::Manual,
        source_id: None,
        fingerprint: format!("t:{}{minor}{description}", date_to_text(date)),
        fingerprint_ordinal: 0,
        batch: None,
        at: now_utc_text(),
    }
}

/// `new_transaction` with one split of the whole amount, written and committed.
pub fn posted(
    conn: &mut rusqlite::Connection,
    account: AccountId,
    date: time::Date,
    minor: i64,
    description: &str,
) -> TransactionId {
    let tx = conn.transaction().unwrap();
    let id = insert(
        &tx,
        &new_transaction(account, date, minor, description),
        &[split(minor)],
    )
    .unwrap();
    tx.commit().unwrap();
    id
}

/// A transaction written with raw SQL and no split, around the ledger interface, to break a
/// rule on purpose. Its fingerprint ordinal is one above the highest id, so several fit in one
/// account.
pub fn bare_transaction(conn: &rusqlite::Connection, account: AccountId) -> TransactionId {
    conn.execute(
        "INSERT INTO transactions (account_id, posted_date, amount_minor, original_description, \
         cleaned_description, status, source_kind, fingerprint, fingerprint_ordinal, created_at, \
         updated_at) \
         VALUES (?1, '2026-09-01', -100, 'BARE', 'BARE', 'posted', 'manual', 't:bare', \
         (SELECT coalesce(max(id), 0) + 1 FROM transactions), \
         '2026-09-01T00:00:00.000000Z', '2026-09-01T00:00:00.000000Z')",
        [account.0],
    )
    .unwrap();
    TransactionId(conn.last_insert_rowid())
}

/// The bytes of `<repository>/fixtures/<relative>`.
pub fn fixture(relative: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(relative);
    std::fs::read(&path).unwrap_or_else(|e| panic!("fixture {relative}: {e}"))
}

/// `fixtures/bank/expected.json`, as the generator wrote it.
pub fn expected() -> serde_json::Value {
    serde_json::from_slice(&fixture("bank/expected.json")).unwrap()
}

/// The number of rows `expected.json` gives the bank file `file` (a name under `fixtures/bank/`),
/// from the account whose `files` lists it and the `rows` beside them.
pub fn expected_rows(file: &str) -> usize {
    let expected = expected();
    for account in expected["accounts"].as_array().unwrap() {
        let files = account["files"].as_array().unwrap();
        if let Some(i) = files.iter().position(|name| name == file) {
            return usize::try_from(account["rows"][i].as_u64().unwrap()).unwrap();
        }
    }
    panic!("{file} is not in expected.json")
}
