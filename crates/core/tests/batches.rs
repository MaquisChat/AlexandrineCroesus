//! Import batches, the review queue and undo (docs/plans/stage-2-ledger-import.md, tasks 2.9a
//! and 2.9b): a file imported once and only once, overlapping files, rows that need the owner,
//! the closing balance, answers to questions, saved mappings, and an undo that puts back exactly
//! what was there, on the invented bank files under `fixtures/bank/`.

mod support;
use support::*;

use croesus_core::import::batch::{ImportOutcome, ImportRequest, import_file, undo};
use croesus_core::import::profile::{heading_fingerprint, save_mapping, saved_mappings};
use croesus_core::ledger::accounts::close_account;
use croesus_core::ledger::review::{Resolution, ReviewItem, ReviewKind, open_items, resolve};
use croesus_core::ledger::transactions::set_splits;
use croesus_core::ledger::{AccountId, BatchId, ReviewId, Status, TransactionId, check_invariants};
use croesus_core::settings::Settings;
use croesus_core::time::now_utc_text;
use croesus_core::vault::VaultSession;

fn setup() -> (
    tempfile::TempDir,
    VaultSession,
    std::collections::BTreeMap<String, AccountId>,
) {
    let (dir, s) = invented_vault();
    let acc = fixture_accounts(s.conn());
    (dir, s, acc)
}

fn request(account: AccountId, bytes: &[u8]) -> ImportRequest<'_> {
    ImportRequest {
        account,
        bytes,
        qif_date_order: None,
    }
}

const ONE_ROW: &[u8] =
    b"Date,Description,Amount,Balance\n09/03/2026,BRASSFERN COFFEE CO,-4.50,100.00\n";

/// Two loose candidates: a new row and a question naming the nearer.
fn duplicate(s: &mut VaultSession, a: AccountId) -> (ReviewItem, TransactionId) {
    stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 1),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let near = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 2),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    assert_eq!(import(s.conn_mut(), a, ONE_ROW).review, 1);
    (open_items(s.conn()).unwrap().remove(0), near)
}

fn distinct(key: &str) -> i64 {
    expected()["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["key"] == key)
        .unwrap()["distinct"]
        .as_i64()
        .unwrap()
}

#[test]
fn import_creates_rows_splits_and_raw_records() {
    let (_dir, mut s, acc) = setup();
    let n = expected_rows("us-checking-1.csv") as i64;
    let report = import(
        s.conn_mut(),
        acc["us-checking"],
        &fixture("bank/us-checking-1.csv"),
    );
    assert_eq!(
        (
            report.rows as i64,
            report.created as i64,
            report.merged,
            report.review
        ),
        (n, n, 0, 0)
    );
    for table in ["transactions", "splits", "raw_records"] {
        assert_eq!(count(s.conn(), &format!("SELECT count(*) FROM {table}")), n);
    }
    assert_eq!(
        count(
            s.conn(),
            "SELECT count(*) FROM transactions WHERE source_kind = 'file' AND status = 'posted' AND import_batch_id = 1 AND created_at = updated_at"
        ),
        n
    );
    assert_eq!(
        count(
            s.conn(),
            "SELECT count(*) FROM import_batches WHERE profile_id = 'inv-us-checking' AND rows_created = rows_read AND undone_at IS NULL"
        ),
        1
    );
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

#[test]
fn same_file_again_creates_nothing_and_says_so() {
    let (_dir, mut s, acc) = setup();
    let bytes = fixture("bank/fr-checking-1.csv");
    import(s.conn_mut(), acc["fr-checking"], &bytes);
    let before = dump(s.conn());
    assert!(matches!(
        import_file(
            s.conn_mut(),
            &request(acc["fr-checking"], &bytes),
            &Settings::default()
        )
        .unwrap(),
        ImportOutcome::AlreadyImported { batch: BatchId(1) }
    ));
    assert_eq!(dump(s.conn()), before);
}

#[test]
fn overlapping_file_adds_only_the_new_rows() {
    let (_dir, mut s, acc) = setup();
    for (key, one, two) in [
        (
            "us-checking",
            "bank/us-checking-1.csv",
            "bank/us-checking-2.csv",
        ),
        (
            "fr-ofx-bank",
            "bank/fr-ofx-bank-1.ofx",
            "bank/fr-ofx-bank-2.ofx",
        ),
        ("us-qif", "bank/us-qif-1.qif", "bank/us-qif-2.qif"),
    ] {
        import(s.conn_mut(), acc[key], &fixture(one));
        let second = import(s.conn_mut(), acc[key], &fixture(two));
        assert_eq!(
            (second.created + second.merged, second.review),
            (second.rows, 0)
        );
        assert_eq!(
            count(
                s.conn(),
                &format!(
                    "SELECT count(*) FROM transactions WHERE account_id = {}",
                    acc[key].0
                )
            ),
            distinct(key)
        );
        // The second twin.
        assert_eq!(
            count(
                s.conn(),
                &format!(
                    "SELECT count(*) FROM transactions WHERE account_id = {} AND posted_date = '2026-09-24' AND fingerprint_ordinal = 1",
                    acc[key].0
                )
            ),
            1
        );
    }
}

#[test]
fn unreadable_amount_becomes_a_review_item_not_a_row() {
    let (_dir, mut s, acc) = setup();
    let report = import(
        s.conn_mut(),
        acc["fr-savings"],
        &fixture("bank/broken/csv-other-currency.csv"),
    );
    assert_eq!((report.review, report.created), (1, report.rows - 1));
    let items = open_items(s.conn()).unwrap();
    assert_eq!(
        (
            items[0].kind,
            items[0].reason.as_str(),
            items[0].transaction
        ),
        (ReviewKind::UnreadableRow, "amount.other_currency", None)
    );
    assert!(items[0].raw_record.is_some());
}

#[test]
fn broken_file_closed_account_and_wrong_account_import_nothing() {
    let (_dir, mut s, acc) = setup();
    close_account(s.conn(), acc["us-card"]).unwrap();
    let before = dump(s.conn());
    let mut fail = |key: &str, file: &str| {
        import_file(
            s.conn_mut(),
            &request(acc[key], &fixture(file)),
            &Settings::default(),
        )
        .err()
        .unwrap()
        .code()
    };
    assert_eq!(
        fail("fr-checking", "bank/broken/csv-extra-footer.csv"),
        "import.csv.column_count"
    );
    // The file's last four characters are another account's.
    assert_eq!(
        fail("fr-ofx-card", "bank/fr-ofx-bank-1.ofx"),
        "import.account_mismatch"
    );
    assert_eq!(
        fail("us-card", "bank/us-card-1.csv"),
        "ledger.account_closed"
    );
    assert_eq!(dump(s.conn()), before);
}

#[test]
fn closing_balance_disagreement_is_a_review_item_and_does_not_block() {
    let (_dir, mut s, acc) = setup();
    import(
        s.conn_mut(),
        acc["fr-ofx-bank"],
        &fixture("bank/fr-ofx-bank-1.ofx"),
    );
    assert!(open_items(s.conn()).unwrap().is_empty());
    let mut bytes = fixture("bank/fr-ofx-bank-2.ofx");
    let at = bytes.windows(8).position(|w| w == b"<BALAMT>").unwrap() + 8;
    bytes.insert(at, b'9'); // one more leading digit
    assert_eq!(import(s.conn_mut(), acc["fr-ofx-bank"], &bytes).review, 1);
    let items = open_items(s.conn()).unwrap();
    assert_eq!(
        (items[0].kind, items[0].reason.as_str()),
        (ReviewKind::BalanceMismatch, "balance.mismatch")
    );
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE account_id = {}",
                acc["fr-ofx-bank"].0
            )
        ),
        distinct("fr-ofx-bank")
    );
    assert_eq!(
        resolve(s.conn_mut(), items[0].id, Resolution::Merged)
            .unwrap_err()
            .code(),
        "review.resolution_not_allowed"
    );
}

