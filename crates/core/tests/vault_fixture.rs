//! The vault made once on Linux and committed as `fixtures/vault-v1/` (docs/plans/stage-1-vault.md,
//! task 1.11b; design 9.8: a vault made on Linux must open on the Mac and the reverse). The Mac
//! workflow runs these tests too. The committed folder is never opened in place: unlocking
//! writes a lock file inside the folder and one beside it, so each test opens a copy.

use std::fs;
use std::path::{Path, PathBuf};

use croesus_core::vault::{
    self, DocumentId, Passphrase, RecoveryKey, VaultKind, VaultPaths, test_recovery_key,
};
use time::OffsetDateTime;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vault-v1");

/// 2026-12-01T00:00:00Z, the time the fixture was made with.
fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_796_083_200).unwrap()
}

/// Copies the folder `dir` to `<a new temporary folder>/vault-v1` and returns that path, with
/// the temporary folder, which is deleted when it is dropped.
fn copy_of(dir: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let to = tmp.path().join("vault-v1");
    copy_tree(Path::new(dir), &to);
    (tmp, to)
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        } else {
            assert!(kind.is_file(), "not a regular file: {:?}", entry.path());
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn linux_made_vault_v1_opens_here() {
    let (_tmp, root) = copy_of(FIXTURE);
    let s = vault::unlock_at(
        &VaultPaths::new(&root),
        &Passphrase::new("invented fixture passphrase only"),
        t0(),
    )
    .unwrap();
    assert_eq!((s.kind(), s.key_generation()), (VaultKind::Invented, 1));
    assert_eq!(
        s.conn()
            .query_row(
                "SELECT value FROM settings WHERE key = 'fixture_note'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "CANARY-V1FXT001"
    );
    assert_eq!(
        s.documents().get(DocumentId(1)).unwrap().as_slice(),
        b"CANARY-V1DOC001 invented receipt one"
    );
    assert_eq!(
        s.documents().get(DocumentId(2)).unwrap().as_slice(),
        b"CANARY-V1DOC002 invented receipt two"
    );
    assert_eq!(s.verify().unwrap().documents, 2);
    s.lock();
}

#[test]
fn fixture_recovery_key_is_accepted() {
    let key =
        RecoveryKey::parse(include_str!("../../../fixtures/vault-v1.recovery-key.txt")).unwrap();
    let (_tmp, root) = copy_of(FIXTURE);
    test_recovery_key(&VaultPaths::new(&root), &key).unwrap();
}

#[test]
fn fixture_header_is_format_1_at_the_floor() {
    let text = fs::read_to_string(Path::new(FIXTURE).join("vault.json")).unwrap();
    let header: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(header["format"], 1);
    assert_eq!(header["kind"], "invented");
    assert_eq!(header["kdf"]["memory_kib"], 65536);
    assert_eq!(header["kdf"]["passes"], 3);
    assert_eq!(header["kdf"]["lanes"], 4);
    assert_eq!(header["created_at"], "2026-12-01T00:00:00Z");
}

/// The only run of the real upgrade files over a database that holds data (stage 2 plan, task
/// 2.2): the fixture, made at database version 1, gains the ledger tables, and the vault checks
/// and the ledger rules both pass.
#[test]
fn vault_v1_upgrades_to_the_ledger_tables() {
    let (_tmp, root) = copy_of(FIXTURE);
    let paths = VaultPaths::new(&root);
    let s = vault::unlock_at(
        &paths,
        &Passphrase::new("invented fixture passphrase only"),
        t0(),
    )
    .unwrap();
    assert_eq!(
        s.conn()
            .query_row("SELECT count(*) FROM categories", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
    let (report, rules) = croesus_core::ledger::verify(&s).unwrap();
    assert_eq!(report.documents, 2);
    assert!(rules.is_clean());
    assert_eq!(fs::read_dir(paths.snapshots()).unwrap().count(), 1);
    s.lock(); // stage 1 took its snapshot before the upgrade
}
