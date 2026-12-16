//! Shared test values and helpers (test builds only).

use std::path::Path;

use time::OffsetDateTime;

use super::db;
use super::header::Header;
use super::secret::SecretBytes;
use super::{KdfParams, Passphrase, RecoveryKey, VaultKind, VaultPaths, VaultSession, create_at};

/// Invented passphrases; each scores 19.27 in `zxcvbn` 3.1.1.
pub const P1: &str = "invented fixture passphrase only";
pub const P2: &str = "second invented passphrase here";
pub const P3: &str = "a third invented passphrase now";

/// The bytes `start, start + 1, start + 2, …` (wrapping), as many as `N`.
pub fn seq<const N: usize>(start: u8) -> [u8; N] {
    let mut out = [0; N];
    let mut next = start;
    for byte in &mut out {
        *byte = next;
        next = next.wrapping_add(1);
    }
    out
}

/// 2026-12-01T00:00:00Z, the time of the known set K.
pub fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_796_083_200).unwrap()
}

/// `(s, rk)` of the test conventions: a new invented vault at the floor, with `P1`, made at
/// `t0()` in `dir`, which must be absent or empty.
pub fn new_vault(dir: &Path) -> (VaultSession, RecoveryKey) {
    create_at(
        &VaultPaths::new(dir),
        &Passphrase::new(P1),
        VaultKind::Invented,
        KdfParams::FLOOR,
        t0(),
    )
    .unwrap()
}

/// The header of the known set K, parsed from `testdata/header-k.json`.
pub fn k_header() -> Header {
    Header::from_json(include_bytes!("testdata/header-k.json")).unwrap()
}

/// Every file of `db::MIGRATIONS`, then one more that creates the table `test_upgrade`.
pub fn one_more() -> Vec<db::Migration> {
    let mut list = db::MIGRATIONS.to_vec();
    list.push(db::Migration {
        number: db::MIGRATIONS.len() as u32 + 1,
        name: "test",
        sql: "CREATE TABLE test_upgrade(x);",
    });
    list
}

/// `conn` of the test conventions: a new database in a new temporary folder, opened with
/// `db::open` and brought up to date with `db::MIGRATIONS`. The folder is returned so that it
/// lives as long as the connection. Code outside `vault` cannot make the key itself, because
/// `SecretBytes` is private to `vault`.
pub fn up_to_date_conn() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = db::open(
        &dir.path().join("croesus.db"),
        &SecretBytes::from_array([7; 32]),
    )
    .unwrap();
    db::migrate(&mut conn, db::MIGRATIONS, &mut |_| Ok(())).unwrap();
    (dir, conn)
}

/// On Unix: `dir` and every folder under it has mode `0o700`, every file `0o600`, and there is
/// nothing else (no links). Elsewhere it checks nothing.
pub fn assert_private(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::symlink_metadata(dir).unwrap();
        assert!(meta.is_dir(), "not a folder: {}", dir.display());
        assert_eq!(
            meta.permissions().mode() & 0o777,
            0o700,
            "folder mode: {}",
            dir.display()
        );
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                assert_private(&path);
            } else {
                assert!(
                    meta.is_file(),
                    "neither file nor folder: {}",
                    path.display()
                );
                assert_eq!(
                    meta.permissions().mode() & 0o777,
                    0o600,
                    "file mode: {}",
                    path.display()
                );
            }
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seq_counts_up_from_its_start() {
        assert_eq!(seq::<4>(0x10), [0x10, 0x11, 0x12, 0x13]);
        assert_eq!(seq::<3>(0xfe), [0xfe, 0xff, 0x00]);
    }

    #[test]
    fn t0_is_the_time_of_the_known_set() {
        assert_eq!(t0().unix_timestamp(), 1_796_083_200);
        assert_eq!(
            (k_header().created_at, k_header().passphrase_set_at),
            (t0(), t0())
        );
    }
}