#[test]
fn resolving_records_the_answer_and_a_merge_keeps_the_raw_record() {
    let (_dir, mut s, acc) = setup();
    let (item, near) = duplicate(&mut s, acc["us-checking"]);
    assert_eq!(
        (item.kind, item.candidate),
        (ReviewKind::PossibleDuplicate, Some(near))
    );
    resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap();
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 2);
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM raw_records WHERE outcome = 'merged' AND transaction_id = {}",
                near.0
            )
        ),
        1
    );
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM review_items WHERE id = {} AND resolution = 'merged' AND resolved_at IS NOT NULL AND transaction_id IS NULL",
                item.id.0
            )
        ),
        1
    );
    for answer in [Resolution::KeptBoth, Resolution::Dismissed] {
        let (_d, mut t, acc) = setup();
        let (item, _) = duplicate(&mut t, acc["us-checking"]);
        resolve(t.conn_mut(), item.id, answer).unwrap();
        assert_eq!(
            (
                count(t.conn(), "SELECT count(*) FROM transactions"),
                open_items(t.conn()).unwrap().len()
            ),
            (3, 0)
        );
    }
    assert_eq!(
        resolve(s.conn_mut(), ReviewId(99), Resolution::Dismissed)
            .unwrap_err()
            .code(),
        "review.not_found"
    );
}

#[test]
fn merge_is_refused_when_the_candidate_is_gone() {
    let (_dir, mut s, acc) = setup();
    let (item, near) = duplicate(&mut s, acc["us-checking"]);
    // As an undo of the candidate's batch would.
    s.conn()
        .execute("DELETE FROM transactions WHERE id = ?1", [near.0])
        .unwrap();
    assert_eq!(
        resolve(s.conn_mut(), item.id, Resolution::Merged)
            .unwrap_err()
            .code(),
        "review.resolution_not_allowed"
    );
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 2);
}

#[test]
fn a_merge_by_answer_is_found_by_the_next_overlapping_file() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let (item, near) = duplicate(&mut s, a);
    // The pending row took the file row's fields.
    resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap();
    let next = import(
        s.conn_mut(),
        a,
        b"Date,Description,Amount,Balance\n09/03/2026,BRASSFERN COFFEE CO,-4.50,100.00\n09/04/2026,WRENFIELD BOOKS,-12.00,88.00\n",
    );
    assert_eq!((next.merged, next.created, next.review), (1, 1, 0));
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND status = 'posted' AND posted_date = '2026-09-03'",
                near.0
            )
        ),
        1
    );
}

#[test]
fn answering_merged_replaces_a_pending_hold_with_its_posted_amount() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let hold = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 2),
        -400,
        "Brassfern coffee co",
        Status::Pending,
    );
    assert_eq!(import(s.conn_mut(), a, ONE_ROW).review, 1);
    let question = open_items(s.conn()).unwrap()[0].id; // match.pending_amount_changed
    resolve(s.conn_mut(), question, Resolution::Merged).unwrap();
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND amount_minor = -450 AND status = 'posted'",
                hold.0
            )
        ),
        1
    );
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 1);
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

#[test]
fn same_file_into_another_account_is_refused() {
    let (_dir, mut s, acc) = setup();
    let bytes = fixture("bank/us-checking-1.csv");
    import(s.conn_mut(), acc["us-checking"], &bytes);
    let before = dump(s.conn());
    assert!(matches!(
        import_file(
            s.conn_mut(),
            &request(acc["us-qif"], &bytes),
            &Settings::default()
        )
        .unwrap(),
        ImportOutcome::AlreadyImported { batch: BatchId(1) }
    ));
    assert_eq!(dump(s.conn()), before);
}

fn coffee(qif: bool, day: u8) -> Vec<u8> {
    if qif {
        format!("!Type:Bank\nD09/{day}/2026\nT-4.50\nPBRASSFERN COFFEE CO\n^\n")
    } else {
        format!("Date,Description,Amount,Balance\n09/{day}/2026,BRASSFERN COFFEE CO,-4.50,100.00\n")
    }
    .into_bytes()
}

#[test]
fn once_manual_row_is_protected_like_a_file_row() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 12),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    // The 09-12 entry became the file's 09-13 row; the 09-18 coffee is a new purchase.
    assert_eq!(import(s.conn_mut(), a, &coffee(false, 13)).merged, 1);
    assert_eq!(import(s.conn_mut(), a, &coffee(false, 18)).created, 1);
}

#[test]
fn row_merged_from_another_profile_is_protected_for_both() {
    for first_is_qif in [false, true] {
        let (_dir, mut s, acc) = setup();
        let a = acc["us-checking"];
        import(s.conn_mut(), a, &coffee(first_is_qif, 13));
        assert_eq!(
            import(s.conn_mut(), a, &coffee(!first_is_qif, 13)).merged,
            1
        );
        assert_eq!(
            import(s.conn_mut(), a, &coffee(!first_is_qif, 18)).created,
            1
        );
    }
}

#[test]
fn saved_mapping_is_used_on_the_next_import() {
    let (_dir, mut s, acc) = setup();
    let bytes = fixture("bank/broken/csv-columns-reordered.csv");
    assert!(matches!(
        import_file(
            s.conn_mut(),
            &request(acc["us-checking"], &bytes),
            &Settings::default()
        )
        .unwrap(),
        ImportOutcome::NeedsMapping(_)
    ));
    let id = format!(
        "mapping-{}",
        &heading_fingerprint(&["Date", "Amount", "Description", "Balance"])[..12]
    );
    let toml = include_str!("../../../data/import-profiles/inv-us-checking.toml")
        .replace("inv-us-checking", &id)
        .replace("\"Description\", \"Amount\"", "\"Amount\", \"Description\"")
        .replace("columns = [1]", "columns = [2]")
        .replace("column = 2", "column = 1");
    save_mapping(s.conn(), &toml).unwrap();
    import(s.conn_mut(), acc["us-checking"], &bytes);
    // The id must carry the heading fingerprint.
    assert_eq!(
        save_mapping(s.conn(), &toml.replace(&id, "mapping-000000000000"))
            .unwrap_err()
            .code(),
        "import.profile_invalid"
    );
}

// Added beside the plan's tests (note 0017).

/// A question names its candidate without claiming it, so a later row of the same file can merge
/// into that candidate (note 0016); answering `Merged` would then join two rows of one file,
/// which never merge (docs/design.md section 11.1).
#[test]
fn merge_is_refused_when_a_row_of_the_same_file_merged_into_the_candidate() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 1),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let near = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 2),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    // 09-03: two open candidates, a question naming 09-02. 09-09: only 09-02 is within 7 days.
    let report = import(
        s.conn_mut(),
        a,
        b"Date,Description,Amount,Balance\n09/03/2026,BRASSFERN COFFEE CO,-4.50,100.00\n09/09/2026,BRASSFERN COFFEE CO,-4.50,95.50\n",
    );
    assert_eq!((report.created, report.merged, report.review), (1, 1, 1));
    let item = open_items(s.conn()).unwrap().remove(0);
    assert_eq!(item.candidate, Some(near));
    let before = dump(s.conn());
    assert_eq!(
        resolve(s.conn_mut(), item.id, Resolution::Merged)
            .unwrap_err()
            .code(),
        "review.resolution_not_allowed"
    );
    assert_eq!(dump(s.conn()), before);
    resolve(s.conn_mut(), item.id, Resolution::KeptBoth).unwrap();
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 3);
}

/// `Merged` needs rows with no transfer partner and the same amount; `Linked` waits for task
/// 2.10; an answered item is not found again.
#[test]
fn merge_is_refused_for_a_linked_row_and_linked_waits() {
    let (_dir, mut s, acc) = setup();
    let (item, near) = duplicate(&mut s, acc["us-checking"]);
    let other = stored(
        s.conn_mut(),
        acc["us-qif"],
        ymd(2026, 9, 2),
        450,
        "Brassfern coffee",
        Status::Posted,
    );
    s.conn()
        .execute_batch(&format!(
            "UPDATE transactions SET transfer_partner_id = {} WHERE id = {}; \
             UPDATE transactions SET transfer_partner_id = {} WHERE id = {};",
            other.0, near.0, near.0, other.0
        ))
        .unwrap();
    for answer in [Resolution::Merged, Resolution::Linked] {
        assert_eq!(
            resolve(s.conn_mut(), item.id, answer).unwrap_err().code(),
            "review.resolution_not_allowed"
        );
    }
    resolve(s.conn_mut(), item.id, Resolution::Dismissed).unwrap();
    assert_eq!(
        resolve(s.conn_mut(), item.id, Resolution::KeptBoth)
            .unwrap_err()
            .code(),
        "review.not_found"
    );
}

