//! The marker search (docs/plans/stage-1-vault.md, task 1.11a; review focus 5; docs/design.md
//! sections 9.1 and 9.3): a whole vault cycle through the real `croesus` binary leaves no
//! marker, no passphrase and no plain database on disk, neither in the vault and its backups
//! nor in the temporary or home folder the programs were given.
//!
//! The markers are seeded by this test executable itself, run again as a child
//! (`seed_child`), so that the seeding also happens in a process whose temporary and home
//! folders are searched (decision 30).

mod common;
use common::{P1, run_with};

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use croesus_core::vault::{self, DocumentId, Passphrase, VaultPaths};
use time::OffsetDateTime;

const MARKERS: [&str; 4] = [
    "CANARY-7QX2M9KA",
    "CANARY-K3W8ZP5T",
    "CANARY-R6N1YD4H",
    "CANARY-B9F2XJ7C",
];
/// Set only for the child run of `seed_child`: the vault it seeds.
const SEED_DIR: &str = "CROESUS_LEAK_SEED_DIR";
/// The first bytes of every SQLite database file that is not encrypted.
const PLAIN_DATABASE: &str = "SQLite format 3";

/// 2026-12-01T00:00:00Z.
fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_796_083_200).unwrap()
}

/// The text of a path, as an argument.
fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// Each marker, `P1` and `PLAIN_DATABASE`, each as UTF-8, UTF-16LE and UTF-16BE.
fn needles() -> Vec<Vec<u8>> {
    let mut texts = MARKERS.to_vec();
    texts.extend([P1, PLAIN_DATABASE]);
    texts
        .iter()
        .flat_map(|text| {
            [
                text.as_bytes().to_vec(),
                text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
                text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            ]
        })
        .collect()
}

/// Every regular file under `root`, read whole, that contains any needle; sorted. Links are
/// not followed.
fn hits(root: &Path) -> Vec<PathBuf> {
    let needles = needles();
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                let bytes = fs::read(entry.path()).unwrap();
                if needles
                    .iter()
                    .any(|needle| bytes.windows(needle.len()).any(|w| w == needle.as_slice()))
                {
                    found.push(entry.path());
                }
            }
        }
    }
    found.sort();
    found
}

/// Runs only as a child of `no_marker_reaches_disk_in_plain_form`, which sets `SEED_DIR`:
/// puts a marker into a setting, the log and two documents of the vault there.
#[test]
fn seed_child() {
    let Some(dir) = std::env::var_os(SEED_DIR) else {
        return;
    };
    let session = vault::unlock_at(&VaultPaths::new(dir), &Passphrase::new(P1), t0()).unwrap();
    session
        .conn()
        .execute(
            "INSERT INTO settings (key, value) VALUES ('note', ?1)",
            [MARKERS[0]],
        )
        .unwrap();
    session
        .conn()
        .execute(
            "INSERT INTO log (at, code, rows) VALUES ('2026-12-01T00:00:00Z', ?1, '[1]')",
            [MARKERS[1]],
        )
        .unwrap();
    let documents = session.documents();
    documents.put(MARKERS[2].as_bytes(), t0()).unwrap();
    documents.put(MARKERS[3].as_bytes(), t0()).unwrap();
    session.lock();
}

#[test]
fn the_search_finds_a_planted_marker() {
    let dir = tempfile::tempdir().unwrap();
    let planted: Vec<u8> = MARKERS[0]
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(dir.path().join("planted.bin"), planted).unwrap();
    fs::write(dir.path().join("clean.bin"), b"nothing to find here").unwrap();
    assert_eq!(hits(dir.path()).len(), 1);
}

#[test]
fn no_marker_reaches_disk_in_plain_form() {
    let (work, tmp, home) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let v = work.path().join("v");
    let b = work.path().join("b");
    // Every child starts with nothing but these two variables.
    let setup = |command: &mut Command| {
        command
            .env_clear()
            .env("TMPDIR", tmp.path())
            .env("HOME", home.path());
    };
    // Each child must succeed; standard error carries only codes.
    let croesus = |args: &[&str]| {
        let r = run_with(setup, args, &[P1]);
        assert!(r.ok(), "{args:?}: {} {}", r.code, r.err.trim());
        r
    };

    // 1
    croesus(&[
        "vault",
        "create",
        "--invented",
        "--passphrase-stdin",
        "--dir",
        s(&v),
    ]);
    // 2
    let mut seed = Command::new(std::env::current_exe().unwrap());
    setup(&mut seed);
    let seeded = seed
        .env(SEED_DIR, &v)
        .args(["--exact", "seed_child", "--nocapture", "--test-threads=1"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(seeded.status.success(), "seed_child: {:?}", seeded.status);
    assert!(String::from_utf8_lossy(&seeded.stdout).contains("test result: ok. 1 passed"));
    // 3
    let backup = croesus(&[
        "vault",
        "backup",
        "--passphrase-stdin",
        "--dir",
        s(&v),
        "--to",
        s(&b),
    ]);
    let written = backup
        .out
        .lines()
        .find_map(|l| l.strip_prefix("backup written: "))
        .unwrap();
    // 4
    croesus(&["vault", "rotate", "--passphrase-stdin", "--dir", s(&v)]);
    // 5
    croesus(&[
        "vault",
        "restore",
        "--passphrase-stdin",
        "--dir",
        s(&v),
        "--from",
        written,
    ]);
    // 6
    let verified = croesus(&["vault", "verify", "--passphrase-stdin", "--dir", s(&v)]);
    assert!(
        verified.out.lines().any(|l| l == "documents: 2"),
        "{}",
        verified.out
    );

    for root in [&work, &tmp, &home] {
        assert_eq!(hits(root.path()), Vec::<PathBuf>::new());
    }

    // The data is really there, under encryption.
    let session = vault::unlock_at(
        &VaultPaths::new(&v),
        &Passphrase::new(P1),
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    let conn = session.conn();
    let note: String = conn
        .query_row("SELECT value FROM settings WHERE key = 'note'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(note, MARKERS[0]);
    let logged: i64 = conn
        .query_row(
            "SELECT count(*) FROM log WHERE code = ?1",
            [MARKERS[1]],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(logged, 1);
    let ids: Vec<i64> = {
        let mut statement = conn
            .prepare("SELECT id FROM documents ORDER BY id")
            .unwrap();
        statement
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let documents = session.documents();
    let contents: Vec<Vec<u8>> = ids
        .iter()
        .map(|&id| documents.get(DocumentId(id)).unwrap().to_vec())
        .collect();
    assert_eq!(
        contents,
        [
            MARKERS[2].as_bytes().to_vec(),
            MARKERS[3].as_bytes().to_vec()
        ]
    );
    session.lock();
}
