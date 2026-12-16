//! The fault matrix (docs/plans/stage-1-vault.md, task 1.11a; review focus 2): every named
//! failure point, armed under each operation that passes it, leaves a vault that opens in the
//! old state or the new one, with nothing of the interrupted work left behind once it has
//! been opened again. Failure points exist only in debug builds.
#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};

use croesus_core::error::Error;
use croesus_core::vault::backup::{self, Credential};
use croesus_core::vault::{
    self, DocumentId, KdfParams, Passphrase, VaultKind, VaultPaths, VaultSession, fault, rotate,
};
use time::{OffsetDateTime, SignedDuration};

const P1: &str = "invented fixture passphrase only";
const P2: &str = "second invented passphrase here";
const NOTE: &str = "invented note for the fault matrix";
const DOCUMENTS: [&[u8]; 2] = [b"invented receipt one", b"invented receipt two"];
/// Names an interrupted swap, header write, backup or document write leaves behind.
const LEFTOVER_SUFFIXES: [&str; 4] = [".rotating", ".old", ".trash", ".partial"];
const LEFTOVER_NAMES: [&str; 2] = ["COMPLETE", "vault.json.new"];

/// 2026-12-01T00:00:00Z, when the vault and its backup are made.
fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_796_083_200).unwrap()
}

/// A minute later, when the operation under test runs: a backup made then does not meet the
/// folder of the backup made at `t0()`.
fn t1() -> OffsetDateTime {
    t0() + SignedDuration::minutes(1)
}

/// The operation that owns a failure point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operation {
    ChangePassphrase,
    Create,
    Put,
    Backup,
    Restore,
    Rotate,
}

/// The operations each point is armed under, by the point's prefix.
fn scenarios(point: &str) -> &'static [Operation] {
    use Operation::*;
    match point.split_once('.').map(|(owner, _)| owner) {
        Some("header") => &[ChangePassphrase],
        Some("create") => &[Create],
        Some("document") => &[Put],
        Some("backup") => &[Backup],
        Some("restore") => &[Restore],
        Some("rotate") => &[Rotate],
        Some("swap") => &[Create, Restore, Rotate],
        _ => panic!("no scenario for {point}"),
    }
}

/// What `fresh_vault` made: the vault at `<tmp>/v`, the ids of its two documents, and `backup`,
/// one backup of it in `dest`, a folder of its own; `second` is `<tmp>/w`, where the create
/// scenarios make a vault.
struct Setup {
    tmp: tempfile::TempDir,
    dest: tempfile::TempDir,
    paths: VaultPaths,
    second: VaultPaths,
    backup: PathBuf,
    ids: [DocumentId; 2],
}

/// A fresh invented vault with one settings row and two documents, one backup of it, and its
/// session.
fn fresh_vault() -> (Setup, VaultSession) {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let paths = VaultPaths::new(tmp.path().join("v"));
    let (s, _rk) = vault::create_at(
        &paths,
        &Passphrase::new(P1),
        VaultKind::Invented,
        KdfParams::FLOOR,
        t0(),
    )
    .unwrap();
    s.conn()
        .execute(
            "INSERT INTO settings (key, value) VALUES ('note', ?1)",
            [NOTE],
        )
        .unwrap();
    let d = s.documents();
    let ids = [
        d.put(DOCUMENTS[0], t0()).unwrap(),
        d.put(DOCUMENTS[1], t0()).unwrap(),
    ];
    let backup = backup::create(&s, dest.path(), t0()).unwrap().path;
    let setup = Setup {
        second: VaultPaths::new(tmp.path().join("w")),
        tmp,
        dest,
        paths,
        backup,
        ids,
    };
    (setup, s)
}