/// A merge into a pending or manual row writes the `matched` row, then one row per changed field
/// with its old value, then `updated_at`; a merge into a posted file row that changes nothing
/// writes only `matched` and leaves `updated_at` as it was.
#[test]
fn merges_leave_change_rows_holding_the_old_values() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let manual = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 12),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let created_at: String = s
        .conn()
        .query_row(
            "SELECT created_at FROM transactions WHERE id = ?1",
            [manual.0],
            |r| r.get(0),
        )
        .unwrap();
    let old_print: String = s
        .conn()
        .query_row(
            "SELECT fingerprint FROM transactions WHERE id = ?1",
            [manual.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(import(s.conn_mut(), a, &coffee(false, 13)).merged, 1);
    let changes: Vec<(i64, String, Option<String>)> = s
        .conn()
        .prepare("SELECT transaction_id, field, old_value FROM import_changes WHERE batch_id = 1 ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let text = |t: &str| Some(t.to_string());
    assert_eq!(
        changes,
        [
            (manual.0, "matched".to_string(), None),
            (manual.0, "posted_date".to_string(), text("2026-09-12")),
            (
                manual.0,
                "cleaned_description".to_string(),
                text("BRASSFERN COFFEE")
            ),
            (manual.0, "fingerprint".to_string(), Some(old_print)),
            (manual.0, "source_kind".to_string(), text("manual")),
            (manual.0, "status".to_string(), text("pending")),
            (manual.0, "updated_at".to_string(), Some(created_at.clone())),
        ]
    );
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND original_description = 'Brassfern coffee' \
                 AND source_kind = 'file' AND status = 'posted' AND import_batch_id IS NULL AND updated_at > '{created_at}'",
                manual.0
            )
        ),
        1
    );

    // The same row again in another file: a fingerprint merge into a posted file row.
    let before: String = s
        .conn()
        .query_row(
            "SELECT updated_at FROM transactions WHERE id = ?1",
            [manual.0],
            |r| r.get(0),
        )
        .unwrap();
    let mut again = coffee(false, 13);
    again.extend_from_slice(b"09/14/2026,WRENFIELD BOOKS,-12.00,88.00\n");
    assert_eq!(import(s.conn_mut(), a, &again).merged, 1);
    assert_eq!(
        count(
            s.conn(),
            "SELECT count(*) FROM import_changes WHERE batch_id = 2"
        ),
        1
    );
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM import_changes WHERE batch_id = 2 AND field = 'matched' \
                 AND old_value IS NULL AND transaction_id = {}",
                manual.0
            )
        ),
        1
    );
    let after: String = s
        .conn()
        .query_row(
            "SELECT updated_at FROM transactions WHERE id = ?1",
            [manual.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(after, before);
}

/// Answering `Merged` for a changed pending amount records the amount and the old split under
/// the item's batch; a later file that merged into the deleted row keeps its change row, now
/// on the candidate, so the candidate's state still depends on that later batch.
#[test]
fn answered_merge_records_its_changes_under_the_items_batch() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let hold = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 2),
        -400,
        "Brassfern coffee co",
        Status::Pending,
    );
    let old_split: i64 = s
        .conn()
        .query_row(
            "SELECT id FROM splits WHERE transaction_id = ?1",
            [hold.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(import(s.conn_mut(), a, ONE_ROW).review, 1);
    // A second file holding the same row merges into the new row by its fingerprint.
    let mut overlap = ONE_ROW.to_vec();
    overlap.extend_from_slice(b"09/04/2026,WRENFIELD BOOKS,-12.00,88.00\n");
    let second = import(s.conn_mut(), a, &overlap);
    assert_eq!((second.merged, second.review), (1, 0));
    let question = open_items(s.conn()).unwrap()[0].id;
    resolve(s.conn_mut(), question, Resolution::Merged).unwrap();
    let fields: Vec<(String, Option<String>)> = s
        .conn()
        .prepare("SELECT field, old_value FROM import_changes WHERE batch_id = 1 AND transaction_id = ?1 ORDER BY id")
        .unwrap()
        .query_map([hold.0], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let names: Vec<&str> = fields.iter().map(|(field, _)| field.as_str()).collect();
    assert_eq!(
        names,
        [
            "matched",
            "posted_date",
            "fingerprint",
            "source_kind",
            "status",
            "amount_minor",
            "splits",
            "updated_at"
        ]
    );
    assert_eq!(fields[5].1.as_deref(), Some("-400"));
    assert_eq!(
        fields[6].1.as_deref(),
        Some(format!("[[{old_split},1,-400,null,null]]").as_str())
    );
    // The second file's `matched` row now names the hold, and its raw record too.
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM import_changes WHERE batch_id = 2 AND field = 'matched' AND transaction_id = {}",
                hold.0
            )
        ),
        1
    );
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM raw_records WHERE outcome = 'merged' AND transaction_id = {}",
                hold.0
            )
        ),
        2
    );
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 2);
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

/// Each import writes one log row naming its batch, and nothing else; a QIF file whose dates
/// fit both orders, an account that does not exist and an unknown layout import nothing.
#[test]
fn log_row_and_files_that_stop_before_writing() {
    let (_dir, mut s, acc) = setup();
    let report = import(s.conn_mut(), acc["us-qif"], &fixture("bank/us-qif-1.qif"));
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM log WHERE code = 'import.committed' AND rows = '[{}]'",
                report.batch.0
            )
        ),
        1
    );
    let before = dump(s.conn());
    let outcome = |s: &mut VaultSession, account: AccountId, file: &str| {
        import_file(
            s.conn_mut(),
            &request(account, &fixture(file)),
            &Settings::default(),
        )
    };
    assert!(matches!(
        outcome(&mut s, acc["us-qif"], "bank/broken/qif-ambiguous-dates.qif").unwrap(),
        ImportOutcome::NeedsDateOrder
    ));
    assert!(matches!(
        outcome(&mut s, acc["us-checking"], "bank/broken/csv-unknown.csv").unwrap(),
        ImportOutcome::NeedsMapping(_)
    ));
    assert_eq!(
        outcome(&mut s, AccountId(99), "bank/us-qif-2.qif")
            .unwrap_err()
            .code(),
        "ledger.account_not_found"
    );
    assert_eq!(dump(s.conn()), before);
    // A request prints the size of the file, never its bytes.
    let shown = format!("{:?}", request(acc["us-qif"], b"CANARY-7QX2M9KA"));
    assert!(
        !shown.contains("CANARY") && shown.contains("bytes_len: 15"),
        "{shown}"
    );
}

/// A mapping's id must carry its heading's fingerprint and its heading must not be a built-in
/// one; a second mapping for the same heading replaces the first.
#[test]
fn mapping_rules_name_their_field_and_a_new_mapping_replaces_the_old() {
    let (_dir, s, _acc) = setup();
    let built = include_str!("../../../data/import-profiles/inv-us-checking.toml");
    let print = heading_fingerprint(&["Date", "Description", "Amount", "Balance"]);
    let field = |text: &str| save_mapping(s.conn(), text).unwrap_err().to_string();
    assert_eq!(field(built), "import.profile_invalid field=id");
    assert_eq!(
        field(&built.replace("inv-us-checking", &format!("mapping-{}", &print[..12]))),
        "import.profile_invalid field=heading"
    );
    let cells = ["Day", "Description", "Amount", "Balance"];
    let id = format!("mapping-{}", &heading_fingerprint(&cells)[..12]);
    let mapping = built
        .replace("inv-us-checking", &id)
        .replace("[\"Date\",", "[\"Day\",");
    save_mapping(s.conn(), &mapping).unwrap();
    save_mapping(
        s.conn(),
        &mapping.replace("Invented US checking account", "Renamed"),
    )
    .unwrap();
    let saved = saved_mappings(s.conn()).unwrap();
    assert_eq!(
        saved
            .iter()
            .map(|p| (p.id.as_str(), p.name.as_str()))
            .collect::<Vec<_>>(),
        [(id.as_str(), "Renamed")]
    );
}

