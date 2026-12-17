//! Import batches and the review queue (docs/plans/stage-2-ledger-import.md, task 2.9a): a file
//! imported once and only once, overlapping files, rows that need the owner, the closing balance,
//! answers to questions and saved mappings, on the invented bank files under `fixtures/bank/`.

mod support;
use support::*;

use croesus_core::import::batch::{ImportOutcome, ImportRequest, import_file};
use croesus_core::import::profile::{heading_fingerprint, save_mapping, saved_mappings};
use croesus_core::ledger::accounts::close_account;
use croesus_core::ledger::review::{Resolution, ReviewItem, ReviewKind, open_items, resolve};
use croesus_core::ledger::{AccountId, BatchId, ReviewId, Status, TransactionId, check_invariants};
use croesus_core::settings::Settings;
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
