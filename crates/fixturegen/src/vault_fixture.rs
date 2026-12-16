//! `croesus-fixturegen vault-fixture --out <folder>`: an invented vault in format 1, made once on
//! Linux and committed as `fixtures/vault-v1/` with its recovery key beside it
//! (docs/plans/stage-1-vault.md, task 1.11b; note 0012). Unlike every other fixture it cannot be
//! made again with the same bytes: its keys, salts and nonces come from the operating system's
//! randomness, so it is kept, never regenerated (`tree::KEPT`).

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use croesus_core::vault::{self, KdfParams, Passphrase, VaultKind, VaultPaths};
use time::OffsetDateTime;

/// The passphrase of every vault this subcommand makes. Invented, and public on purpose.
pub const PASSPHRASE: &str = "invented fixture passphrase only";
/// 2026-12-01T00:00:00Z: the vault's creation time and the time of both documents.
const T0: i64 = 1_796_083_200;
const NOTE: &str = "CANARY-V1FXT001";
const DOCUMENTS: [&[u8]; 2] = [
    b"CANARY-V1DOC001 invented receipt one",
    b"CANARY-V1DOC002 invented receipt two",
];

/// Makes the vault at `out` and writes its recovery key to `<out>.recovery-key.txt`. In order:
/// `<out>` or `<out>.recovery-key.txt` exists → `Err`; the vault (`PASSPHRASE`, invented, the
/// hashing floor, made at T0); one settings row and two documents; the session locked; the two
/// lock files removed; the recovery key's display form and a newline written.
///
/// `Err` is one line for standard error: "<path> already exists", or the core error's code with
/// its field names (`Display`), or a code of the same form for a file operation here. None
/// holds a secret.
pub fn make(out: &Path) -> Result<(), String> {
    // The root as the core keeps it, without a trailing separator, so that the names beside it
    // are the ones the core uses.
    let paths = VaultPaths::new(out);
    let root = paths.root();
    let key_file = beside(root, ".recovery-key.txt");
    for path in [root, key_file.as_path()] {
        // symlink_metadata: a link counts as existing, even one that leads nowhere.
        if path.symlink_metadata().is_ok() {
            return Err(format!("{} already exists", path.display()));
        }
    }
    let now = OffsetDateTime::from_unix_timestamp(T0).map_err(|_| "time.out_of_range")?;
    let (session, recovery_key) = vault::create_at(
        &paths,
        &Passphrase::new(PASSPHRASE),
        VaultKind::Invented,
        KdfParams::FLOOR,
        now,
    )
    .map_err(|e| e.to_string())?;
    session
        .conn()
        .execute("INSERT INTO settings VALUES ('fixture_note', ?1)", [NOTE])
        .map_err(|e| {
            format!(
                "database.failed code={}",
                e.sqlite_error().map_or(-1, |f| f.extended_code)
            )
        })?;
    let documents = session.documents();
    for content in DOCUMENTS {
        documents.put(content, now).map_err(|e| e.to_string())?;
    }
    session.lock();
    for lock in [paths.lock_file(), beside(root, ".swap.lock")] {
        std::fs::remove_file(lock).map_err(|e| io_failed("remove_lock", &e))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&key_file)
        .map_err(|e| io_failed("create_recovery_key_file", &e))?;
    file.write_all(format!("{}\n", recovery_key.to_display()).as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| io_failed("write_recovery_key_file", &e))
}

/// `path` with `suffix` appended to its last component, e.g. `<out>.swap.lock`.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

/// The core's form for a failed file operation: the operation and the error's kind, never the
/// operating system's message.
fn io_failed(op: &str, e: &io::Error) -> String {
    format!("io.failed op={op} kind={:?}", e.kind())
}