// Task 2.9b: undo.

#[test]
fn import_then_undo_restores_every_table() {
    let (_dir, mut s, acc) = setup();
    import(
        s.conn_mut(),
        acc["us-checking"],
        &fixture("bank/us-checking-1.csv"),
    );
    // The French file's posted row replaces this one, and undo must put it back.
    stored(
        s.conn_mut(),
        acc["fr-checking"],
        ymd(2026, 9, 16),
        100000,
        "Virement recu",
        Status::Pending,
    );
    for (key, file) in [
        ("us-checking", "bank/us-checking-2.csv"),
        ("fr-checking", "bank/fr-checking-1.csv"),
        ("fr-ofx-card", "bank/fr-ofx-card-1.ofx"),
        ("us-qif", "bank/us-qif-1.qif"),
    ] {
        let before = dump_without_batches(s.conn());
        let report = import(s.conn_mut(), acc[key], &fixture(file));
        assert!(report.created > 0);
        let undone = undo(s.conn_mut(), report.batch, false).unwrap();
        assert_eq!((undone.removed, undone.edited_since), (report.created, 0));
        assert_eq!(dump_without_batches(s.conn()), before, "{file}");
        // The batch row stays.
        assert_eq!(
            count(
                s.conn(),
                &format!(
                    "SELECT count(*) FROM import_batches WHERE id = {} AND undone_at IS NOT NULL",
                    report.batch.0
                )
            ),
            1
        );
    }
    // An undone file may be imported again.
    import(s.conn_mut(), acc["us-qif"], &fixture("bank/us-qif-1.qif"));
}

#[test]
fn undo_needs_confirmation_when_the_owner_edited_a_row() {
    let (_dir, mut s, acc) = setup();
    let report = import(s.conn_mut(), acc["us-card"], &fixture("bank/us-card-1.csv"));
    s.conn()
        .execute(
            "UPDATE transactions SET updated_at = '2030-01-01T00:00:00.000000Z' WHERE id = (SELECT min(id) FROM transactions)",
            [],
        )
        .unwrap();
    assert_eq!(
        undo(s.conn_mut(), report.batch, false).unwrap_err().code(),
        "import.undo_needs_confirmation"
    );
    assert_eq!(
        undo(s.conn_mut(), report.batch, true).unwrap().edited_since,
        1
    );
    assert_eq!(
        undo(s.conn_mut(), report.batch, true).unwrap_err().code(),
        "import.already_undone"
    );
    assert_eq!(
        undo(s.conn_mut(), BatchId(99), true).unwrap_err().code(),
        "import.batch_not_found"
    );
}

#[test]
fn undo_is_refused_while_a_later_batch_depends_on_it() {
    let (_dir, mut s, acc) = setup();
    let first = import(s.conn_mut(), acc["us-qif"], &fixture("bank/us-qif-1.qif"));
    let second = import(s.conn_mut(), acc["us-qif"], &fixture("bank/us-qif-2.qif"));
    assert_eq!(
        undo(s.conn_mut(), first.batch, false).unwrap_err().code(),
        "import.undo_blocked"
    );
    undo(s.conn_mut(), second.batch, false).unwrap();
    undo(s.conn_mut(), first.batch, false).unwrap();
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 0);
}

#[test]
fn undo_is_blocked_by_a_merge_answered_into_its_row() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let first = import(s.conn_mut(), a, &coffee(false, 15));
    let second = import(
        s.conn_mut(),
        a,
        b"Date,Description,Amount,Balance\n09/13/2026,WRENFIELD BOOKS,-12.00,88.00\n09/16/2026,BRASSFERN COFFEE,-4.50,83.50\n09/18/2026,PINDLEWICK GROCERS,-20.00,63.50\n",
    );
    // A same-source look-alike of the 09-15 row, and no merge.
    assert_eq!(second.review, 1);
    let question = open_items(s.conn()).unwrap()[0].id;
    resolve(s.conn_mut(), question, Resolution::Merged).unwrap();
    assert_eq!(
        undo(s.conn_mut(), first.batch, false).unwrap_err().code(),
        "import.undo_blocked"
    );
    // The answer belongs to the second batch, whose undo throws it away: it asks first
    // (2026-12-17, note 0018).
    assert_eq!(
        undo(s.conn_mut(), second.batch, false).unwrap_err().code(),
        "import.undo_needs_confirmation"
    );
    undo(s.conn_mut(), second.batch, true).unwrap();
    undo(s.conn_mut(), first.batch, false).unwrap();
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 0);
}

// Added beside the plan's tests for task 2.9b (note 0018).

/// The French file's posted row merges into the pending manual row of the plan's test, and the
/// undo puts every field of that row back; the log names the batch; a refused undo changes
/// nothing.
#[test]
fn undo_puts_a_merged_pending_row_back_and_logs_the_batch() {
    let (_dir, mut s, acc) = setup();
    let pending = stored(
        s.conn_mut(),
        acc["fr-checking"],
        ymd(2026, 9, 16),
        100000,
        "Virement recu",
        Status::Pending,
    );
    let before = dump_without_batches(s.conn());
    let report = import(
        s.conn_mut(),
        acc["fr-checking"],
        &fixture("bank/fr-checking-1.csv"),
    );
    assert_eq!(report.merged, 1);
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND status = 'posted' AND source_kind = 'file'",
                pending.0
            )
        ),
        1
    );
    // A refused undo writes nothing, not even a log row.
    s.conn()
        .execute(
            "UPDATE transactions SET updated_at = '2030-01-01T00:00:00.000000Z' \
             WHERE id = (SELECT max(id) FROM transactions)",
            [],
        )
        .unwrap();
    let refused = dump(s.conn());
    let logged = count(s.conn(), "SELECT count(*) FROM log");
    assert_eq!(
        undo(s.conn_mut(), report.batch, false)
            .unwrap_err()
            .to_string(),
        "import.undo_needs_confirmation edited=1"
    );
    assert_eq!(dump(s.conn()), refused);
    assert_eq!(count(s.conn(), "SELECT count(*) FROM log"), logged);

    let undone = undo(s.conn_mut(), report.batch, true).unwrap();
    assert_eq!(
        (undone.removed, undone.restored, undone.edited_since),
        (report.created, 1, 1)
    );
    assert_eq!(dump_without_batches(s.conn()), before);
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM log WHERE code = 'import.undone' AND rows = '[{}]'",
                report.batch.0
            )
        ),
        1
    );
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

/// An answer that gave a pending hold its posted amount is undone with the batch that asked:
/// the amount, the old split under its own id and every field come back, once the later file
/// that merged into the answered row is undone first.
#[test]
fn undo_puts_back_the_amount_and_split_an_answer_changed() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 2),
        -400,
        "Brassfern coffee co",
        Status::Pending,
    );
    let before = dump_without_batches(s.conn());
    let first = import(s.conn_mut(), a, ONE_ROW);
    assert_eq!(first.review, 1);
    let mut overlap = ONE_ROW.to_vec();
    overlap.extend_from_slice(b"09/04/2026,WRENFIELD BOOKS,-12.00,88.00\n");
    let second = import(s.conn_mut(), a, &overlap);
    let question = open_items(s.conn()).unwrap()[0].id;
    resolve(s.conn_mut(), question, Resolution::Merged).unwrap();
    assert_eq!(
        undo(s.conn_mut(), first.batch, false)
            .unwrap_err()
            .to_string(),
        format!("import.undo_blocked by={}", second.batch.0)
    );
    let undone = undo(s.conn_mut(), second.batch, false).unwrap();
    assert_eq!(
        (undone.removed, undone.restored, undone.edited_since),
        (1, 0, 0)
    );
    // The undo throws the owner's `Merged` answer away, so it asks first (review of 2.9b).
    let refused = dump(s.conn());
    assert_eq!(
        undo(s.conn_mut(), first.batch, false)
            .unwrap_err()
            .to_string(),
        "import.undo_needs_confirmation edited=1"
    );
    assert_eq!(dump(s.conn()), refused);
    let undone = undo(s.conn_mut(), first.batch, true).unwrap();
    assert_eq!(
        (undone.removed, undone.restored, undone.edited_since),
        (0, 1, 1)
    );
    assert_eq!(dump_without_batches(s.conn()), before);
}