/// Runs `operation` on the vault of `s` with `point` armed, and disarms it afterwards. Every
/// session the call leaves or hands back is locked.
fn run_armed(
    point: &'static str,
    operation: Operation,
    setup: &Setup,
    mut s: VaultSession,
) -> Result<(), Error> {
    let p1 = Passphrase::new(P1);
    let result = match operation {
        Operation::ChangePassphrase => {
            let r = s.reauth_at(&p1, t1()).unwrap();
            fault::arm(point);
            let changed = s
                .change_passphrase(&r, &Passphrase::new(P2), t1())
                .map(|_| ());
            s.lock();
            changed
        }
        Operation::Create => {
            fault::arm(point);
            let created = vault::create_at(
                &setup.second,
                &p1,
                VaultKind::Invented,
                KdfParams::FLOOR,
                t1(),
            )
            .map(|(other, _)| other.lock());
            s.lock();
            created
        }
        Operation::Put => {
            fault::arm(point);
            let put = s
                .documents()
                .put(b"invented receipt three", t1())
                .map(|_| ());
            s.lock();
            put
        }
        Operation::Backup => {
            fault::arm(point);
            let written = backup::create(&s, setup.dest.path(), t1()).map(|_| ());
            s.lock();
            written
        }
        Operation::Restore => {
            s.lock();
            fault::arm(point);
            backup::restore(
                &setup.backup,
                &setup.paths,
                Credential::Passphrase(&p1),
                t1(),
            )
            .map(|_| ())
        }
        Operation::Rotate => {
            fault::arm(point);
            match rotate::rotate(s, &p1, t1()) {
                Ok(rotated) => {
                    rotated.session.lock();
                    Ok(())
                }
                Err(failed) => {
                    let failed = *failed;
                    if let Some(session) = failed.session {
                        session.lock();
                    }
                    Err(failed.error)
                }
            }
        }
    };
    fault::disarm();
    result
}

/// Every path under `dir` whose name an interrupted operation leaves behind.
fn leftovers(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if LEFTOVER_NAMES.contains(&name.as_str())
            || LEFTOVER_SUFFIXES
                .iter()
                .any(|suffix| name.ends_with(suffix))
        {
            found.push(path.clone());
        }
        if entry.file_type().unwrap().is_dir() {
            found.extend(leftovers(&path));
        }
    }
    found.sort();
    found
}

/// After the interrupted `operation`, with no fault armed: the vault opens (with `P2` only after
/// an interrupted passphrase change), `verify` passes, the settings row and both documents are
/// intact and `vault/` holds no other file; after an interrupted creation the second root is
/// absent or opens with `P1`; and nothing an interrupted operation leaves is left beside or
/// inside either root.
fn check_after(point: &str, operation: Operation, setup: &Setup) {
    let opened = match vault::unlock_at(&setup.paths, &Passphrase::new(P1), t1()) {
        Err(Error::WrongPassphrase) if operation == Operation::ChangePassphrase => {
            vault::unlock_at(&setup.paths, &Passphrase::new(P2), t1())
        }
        other => other,
    };
    let s = opened.unwrap_or_else(|e| panic!("{point} under {operation:?}: {e}"));
    let report = s
        .verify()
        .unwrap_or_else(|e| panic!("{point} under {operation:?}: verify: {e}"));
    assert_eq!(report.documents, 2, "{point} under {operation:?}");
    let note: String = s
        .conn()
        .query_row("SELECT value FROM settings WHERE key = 'note'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(note, NOTE, "{point} under {operation:?}");
    let d = s.documents();
    for (id, content) in setup.ids.iter().zip(DOCUMENTS) {
        assert_eq!(
            d.get(*id).unwrap().as_slice(),
            content,
            "{point} under {operation:?}"
        );
    }
    // A file an interrupted `put` wrote is gone too.
    assert_eq!(
        fs::read_dir(setup.paths.documents()).unwrap().count(),
        2,
        "{point} under {operation:?}"
    );
    s.lock();

    if operation == Operation::Create {
        match vault::unlock_at(&setup.second, &Passphrase::new(P1), t1()) {
            Ok(other) => {
                other.verify().unwrap();
                other.lock();
            }
            Err(e) => {
                assert_eq!(e.code(), "vault.not_found", "{point} under {operation:?}");
                assert!(!setup.second.root().exists(), "{point} under {operation:?}");
            }
        }
    }

    assert_eq!(
        leftovers(setup.tmp.path()),
        Vec::<PathBuf>::new(),
        "{point} under {operation:?}"
    );
}

#[test]
fn every_fault_point_leaves_a_vault_that_opens() {
    for &point in fault::ALL_POINTS {
        // An upgrade needs a longer list of files than this test can pass (`unlock_with` is
        // private to the crate): its vault-level test is task 1.8b's
        // `interrupted_upgrade_opens_in_the_old_state`.
        if point.starts_with("migrate.") {
            continue;
        }
        for &operation in scenarios(point) {
            let (setup, s) = fresh_vault();
            let result = run_armed(point, operation, &setup, s);
            match result {
                Err(e) => {
                    assert_eq!(
                        e.code(),
                        "test.injected_fault",
                        "{point} under {operation:?}"
                    );
                    assert_eq!(e.to_string(), format!("test.injected_fault point={point}"));
                }
                Ok(()) => panic!("{point} under {operation:?}: the point was never passed"),
            }
            check_after(point, operation, &setup);
        }
    }
    assert_eq!(fault::ALL_POINTS.len(), 17);
}
