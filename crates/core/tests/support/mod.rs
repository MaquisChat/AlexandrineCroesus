//! Helpers shared by the core's integration tests from stage 2 on: an invented vault, dates,
//! counts, transactions written through the ledger interface (or, to break a rule on purpose,
//! around it), the invented accounts of `expected.json`, imports and table dumps.
#![allow(dead_code)]

use std::collections::BTreeMap;

use croesus_core::import::batch::{BatchReport, ImportOutcome, ImportRequest, import_file};
use croesus_core::import::normalise::{clean_description, fingerprint};
use croesus_core::ledger::accounts::{NewAccount, add_account, add_institution};
use croesus_core::ledger::transactions::{NewSplit, NewTransaction, insert, lowest_free_ordinal};
use croesus_core::ledger::{
    AccountId, AccountType, CategoryId, Country, SourceKind, Status, TransactionId,
};
use croesus_core::money::Currency;
use croesus_core::settings::Settings;
use croesus_core::time::{date_to_text, now_utc_text};
use croesus_core::vault::{self, KdfParams, Passphrase, VaultKind, VaultPaths, VaultSession};
use rusqlite::types::ValueRef;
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

/// One account per entry of `expected.json`, named by its key, with its type, currency, country,
/// last four characters and settling account, at "Invented Bank US" or "Invented Bank FR" by
/// country; the map gives each key its id.
pub fn fixture_accounts(conn: &rusqlite::Connection) -> BTreeMap<String, AccountId> {
    let expected = expected();
    let entries = expected["accounts"].as_array().unwrap();
    let mut ids: BTreeMap<String, AccountId> = BTreeMap::new();
    // A card's settling account comes first, whatever the order of the entries.
    while ids.len() < entries.len() {
        let before = ids.len();
        for entry in entries {
            let key = entry["key"].as_str().unwrap();
            let settled_by = entry["settled_by"].as_str();
            if ids.contains_key(key) || settled_by.is_some_and(|other| !ids.contains_key(other)) {
                continue;
            }
            let country = Country::from_stored(entry["country"].as_str().unwrap()).unwrap();
            let bank = match country {
                Country::Us => "Invented Bank US",
                Country::Fr => "Invented Bank FR",
            };
            let institution = add_institution(conn, bank, country).unwrap();
            let id = add_account(
                conn,
                &NewAccount {
                    institution,
                    name: key.to_string(),
                    kind: AccountType::from_stored(entry["type"].as_str().unwrap()).unwrap(),
                    currency: Currency::from_code(entry["currency"].as_str().unwrap()).unwrap(),
                    country,
                    number_last4: entry["last4"].as_str().map(String::from),
                    settled_by: settled_by.map(|other| ids[other]),
                },
            )
            .unwrap();
            ids.insert(key.to_string(), id);
        }
        assert!(
            ids.len() > before,
            "expected.json names a settling account it lacks"
        );
    }
    ids
}

/// `import_file` with the default settings and no QIF date order; panics unless the file was
/// imported.
pub fn import(conn: &mut rusqlite::Connection, account: AccountId, bytes: &[u8]) -> BatchReport {
    let request = ImportRequest {
        account,
        bytes,
        qif_date_order: None,
    };
    match import_file(conn, &request, &Settings::default()).unwrap() {
        ImportOutcome::Imported(report) => report,
        other => panic!("not imported: {other:?}"),
    }
}

/// A manual row written and committed: the cleaned description and fingerprint as an import
/// makes them, the lowest free ordinal, one Uncategorised split.
pub fn stored(
    conn: &mut rusqlite::Connection,
    account: AccountId,
    date: time::Date,
    minor: i64,
    description: &str,
    status: Status,
) -> TransactionId {
    let cleaned = clean_description(description);
    let print = fingerprint(account, date, minor, &cleaned);
    let tx = conn.transaction().unwrap();
    let ordinal = lowest_free_ordinal(&tx, account, &print, None).unwrap();
    let id = insert(
        &tx,
        &NewTransaction {
            account,
            posted_date: date,
            transaction_date: None,
            amount_minor: minor,
            original_description: description.to_string(),
            cleaned_description: cleaned,
            status,
            source_kind: SourceKind::Manual,
            source_id: None,
            fingerprint: print,
            fingerprint_ordinal: ordinal,
            batch: None,
            at: now_utc_text(),
        },
        &[split(minor)],
    )
    .unwrap();
    tx.commit().unwrap();
    id
}

/// Every table but `log` and SQLite's own: each row's values (NULL as "∅", a blob as hex)
/// joined by U+001F, rows ordered by their first column.
pub fn dump(conn: &rusqlite::Connection) -> BTreeMap<String, Vec<String>> {
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite_%' AND name != 'log' ORDER BY name",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut out = BTreeMap::new();
    for table in tables {
        let mut statement = conn
            .prepare(&format!("SELECT * FROM \"{table}\" ORDER BY 1"))
            .unwrap();
        let columns = statement.column_count();
        let rows: Vec<String> = statement
            .query_map([], |r| {
                (0..columns)
                    .map(|i| Ok(value_text(r.get_ref(i)?)))
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map(|values| values.join("\u{1f}"))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        out.insert(table, rows);
    }
    out
}

/// `dump` without the `import_batches` table, whose row stays after an undo.
pub fn dump_without_batches(conn: &rusqlite::Connection) -> BTreeMap<String, Vec<String>> {
    let mut all = dump(conn);
    all.remove("import_batches");
    all
}

fn value_text(value: ValueRef<'_>) -> String {
    match value {
        ValueRef::Null => "∅".to_string(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(x) => x.to_string(),
        ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
        ValueRef::Blob(bytes) => bytes.iter().map(|b| format!("{b:02x}")).collect(),
    }
}