/// A question asked by an earlier file and answered after a later file merged into its
/// candidate: the answer's change rows come after the later file's. Undoing the later file keeps
/// what the answer wrote and hands it the value from before both, so that undoing the earlier
/// file then puts back exactly what was there before either.
#[test]
fn an_answer_recorded_after_a_later_file_is_undone_exactly() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-card"];
    let candidate = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 2),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 5),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let before = dump_without_batches(s.conn());
    // Two open candidates: a question naming the nearer, 09-02.
    let first = import(
        s.conn_mut(),
        a,
        b"Transaction Date,Posted Date,Description,Amount\n09/02/2026,09/03/2026,BRASSFERN COFFEE CO,4.50\n",
    );
    assert_eq!(first.review, 1);
    // 08-26 is within seven days of 09-02 only: the later file merges into the candidate.
    let second = import(
        s.conn_mut(),
        a,
        b"!Type:Bank\nD08/26/2026\nT-4.50\nPBRASSFERN COFFEE CO\n^\n",
    );
    assert_eq!(second.merged, 1);
    let question = open_items(s.conn()).unwrap()[0].id;
    resolve(s.conn_mut(), question, Resolution::Merged).unwrap();
    // The answer filled the candidate's transaction date, under the first batch.
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM import_changes WHERE batch_id = {} AND transaction_id = {} \
                 AND field IN ('transaction_date', 'updated_at')",
                first.batch.0, candidate.0
            )
        ),
        2
    );
    assert_eq!(
        undo(s.conn_mut(), first.batch, false).unwrap_err().code(),
        "import.undo_blocked"
    );
    undo(s.conn_mut(), second.batch, false).unwrap();
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND status = 'pending' \
                 AND transaction_date = '2026-09-02'",
                candidate.0
            )
        ),
        1
    );
    // The first batch's question was answered `Merged`: its undo asks first.
    assert_eq!(
        undo(s.conn_mut(), first.batch, true).unwrap().edited_since,
        1
    );
    assert_eq!(dump_without_batches(s.conn()), before);
}

/// A later file that filled a field of the answered row is undone first; what it wrote into
/// that row is gone with the row and is never put into the candidate, which keeps its own
/// value.
#[test]
fn a_later_files_change_to_an_answered_row_never_reaches_the_candidate() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-card"];
    let earlier = import(
        s.conn_mut(),
        a,
        b"Transaction Date,Posted Date,Description,Amount\n09/14/2026,09/15/2026,BRASSFERN COFFEE CO,4.50\n",
    );
    let before = dump_without_batches(s.conn());
    // Another source, the same amount, too few shared words: a question, and a new row.
    let asked = import(
        s.conn_mut(),
        a,
        b"!Type:Bank\nD09/16/2026\nT-4.50\nPBRASSFERN CAFE SHOP\n^\n",
    );
    assert_eq!((asked.created, asked.review), (1, 1));
    // The same row in the card's own layout merges into the new row by its fingerprint and
    // fills its transaction date.
    let later = import(
        s.conn_mut(),
        a,
        b"Transaction Date,Posted Date,Description,Amount\n09/15/2026,09/16/2026,BRASSFERN CAFE SHOP,4.50\n",
    );
    assert_eq!(later.merged, 1);
    let question = open_items(s.conn()).unwrap()[0].id;
    resolve(s.conn_mut(), question, Resolution::Merged).unwrap();
    assert_eq!(
        count(
            s.conn(),
            "SELECT count(*) FROM transactions WHERE transaction_date = '2026-09-14'"
        ),
        1
    );
    assert_eq!(
        undo(s.conn_mut(), asked.batch, false)
            .unwrap_err()
            .to_string(),
        format!("import.undo_blocked by={}", later.batch.0)
    );
    undo(s.conn_mut(), later.batch, false).unwrap();
    assert_eq!(
        count(
            s.conn(),
            "SELECT count(*) FROM transactions WHERE transaction_date = '2026-09-14'"
        ),
        1
    );
    // Its question was answered `Merged`: the undo asks first.
    undo(s.conn_mut(), asked.batch, true).unwrap();
    assert_eq!(dump_without_batches(s.conn()), before);
    undo(s.conn_mut(), earlier.batch, false).unwrap();
    assert_eq!(count(s.conn(), "SELECT count(*) FROM transactions"), 0);
}

/// A row outside the batch still linked to one of its rows is unlinked and gets one
/// Uncategorised split; a card counter-entry linked to one of its rows is deleted with it and
/// not counted.
#[test]
fn undo_unlinks_an_outside_partner_and_deletes_a_counter_entry() {
    let (_dir, mut s, acc) = setup();
    let batch = import(s.conn_mut(), acc["us-checking"], &coffee(false, 15));
    let row: i64 = count(s.conn(), "SELECT max(id) FROM transactions");
    let outside = stored(
        s.conn_mut(),
        acc["us-qif"],
        ymd(2026, 9, 15),
        450,
        "Invented transfer in",
        Status::Posted,
    );
    // Linked as a manual entry would link them (task 2.10), with no change row.
    s.conn()
        .execute_batch(&format!(
            "UPDATE transactions SET transfer_partner_id = {o} WHERE id = {row}; \
             UPDATE transactions SET transfer_partner_id = {row} WHERE id = {o}; \
             UPDATE splits SET category_id = 2 WHERE transaction_id IN ({o}, {row});",
            o = outside.0
        ))
        .unwrap();
    let undone = undo(s.conn_mut(), batch.batch, false).unwrap();
    assert_eq!((undone.removed, undone.restored), (1, 1));
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions t JOIN splits p ON p.transaction_id = t.id \
                 WHERE t.id = {} AND t.transfer_partner_id IS NULL AND t.updated_at != t.created_at \
                 AND p.category_id = 1 AND p.amount_minor = 450",
                outside.0
            )
        ),
        1
    );
    assert_eq!(count(s.conn(), "SELECT count(*) FROM splits"), 1);

    let settlement = import(
        s.conn_mut(),
        acc["us-checking"],
        b"Date,Description,Amount,Balance\n09/30/2026,INVENTED CARD PAYMENT,-300.00,100.00\n",
    );
    let paid: i64 = count(s.conn(), "SELECT max(id) FROM transactions");
    let counter = stored(
        s.conn_mut(),
        acc["us-card"],
        ymd(2026, 9, 30),
        30000,
        "Card settlement",
        Status::Posted,
    );
    s.conn()
        .execute_batch(&format!(
            "UPDATE transactions SET source_id = 'settlement:{paid}', transfer_partner_id = {paid} WHERE id = {c}; \
             UPDATE transactions SET transfer_partner_id = {c} WHERE id = {paid};",
            c = counter.0
        ))
        .unwrap();
    let undone = undo(s.conn_mut(), settlement.batch, false).unwrap();
    assert_eq!((undone.removed, undone.restored), (1, 0));
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id IN ({paid}, {})",
                counter.0
            )
        ),
        0
    );
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

/// A `review` change row reopens the item it names; the batch's own items go with it.
#[test]
fn undo_reopens_an_item_its_batch_answered() {
    let (_dir, mut s, acc) = setup();
    let (item, _) = duplicate(&mut s, acc["us-checking"]);
    resolve(s.conn_mut(), item.id, Resolution::KeptBoth).unwrap();
    let later = import(s.conn_mut(), acc["us-qif"], &coffee(true, 20));
    s.conn()
        .execute(
            "INSERT INTO import_changes (batch_id, transaction_id, field, old_value) \
             VALUES (?1, (SELECT max(id) FROM transactions), 'review', ?2)",
            [later.batch.0, item.id.0],
        )
        .unwrap();
    undo(s.conn_mut(), later.batch, false).unwrap();
    let open = open_items(s.conn()).unwrap();
    assert_eq!(
        (open.len(), open[0].id, open[0].resolution),
        (1, item.id, None)
    );
    assert!(open[0].resolved_at.is_none());
}

// Added for the review of tasks 2.8 to 2.9b (notes 0016, 0017 and 0018).

