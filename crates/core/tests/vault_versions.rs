//! The database library's versions and crypto provider, and the number of upgrade files, pinned
//! (docs/plans/stage-1-vault.md, task 1.11b; design 9.8); and the `zeroize` features of the
//! key-handling crates (task 1.12, item 7). A failure in
//! `database_versions_are_pinned` means `rusqlite` or its bundled source changed: stop, run
//! `just db-source-check`, write a decision note, then update these values.

use croesus_core::vault::{self, KdfParams, Passphrase, VaultKind, VaultPaths, VaultSession};
use time::OffsetDateTime;

const P1: &str = "invented fixture passphrase only";

/// 2026-12-01T00:00:00Z
fn t0() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_796_083_200).unwrap()
}

/// A new invented vault at the hashing floor, with the temporary folder that holds it.
fn new_vault() -> (tempfile::TempDir, VaultSession) {
    let tmp = tempfile::tempdir().unwrap();
    let (s, _rk) = vault::create_at(
        &VaultPaths::new(tmp.path().join("v")),
        &Passphrase::new(P1),
        VaultKind::Invented,
        KdfParams::FLOOR,
        t0(),
    )
    .unwrap();
    (tmp, s)
}

#[test]
fn database_versions_are_pinned() {
    let (_tmp, s) = new_vault();
    let text = |sql: &str| {
        s.conn()
            .query_row(sql, [], |r| r.get::<_, String>(0))
            .unwrap()
    };
    assert!(text("PRAGMA cipher_version").starts_with("4.20.0"));
    assert_eq!(text("SELECT sqlite_version()"), "3.54.1");
    assert_eq!(
        text("PRAGMA cipher_provider"),
        if cfg!(target_os = "macos") {
            "commoncrypto"
        } else {
            "openssl"
        }
    );
    println!(
        "cipher_provider_version: {}",
        text("PRAGMA cipher_provider_version")
    );
}

/// The one test that pins `PRAGMA user_version`: a stage that adds an upgrade file raises the
/// number here.
#[test]
fn number_of_upgrade_files_is_pinned() {
    let (_tmp, s) = new_vault();
    assert_eq!(
        s.conn()
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
}

/// The key-handling crates are built with their `zeroize` features (note 0010; task 1.12 item
/// 7), as `cargo tree` reports them for the core's normal dependencies. `poly1305` is reached
/// only through a direct line that exists for that feature (stage 1 security review, F7).
#[test]
fn zeroize_features_are_on() {
    let out = std::process::Command::new(env!("CARGO"))
        .args([
            "tree",
            "--locked",
            "--offline",
            "--package",
            "croesus-core",
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p} [{f}]",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success(), "cargo tree failed");
    let tree = String::from_utf8(out.stdout).unwrap();
    // A line is `name vX.Y.Z [feature,feature]`, then ` (*)` when it was printed before.
    let has_zeroize = |line: &str| {
        line.rsplit_once('[').is_some_and(|(_, features)| {
            features
                .trim_end_matches(" (*)")
                .trim_end_matches(']')
                .split(',')
                .any(|f| f == "zeroize")
        })
    };
    for name in [
        "argon2",
        "blake2",
        "chacha20",
        "chacha20poly1305",
        "hmac",
        "poly1305",
        "sha2",
        "x25519-dalek",
    ] {
        let prefix = format!("{name} v");
        assert!(
            tree.lines()
                .any(|line| line.starts_with(&prefix) && has_zeroize(line)),
            "{name} is built without its zeroize feature"
        );
    }
}
