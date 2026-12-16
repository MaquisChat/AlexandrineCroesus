//! `croesus-fixturegen vault-fixture --out <folder>` (docs/plans/stage-1-vault.md, task 1.11b):
//! the invented vault it makes opens, and it refuses a folder that is already there.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use croesus_core::vault::{self, Passphrase, RecoveryKey, VaultKind, VaultPaths};
use time::OffsetDateTime;

const PASSPHRASE: &str = "invented fixture passphrase only";
const USAGE: &str = "usage: croesus-fixturegen [vault-fixture] --out <folder>\n";

/// 2026-12-01T00:00:00Z
fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_796_083_200).unwrap()
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_croesus-fixturegen"))
        .args(args)
        .output()
        .unwrap()
}

/// Every regular file under `dir`, by its path, with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn the_subcommand_makes_a_vault_that_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let v = tmp.path().join("v");
    let args = ["vault-fixture".as_ref(), "--out".as_ref(), v.as_os_str()];
    let first = run(&args);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let key = fs::read_to_string(tmp.path().join("v.recovery-key.txt")).unwrap();
    assert_eq!(key.len(), 78);
    RecoveryKey::parse(&key).unwrap();
    assert!(!v.join("vault.lock").exists());
    assert!(!tmp.path().join("v.swap.lock").exists());
    let paths = VaultPaths::new(&v);
    let s = vault::unlock_at(&paths, &Passphrase::new(PASSPHRASE), t0()).unwrap();
    assert_eq!(s.verify().unwrap().documents, 2);
    s.lock();
    let seen = vault::peek(&paths).unwrap();
    assert_eq!((seen.kind, seen.created_at), (VaultKind::Invented, t0()));

    let before = files(tmp.path());
    let second = run(&args);
    assert_eq!(second.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(second.stderr).unwrap(),
        format!("croesus-fixturegen: {} already exists\n", v.display())
    );
    assert_eq!(files(tmp.path()), before);
}

#[test]
fn usage_names_the_subcommand() {
    let out = run(&["vault-fixture".as_ref()]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(String::from_utf8(out.stderr).unwrap(), USAGE);
    // An empty folder name would put the vault wherever the program runs: refused the same way.
    let empty = run(&["vault-fixture".as_ref(), "--out".as_ref(), "".as_ref()]);
    assert_eq!(empty.status.code(), Some(2));
    assert_eq!(String::from_utf8(empty.stderr).unwrap(), USAGE);
}