/// A file of `us-checking`'s CSV layout, or a bank QIF file, holding `rows` of (September day,
/// amount as written, description). A QIF file's days must be above 12, or its dates fit both
/// orders.
fn file_of(qif: bool, rows: &[(u8, &str, &str)]) -> Vec<u8> {
    let mut text = String::from(if qif {
        "!Type:Bank\n"
    } else {
        "Date,Description,Amount,Balance\n"
    });
    for (day, amount, description) in rows {
        if qif {
            text.push_str(&format!(
                "D09/{day:02}/2026\nT{amount}\nP{description}\n^\n"
            ));
        } else {
            text.push_str(&format!("09/{day:02}/2026,{description},{amount},100.00\n"));
        }
    }
    text.into_bytes()
}

/// The rows of the account's 4.50 purchases.
fn coffees(s: &VaultSession) -> i64 {
    count(
        s.conn(),
        "SELECT count(*) FROM transactions WHERE amount_minor = -450",
    )
}

/// A loose merge on the same day into a row another format created: that format's next file
/// finds the row by the fingerprint the merging row was read as, and asks nothing.
#[test]
fn a_loose_merge_into_another_formats_row_is_found_by_that_formats_next_file() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    import(s.conn_mut(), a, &coffee(false, 13));
    let merged = import(
        s.conn_mut(),
        a,
        &file_of(true, &[(13, "-4.50", "BRASSFERN COFFEE CO #12")]),
    );
    assert_eq!((merged.created, merged.merged, merged.review), (0, 1, 0));
    let next = import(
        s.conn_mut(),
        a,
        &file_of(
            true,
            &[
                (13, "-4.50", "BRASSFERN COFFEE CO #12"),
                (20, "-12.00", "WRENFIELD BOOKS"),
            ],
        ),
    );
    assert_eq!((next.created, next.merged, next.review), (1, 1, 0));
    assert_eq!(coffees(&s), 1);
}

/// A question answered `Merged` into a posted row: the deleted row's raw record, now on the
/// kept row, carries the fingerprint it was read as, so the next file of the deleted row's format
/// merges into the kept row by it, also when that file starts after the kept row's date.
#[test]
fn a_merge_answered_into_a_posted_row_is_found_by_the_next_file() {
    let cases = [
        (
            coffee(false, 13),
            file_of(true, &[(13, "-4.50", "BRASSFERN CAFE ROASTERY LLC")]),
            "match.different_wording",
            file_of(
                true,
                &[
                    (13, "-4.50", "BRASSFERN CAFE ROASTERY LLC"),
                    (20, "-12.00", "WRENFIELD BOOKS"),
                ],
            ),
        ),
        (
            coffee(false, 13),
            coffee(true, 14),
            "match.other_source_other_day",
            file_of(
                true,
                &[
                    (14, "-4.50", "BRASSFERN COFFEE CO"),
                    (20, "-12.00", "WRENFIELD BOOKS"),
                ],
            ),
        ),
        (
            coffee(false, 15),
            file_of(
                false,
                &[
                    (13, "-12.00", "WRENFIELD BOOKS"),
                    (16, "-4.50", "BRASSFERN COFFEE"),
                    (18, "-20.00", "PINDLEWICK GROCERS"),
                ],
            ),
            "match.same_source_lookalike",
            file_of(
                false,
                &[
                    (16, "-4.50", "BRASSFERN COFFEE"),
                    (20, "-9.00", "OKALOO RIDESHARE"),
                ],
            ),
        ),
    ];
    for (first, second, reason, next) in cases {
        let (_dir, mut s, acc) = setup();
        let a = acc["us-checking"];
        import(s.conn_mut(), a, &first);
        assert_eq!(import(s.conn_mut(), a, &second).review, 1, "{reason}");
        let item = open_items(s.conn()).unwrap().remove(0);
        assert_eq!(item.reason, reason);
        resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap();
        let after = import(s.conn_mut(), a, &next);
        assert_eq!(
            (after.created, after.merged, after.review),
            (1, 1, 0),
            "{reason}"
        );
        assert_eq!(coffees(&s), 1, "{reason}");
        assert!(check_invariants(s.conn()).unwrap().is_clean());
    }
}

/// Last week's coffee came from another format, which the new file never reached: the new
/// coffee a few days later is a new row and a question, never merged away (review focus 4).
#[test]
fn weekly_purchase_after_another_formats_row_is_asked_not_merged() {
    for second in [
        file_of(false, &[(18, "-4.50", "BRASSFERN COFFEE CO")]),
        file_of(
            false,
            &[
                (15, "-12.00", "WRENFIELD BOOKS"),
                (18, "-4.50", "BRASSFERN COFFEE CO"),
            ],
        ),
    ] {
        let (_dir, mut s, acc) = setup();
        let a = acc["us-checking"];
        import(s.conn_mut(), a, &coffee(true, 13));
        let report = import(s.conn_mut(), a, &second);
        assert_eq!((report.merged, report.review), (0, 1));
        assert_eq!(coffees(&s), 2);
        assert_eq!(
            open_items(s.conn()).unwrap()[0].reason,
            "match.other_source_other_day"
        );
    }
}

/// Twins read in two formats worded differently: the second format's two questions name the two
/// stored twins, one each, so both can be answered `Merged`; the next file of the second format
/// then finds both.
#[test]
fn twins_read_in_two_formats_can_both_be_merged() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let on_the_24th = |s: &VaultSession| {
        count(
            s.conn(),
            "SELECT count(*) FROM transactions WHERE posted_date = '2026-09-24'",
        )
    };
    import(
        s.conn_mut(),
        a,
        &file_of(
            false,
            &[
                (24, "-4.50", "BRASSFERN COFFEE CO"),
                (24, "-4.50", "BRASSFERN COFFEE CO"),
            ],
        ),
    );
    let twins = [
        (24, "-4.50", "BRASSFERN COFFEE CO PORTLAND"),
        (24, "-4.50", "BRASSFERN COFFEE CO PORTLAND"),
    ];
    assert_eq!(import(s.conn_mut(), a, &file_of(true, &twins)).review, 2);
    let items = open_items(s.conn()).unwrap();
    assert_ne!(items[0].candidate, items[1].candidate);
    for item in &items {
        resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap();
    }
    assert_eq!(on_the_24th(&s), 2);
    let mut again = twins.to_vec();
    again.push((25, "-12.00", "WRENFIELD BOOKS"));
    let next = import(s.conn_mut(), a, &file_of(true, &again));
    assert_eq!((next.created, next.merged, next.review), (1, 2, 0));
    assert_eq!(on_the_24th(&s), 2);
}

/// A `Merged` answer deletes a row that another open question names as its candidate: that
/// question now names the row the answer kept, and can be merged in turn.
#[test]
fn a_merged_answer_hands_other_questions_its_candidate() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    import(s.conn_mut(), a, &coffee(false, 15));
    import(
        s.conn_mut(),
        a,
        &file_of(
            false,
            &[
                (13, "-12.00", "WRENFIELD BOOKS"),
                (16, "-4.50", "BRASSFERN COFFEE"),
            ],
        ),
    );
    import(
        s.conn_mut(),
        a,
        &file_of(true, &[(16, "-4.50", "BRASSFERN ROASTERS PORTLAND OR")]),
    );
    let items = open_items(s.conn()).unwrap();
    assert_eq!(
        (items.len(), items[1].candidate, items[1].reason.as_str()),
        (2, items[0].transaction, "match.different_wording")
    );
    resolve(s.conn_mut(), items[0].id, Resolution::Merged).unwrap();
    let left = open_items(s.conn()).unwrap();
    assert_eq!(
        (left.len(), left[0].id, left[0].candidate),
        (1, items[1].id, items[0].candidate)
    );
    resolve(s.conn_mut(), left[0].id, Resolution::Merged).unwrap();
    assert_eq!(coffees(&s), 1);
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

/// A manual entry merged by a file, entered again by the owner, then the file undone: the new
/// entry holds the first one's old fingerprint and ordinal, so the first takes the lowest
/// ordinal free of it, and the undo goes through.
#[test]
fn undo_takes_another_ordinal_when_a_new_row_holds_the_old_one() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let first = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 10),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let report = import(s.conn_mut(), a, &coffee(false, 11));
    assert_eq!(report.merged, 1);
    let again = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 10),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let undone = undo(s.conn_mut(), report.batch, false).unwrap();
    assert_eq!((undone.removed, undone.restored), (0, 1));
    let ordinal = |s: &VaultSession, t: TransactionId| {
        count(
            s.conn(),
            &format!(
                "SELECT fingerprint_ordinal FROM transactions WHERE id = {} AND status = 'pending' \
                 AND source_kind = 'manual' AND posted_date = '2026-09-10'",
                t.0
            ),
        )
    };
    assert_eq!((ordinal(&s, first), ordinal(&s, again)), (1, 0));
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

/// New splits through the ledger interface are a change to the row: undoing its batch asks
/// first.
#[test]
fn undo_asks_when_a_rows_splits_were_changed_since() {
    let (_dir, mut s, acc) = setup();
    let report = import(
        s.conn_mut(),
        acc["us-checking"],
        &file_of(false, &[(13, "-20.00", "PINDLEWICK GROCERS")]),
    );
    let row = TransactionId(count(s.conn(), "SELECT max(id) FROM transactions"));
    let tx = s.conn_mut().transaction().unwrap();
    set_splits(&tx, row, &[split(-1500), split(-500)], &now_utc_text()).unwrap();
    tx.commit().unwrap();
    assert_eq!(
        undo(s.conn_mut(), report.batch, false)
            .unwrap_err()
            .to_string(),
        "import.undo_needs_confirmation edited=1"
    );
    assert_eq!(
        undo(s.conn_mut(), report.batch, true).unwrap().edited_since,
        1
    );
}

// Added for the re-check of tasks 2.8 to 2.9b (2026-12-17, notes 0016 and 0018).

/// The fingerprint row `id` holds.
fn print_of(s: &VaultSession, id: TransactionId) -> String {
    s.conn()
        .query_row(
            "SELECT fingerprint FROM transactions WHERE id = ?1",
            [id.0],
            |r| r.get(0),
        )
        .unwrap()
}

/// The row of `id` as `dump` writes it.
fn row_of(s: &VaultSession, id: TransactionId) -> String {
    dump(s.conn())["transactions"]
        .iter()
        .find(|row| row.split('\u{1f}').next() == Some(id.0.to_string().as_str()))
        .unwrap()
        .clone()
}

/// Saves a mapping for `us-checking`'s columns in another order (Date, Amount, Description,
/// Balance): a third format of the same account.
fn save_reordered_mapping(s: &VaultSession) {
    let id = format!(
        "mapping-{}",
        &heading_fingerprint(&["Date", "Amount", "Description", "Balance"])[..12]
    );
    let toml = include_str!("../../../data/import-profiles/inv-us-checking.toml")
        .replace("inv-us-checking", &id)
        .replace("\"Description\", \"Amount\"", "\"Amount\", \"Description\"")
        .replace("columns = [1]", "columns = [2]")
        .replace("column = 2", "column = 1");
    save_mapping(s.conn(), &toml).unwrap();
}

/// A file in the layout of `save_reordered_mapping`, holding `rows` as `file_of` does.
fn reordered_file(rows: &[(u8, &str, &str)]) -> Vec<u8> {
    let mut text = String::from("Date,Amount,Description,Balance\n");
    for (day, amount, description) in rows {
        text.push_str(&format!("09/{day:02}/2026,{amount},{description},100.00\n"));
    }
    text.into_bytes()
}

/// A file merges into a manual entry, which leaves its fingerprint and ordinal; a later file
/// then takes that pair, with a new row of its own or by moving another manual entry onto it.
/// Undoing the first file is refused naming the later one and changes nothing; undone in the
/// order the refusal gives, every table is as it was (a different ordinal before: note 0018).
#[test]
fn undo_waits_for_a_later_file_that_took_the_old_fingerprint() {
    // A new row of the later file.
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 14),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let before = dump_without_batches(s.conn());
    let first = import(s.conn_mut(), a, &coffee(false, 15));
    assert_eq!((first.created, first.merged, first.review), (0, 1, 0));
    let later = import(
        s.conn_mut(),
        a,
        &file_of(true, &[(14, "-4.50", "BRASSFERN COFFEE")]),
    );
    assert_eq!((later.created, later.merged, later.review), (1, 0, 1));
    let held = dump(s.conn());
    assert_eq!(
        undo(s.conn_mut(), first.batch, true)
            .unwrap_err()
            .to_string(),
        format!("import.undo_blocked by={}", later.batch.0)
    );
    assert_eq!(dump(s.conn()), held);
    undo(s.conn_mut(), later.batch, false).unwrap();
    undo(s.conn_mut(), first.batch, false).unwrap();
    assert_eq!(dump_without_batches(s.conn()), before);

    // Another manual entry, eight days before, that the later file moved onto the pair.
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let entry = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 14),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let other = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 7),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let before = dump_without_batches(s.conn());
    let old_print = print_of(&s, entry);
    let first = import(s.conn_mut(), a, &coffee(false, 15));
    assert_eq!((first.created, first.merged, first.review), (0, 1, 0));
    let later = import(
        s.conn_mut(),
        a,
        &file_of(false, &[(14, "-4.50", "BRASSFERN COFFEE")]),
    );
    assert_eq!((later.created, later.merged, later.review), (0, 1, 0));
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND fingerprint = '{old_print}' \
                 AND fingerprint_ordinal = 0",
                other.0
            )
        ),
        1
    );
    let held = dump(s.conn());
    assert_eq!(
        undo(s.conn_mut(), first.batch, false)
            .unwrap_err()
            .to_string(),
        format!("import.undo_blocked by={}", later.batch.0)
    );
    assert_eq!(dump(s.conn()), held);
    undo(s.conn_mut(), later.batch, false).unwrap();
    undo(s.conn_mut(), first.batch, false).unwrap();
    assert_eq!(dump_without_batches(s.conn()), before);
}

/// The pair a file moved a pending row off is later held only by what a third format's row was
/// read as, now on another row (a `Merged` answer). Undoing the first file is refused naming the
/// batch of that raw record: put back, the pending row and the other would both answer to the
/// pair, and the next file of that format would stand one bank row on two transactions.
#[test]
fn undo_waits_for_a_later_raw_record_read_as_the_old_fingerprint() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    save_reordered_mapping(&s);
    let pending = stored(
        s.conn_mut(),
        a,
        ymd(2026, 9, 13),
        -450,
        "Brassfern coffee",
        Status::Pending,
    );
    let before = dump_without_batches(s.conn());
    let entry_before = row_of(&s, pending);
    let old_print = print_of(&s, pending);
    let csv = import(s.conn_mut(), a, &coffee(false, 14));
    assert_eq!((csv.created, csv.merged, csv.review), (0, 1, 0));
    let mapped = import(
        s.conn_mut(),
        a,
        &reordered_file(&[(13, "-4.50", "BRASSFERN COFFEE SHOP")]),
    );
    assert_eq!((mapped.created, mapped.review), (1, 1));
    let first = open_items(s.conn()).unwrap().remove(0);
    resolve(s.conn_mut(), first.id, Resolution::KeptBoth).unwrap();
    let mapped_row = first.transaction.unwrap();
    let qif = import(
        s.conn_mut(),
        a,
        &file_of(true, &[(13, "-4.50", "BRASSFERN COFFEE")]),
    );
    assert_eq!((qif.created, qif.review), (1, 1));
    let second = open_items(s.conn()).unwrap().remove(0);
    assert_eq!(
        (second.candidate, second.reason.as_str()),
        (Some(mapped_row), "match.several_candidates")
    );
    resolve(s.conn_mut(), second.id, Resolution::Merged).unwrap();
    let held = dump(s.conn());
    assert_eq!(
        undo(s.conn_mut(), csv.batch, false)
            .unwrap_err()
            .to_string(),
        format!("import.undo_blocked by={}", qif.batch.0)
    );
    assert_eq!(dump(s.conn()), held);
    // The QIF's next file finds its row by what it was read as: one bank row, one transaction.
    let again = import(
        s.conn_mut(),
        a,
        &file_of(
            true,
            &[
                (13, "-4.50", "BRASSFERN COFFEE"),
                (20, "-12.00", "WRENFIELD BOOKS"),
            ],
        ),
    );
    assert_eq!((again.created, again.merged, again.review), (1, 1, 0));
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(DISTINCT r.transaction_id) FROM raw_records r \
                 JOIN import_batches b ON b.id = r.batch_id \
                 WHERE b.profile_id = 'qif' AND r.fingerprint = '{old_print}' \
                   AND r.fingerprint_ordinal = 0"
            )
        ),
        1
    );
    // Undone in the order the refusals give, every table is as it was.
    undo(s.conn_mut(), again.batch, false).unwrap();
    undo(s.conn_mut(), qif.batch, true).unwrap();
    undo(s.conn_mut(), csv.batch, false).unwrap();
    assert_eq!(row_of(&s, pending), entry_before);
    undo(s.conn_mut(), mapped.batch, false).unwrap();
    assert_eq!(dump_without_batches(s.conn()), before);
}

/// The owner re-splits a row after a later file merged into it. Undoing that later file puts
/// back what it changed but keeps the row's `updated_at` from the owner's edit, so undoing the
/// row's own file still asks before it deletes the owner's splits.
#[test]
fn undoing_a_later_file_keeps_an_owners_edit_visible() {
    let (_dir, mut s, acc) = setup();
    let card = acc["us-card"];
    let own = import(
        s.conn_mut(),
        card,
        b"!Type:Bank\nD09/13/2026\nT-4.50\nPBRASSFERN COFFEE CO\n^\n",
    );
    let row = TransactionId(count(s.conn(), "SELECT max(id) FROM transactions"));
    // The card's own layout reads the same row and fills its transaction date.
    let later = import(
        s.conn_mut(),
        card,
        b"Transaction Date,Posted Date,Description,Amount\n09/12/2026,09/13/2026,BRASSFERN COFFEE CO,4.50\n",
    );
    assert_eq!((later.created, later.merged), (0, 1));
    let tx = s.conn_mut().transaction().unwrap();
    let edited_at = now_utc_text();
    set_splits(&tx, row, &[split(-300), split(-150)], &edited_at).unwrap();
    tx.commit().unwrap();
    let undone = undo(s.conn_mut(), later.batch, false).unwrap();
    assert_eq!((undone.restored, undone.edited_since), (1, 0));
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND transaction_date IS NULL \
                 AND updated_at = '{edited_at}'",
                row.0
            )
        ),
        1
    );
    assert_eq!(
        undo(s.conn_mut(), own.batch, false)
            .unwrap_err()
            .to_string(),
        "import.undo_needs_confirmation edited=1"
    );
    assert_eq!(count(s.conn(), "SELECT count(*) FROM splits"), 2);
}

/// One file's 4.50 newspaper and 4.50 coffee on the 13th, beside another format's coffees of
/// the 13th and the 16th: the newspaper is asked about the 13th's coffee (too few shared
/// words), and so is the coffee, never about the 16th's. Answered truthfully, the 13th's coffee
/// is counted once, and the next file of each format asks nothing.
#[test]
fn an_unrelated_question_never_sends_a_duplicate_to_a_farther_row() {
    let (_dir, mut s, acc) = setup();
    let a = acc["us-checking"];
    let qif = [
        (13, "-4.50", "BRASSFERN COFFEE CO"),
        (16, "-4.50", "BRASSFERN COFFEE CO"),
    ];
    assert_eq!(import(s.conn_mut(), a, &file_of(true, &qif)).created, 2);
    let thirteenth = TransactionId(count(s.conn(), "SELECT min(id) FROM transactions"));
    let csv = [
        (13, "-4.50", "PINDLEWICK NEWS"),
        (13, "-4.50", "BRASSFERN COFFEE CO PDX"),
    ];
    assert_eq!(import(s.conn_mut(), a, &file_of(false, &csv)).review, 2);
    let items = open_items(s.conn()).unwrap();
    assert_eq!(
        items
            .iter()
            .map(|i| (i.candidate, i.reason.as_str()))
            .collect::<Vec<_>>(),
        [
            (Some(thirteenth), "match.different_wording"),
            (Some(thirteenth), "match.several_candidates")
        ]
    );
    resolve(s.conn_mut(), items[0].id, Resolution::KeptBoth).unwrap();
    resolve(s.conn_mut(), items[1].id, Resolution::Merged).unwrap();
    let coffees_of_the_13th = |s: &VaultSession| {
        count(
            s.conn(),
            "SELECT count(*) FROM transactions WHERE posted_date = '2026-09-13' \
             AND cleaned_description LIKE 'BRASSFERN%'",
        )
    };
    assert_eq!(coffees_of_the_13th(&s), 1);
    for (is_qif, rows, new) in [
        (true, &qif, (20, "-12.00", "WRENFIELD BOOKS")),
        (false, &csv, (21, "-9.00", "OKALOO RIDESHARE")),
    ] {
        let mut next = rows.to_vec();
        next.push(new);
        let report = import(s.conn_mut(), a, &file_of(is_qif, &next));
        assert_eq!((report.created, report.merged, report.review), (1, 2, 0));
    }
    assert_eq!(coffees_of_the_13th(&s), 1);
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

/// The same, when an earlier file's question is answered `Merged` into the row after the owner's
/// edit: undoing the later file hands the answer's change row the owner's instant, not the
/// row's first one, so after both undos the row's own file still asks.
#[test]
fn an_answer_recorded_after_an_owners_edit_keeps_it_visible_through_both_undos() {
    let (_dir, mut s, acc) = setup();
    let card = acc["us-card"];
    let own = import(
        s.conn_mut(),
        card,
        b"!Type:Bank\nD09/13/2026\nT-4.50\nPBRASSFERN COFFEE CO\n^\n",
    );
    let row = TransactionId(count(s.conn(), "SELECT max(id) FROM transactions"));
    // A web-connect file worded otherwise: a question naming the row.
    let asked = import(
        s.conn_mut(),
        card,
        b"OFXHEADER:100\nENCODING:USASCII\nCHARSET:1252\n\n<OFX><CREDITCARDMSGSRSV1><CCSTMTTRNRS>\
          <CCSTMTRS><CURDEF>USD<CCACCTFROM><ACCTID>0000</CCACCTFROM><BANKTRANLIST>\
          <STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20260913<DTUSER>20260912<TRNAMT>-4.50\
          <FITID>INV20260913901<NAME>BRASSFERN CAFE ROASTERY PORTLAND</STMTTRN>\
          </BANKTRANLIST></CCSTMTRS></CCSTMTTRNRS></CREDITCARDMSGSRSV1></OFX>",
    );
    assert_eq!((asked.created, asked.review), (1, 1));
    let item = open_items(s.conn()).unwrap().remove(0);
    assert_eq!(
        (item.candidate, item.reason.as_str()),
        (Some(row), "match.different_wording")
    );
    // The card's own layout merges into the row and fills its transaction date.
    let later = import(
        s.conn_mut(),
        card,
        b"Transaction Date,Posted Date,Description,Amount\n09/12/2026,09/13/2026,BRASSFERN COFFEE CO,4.50\n",
    );
    assert_eq!((later.created, later.merged), (0, 1));
    let tx = s.conn_mut().transaction().unwrap();
    let edited_at = now_utc_text();
    set_splits(&tx, row, &[split(-300), split(-150)], &edited_at).unwrap();
    tx.commit().unwrap();
    // The answer fills the row's identifier, under the web-connect file's batch.
    resolve(s.conn_mut(), item.id, Resolution::Merged).unwrap();
    undo(s.conn_mut(), later.batch, false).unwrap();
    assert_eq!(
        undo(s.conn_mut(), asked.batch, true).unwrap().edited_since,
        1
    );
    assert_eq!(
        count(
            s.conn(),
            &format!(
                "SELECT count(*) FROM transactions WHERE id = {} AND transaction_date IS NULL \
                 AND source_id IS NULL AND updated_at = '{edited_at}'",
                row.0
            )
        ),
        1
    );
    assert_eq!(
        undo(s.conn_mut(), own.batch, false)
            .unwrap_err()
            .to_string(),
        "import.undo_needs_confirmation edited=1"
    );
    assert_eq!(count(s.conn(), "SELECT count(*) FROM splits"), 2);
}
