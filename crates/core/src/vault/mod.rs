//! The encrypted vault (docs/plan.md section 5.4).

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use crate::error::{Error, Result};
use crate::log::LogCode;
use crate::settings::time_text;
use fsutil::{create_private_dir, sync_dir, write_private_file};
use header::Header;
use lockfile::{SwapLock, VaultLock};
use secret::{SecretBytes, random_array};
use swap::OldFolder;
use wrap::Purpose;

pub mod backup;
pub(crate) mod db; // settings.rs, log.rs and later stages' migrations reach it
mod documents;
pub mod fault;
pub(crate) mod fsutil;
mod header;
mod kdf;
mod lockfile;
mod passphrase;
mod process;
mod recovery;
pub mod rotate;
mod secret;
mod session;
mod swap;
#[cfg(test)]
pub(crate) mod testkit;
mod wrap;

pub use documents::{DocumentId, DocumentStore};
pub use header::HeaderSource;
pub use kdf::{KdfParams, calibrate};
pub use passphrase::{MIN_GUESSES_LOG10, Passphrase};
pub use process::{core_dump_limit, harden_process};
pub use recovery::RecoveryKey;
pub use session::{
    EARLIER_COPIES_WARNING, PassphraseChanged, REAUTH_FRESH_SECONDS, RECOVERY_WARNING, Reauth,
    VaultSession, VerifyReport,
};
pub use swap::{Repair, repair_interrupted};

/// The header format this program writes and reads.
pub(crate) const FORMAT: u32 = 1;

/// Whether a vault holds real data or invented data. Development builds, the test server
/// and every test open only invented vaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultKind {
    Real,
    Invented,
}

impl VaultKind {
    /// The byte bound into both wrapped keys: 0x01 real, 0x02 invented.
    pub(crate) fn byte(self) -> u8 {
        match self {
            VaultKind::Real => 0x01,
            VaultKind::Invented => 0x02,
        }
    }

    /// The header's text: `"real"` or `"invented"`.
    pub(crate) fn text(self) -> &'static str {
        match self {
            VaultKind::Real => "real",
            VaultKind::Invented => "invented",
        }
    }

    /// The kind a header's text names, or `None` for any other text.
    pub(crate) fn from_text(text: &str) -> Option<VaultKind> {
        match text {
            "real" => Some(VaultKind::Real),
            "invented" => Some(VaultKind::Invented),
            _ => None,
        }
    }
}

/// A vault's random identifier. Shown as 32 lower-case hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VaultId(pub(crate) [u8; 16]);

impl fmt::Display for VaultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&secret::to_hex(&self.0))
    }
}

/// Where a vault's files are. The caller chooses the root folder; the core never works it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultPaths {
    /// The root folder, kept without a trailing separator.
    root: PathBuf,
}

impl VaultPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into().components().collect(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `<root>/vault.json`
    pub fn header(&self) -> PathBuf {
        self.root.join("vault.json")
    }

    /// `<root>/croesus.db`
    pub fn database(&self) -> PathBuf {
        self.root.join("croesus.db")
    }

    /// `<root>/vault/`
    pub fn documents(&self) -> PathBuf {
        self.root.join("vault")
    }

    /// `<root>/vault.json.prev`, the header kept from before the last write.
    pub fn header_prev(&self) -> PathBuf {
        self.root.join("vault.json.prev")
    }

    /// `<root>/vault.json.new`, the header being written.
    pub fn header_new(&self) -> PathBuf {
        self.root.join("vault.json.new")
    }

    /// `<root>/vault.lock`
    pub fn lock_file(&self) -> PathBuf {
        self.root.join("vault.lock")
    }

    /// `<root>.snapshots`, beside the root.
    pub fn snapshots(&self) -> PathBuf {
        self.sibling(".snapshots")
    }

    /// The root path with `suffix` appended to its last component, e.g. `<root>.old`.
    pub(crate) fn sibling(&self, suffix: &str) -> PathBuf {
        let mut path = OsString::from(self.root.as_os_str());
        path.push(suffix);
        PathBuf::from(path)
    }
}

/// What a header says before any key has checked it. Nothing in it is proven until an unlock
/// succeeds: anyone who can write the file can change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnverifiedDescription {
    pub vault_id: VaultId,
    pub kind: VaultKind,
    pub key_generation: u64,
    pub created_at: OffsetDateTime,
    pub passphrase_set_at: OffsetDateTime,
}

/// `create_at` at the present time (docs/plan.md section 5.4).
pub fn create(
    paths: &VaultPaths,
    passphrase: &Passphrase,
    kind: VaultKind,
    kdf: KdfParams,
) -> Result<(VaultSession, RecoveryKey)> {
    create_at(paths, passphrase, kind, kdf, OffsetDateTime::now_utc())
}

/// Makes a new vault at `paths` and opens it. The vault is built whole in `<root>.rotating`
/// and swapped in (task 1.6a), so an interruption leaves no vault or a whole one. In order:
/// 1. a root that is not a name (`.`, `..`), or the root, `<root>.old`, `<root>.rotating` or
///    `<root>.trash` a symbolic link, is `FolderUnusable` (`swap::refuse_unusable`); a `Real` vault in a debug build is
///    `RealVaultInDevBuild`, and so is a debug build beside a real vault
///    (`swap::refuse_real_in_debug`, before the repair of step 2 could move it);
///    `kdf` must lie between the floor and the ceiling, `passphrase` must reach the strength
///    floor, and `now` must have an RFC 3339 form. Nothing has been touched yet;
/// 2. the swap lock, and the repair of an earlier swap beside the root;
/// 3. the root must be absent or empty (`AlreadyExists` when it holds a vault, otherwise
///    `FolderNotEmpty`);
/// 4. in `<root>.rotating`, the private folder and its `vault/`; a random vault id, data key,
///    hashing salt, recovery salt and recovery key;
/// 5. the database: upgraded, the identity at key generation 1, the document key, the log row
///    `vault.created`; its `cipher_version` read; closed;
/// 6. `vault.json`: both wraps, sealed, read back and checked before it is written; the
///    folder flushed (point `create.staged_built`);
/// 7. `swap::install`;
/// 8. the vault's own lock, then the swap lock freed; the database opened again.
///
/// When the root was absent, the rename that puts the new folder in place is itself the
/// commit: a failure after it leaves a whole vault that opens with the passphrase, although its
/// recovery key never reached the caller (docs/plans/stage-1-vault.md, problem 16).
pub fn create_at(
    paths: &VaultPaths,
    passphrase: &Passphrase,
    kind: VaultKind,
    kdf: KdfParams,
    now: OffsetDateTime,
) -> Result<(VaultSession, RecoveryKey)> {
    swap::refuse_unusable(paths)?;
    if cfg!(debug_assertions) && kind == VaultKind::Real {
        return Err(Error::RealVaultInDevBuild);
    }
    swap::refuse_real_in_debug(paths)?;
    kdf.check()?;
    passphrase.check_strength()?;
    time_text(now)?;

    let swap_lock = SwapLock::acquire(paths)?;
    swap::repair_siblings(paths, &swap_lock)?;

    if !swap::is_empty_or_absent(paths.root())? {
        return Err(if swap::holds_vault(paths.root()) {
            Error::AlreadyExists
        } else {
            Error::FolderNotEmpty
        });
    }

    let staged = VaultPaths::new(paths.sibling(swap::NEW));
    create_private_dir(staged.root())?;
    create_private_dir(&staged.documents())?;
    let id = VaultId(random_array()?);
    let data_key = SecretBytes::<32>::random()?;
    let kdf_salt = random_array()?;
    let recovery_salt = random_array()?;
    let recovery_key = RecoveryKey::generate()?;

    let db_key = wrap::subkey(&data_key, &id, Purpose::Database);
    let cipher_version = build_database(&staged.database(), &db_key, &id, now)?;

    let mut built = {
        let key_a = kdf::derive_key_a(passphrase, &kdf_salt, &kdf)?;
        let key_b = wrap::derive_key_b(recovery_key.expose(), &recovery_salt);
        Header {
            format: FORMAT,
            vault_id: id,
            kind,
            key_generation: 1,
            created_at: now,
            passphrase_set_at: now,
            kdf,
            kdf_salt,
            recovery_salt,
            wrap_passphrase: wrap::wrap(
                &key_a,
                &data_key,
                &wrap::aad_passphrase(FORMAT, &id, kind, &kdf, &kdf_salt),
            )?,
            wrap_recovery: wrap::wrap(
                &key_b,
                &data_key,
                &wrap::aad_recovery(FORMAT, &id, kind, &recovery_salt),
            )?,
            cipher_version,
            header_check: [0; 32],
        }
    };
    built.seal(&data_key);
    let bytes = built.to_json();
    // The session keeps the header as the file holds it (times to the whole second), and a
    // header that would not load or verify is never written.
    let written = Header::from_json(&bytes)?;
    written.verify_check(&data_key)?;
    write_private_file(&staged.header(), &bytes)?;
    sync_dir(&staged.documents())?;
    sync_dir(staged.root())?;
    fault::point("create.staged_built")?;

    swap::install(paths, &swap_lock, OldFolder::Discard)?;

    let vault_lock = VaultLock::acquire(paths)?;
    drop(swap_lock);
    let conn = db::open(&paths.database(), &db_key)?;
    let session = VaultSession::new(
        conn,
        data_key,
        written,
        HeaderSource::Current,
        paths.clone(),
        vault_lock,
    );
    Ok((session, recovery_key))
}

/// Step 5 of `create_at`: the new database at `path`, closed again; returns what SQLCipher
/// reports as its `cipher_version`.
fn build_database(
    path: &Path,
    key: &SecretBytes<32>,
    id: &VaultId,
    now: OffsetDateTime,
) -> Result<String> {
    let mut conn = db::open(path, key)?;
    // A new database holds no data, so the hook that asks for a backup cannot be reached.
    db::migrate(&mut conn, db::MIGRATIONS, &mut |_| {
        Err(Error::UpgradeNeedsBackup)
    })?;
    db::write_identity(&conn, id, 1)?;
    let document_key = documents::new_document_key()?;
    conn.execute(
        "INSERT INTO secrets (name, value, updated_at) VALUES (?1, ?2, ?3)",
        (
            documents::DOCUMENT_KEY_NAME,
            document_key.as_bytes(),
            time_text(now)?,
        ),
    )
    .map_err(db::map_sqlite)?;
    drop(document_key);
    crate::log::record_at(&conn, LogCode::VaultCreated, &[], now)?;
    let cipher_version: String = conn
        .query_row("PRAGMA cipher_version", [], |r| r.get(0))
        .map_err(db::map_sqlite)?;
    conn.close().map_err(|(_, e)| db::map_sqlite(e))?;
    Ok(cipher_version)
}

/// `unlock_at` at the present time (docs/plan.md section 5.4).
pub fn unlock(paths: &VaultPaths, passphrase: &Passphrase) -> Result<VaultSession> {
    unlock_at(paths, passphrase, OffsetDateTime::now_utc())
}

/// Opens the vault at `paths` with `passphrase`, bringing its database up to date with this
/// build's migrations.
pub fn unlock_at(
    paths: &VaultPaths,
    passphrase: &Passphrase,
    now: OffsetDateTime,
) -> Result<VaultSession> {
    unlock_with(paths, passphrase, now, db::MIGRATIONS)
}

/// `unlock_at` with the migrations given. In order (R the root, O `<root>.old`, N
/// `<root>.rotating`):
/// 1. a root that is not a name, or a symbolic link among R, O, N and `<root>.trash`, is
///    `FolderUnusable` (`swap::refuse_unusable`); a debug build refuses a real vault (`swap::refuse_real_in_debug`);
/// 2. R holds no vault (`swap::holds_vault`) and neither O nor N exists: `NotFound`, and no
///    lock file is made in or beside R. Where O or N shows an interrupted swap, step 3 repairs
///    it first;
/// 3. the swap lock (busy: `InUse`), and the repair beside the root;
/// 4. R holds no vault: `NotFound`, and nothing has been created inside R;
/// 5. the vault's own lock (busy: `InUse`), the repair inside the root, the swap lock freed;
/// 6. `header::load`, which checks the hashing settings against the floor and ceiling; a
///    `Real` header in a debug build is `RealVaultInDevBuild`;
/// 7. key A, the passphrase wrap (`WrongPassphrase`), the header check (`HeaderTampered`);
/// 8. the database: there must be one (`HeaderDatabaseMismatch`, and none is created); opened
///    with its sub-key; upgraded with `migrations`, after a backup into `<root>.snapshots/`
///    (`snapshot_before_upgrade`), and the log row `database.upgraded` when a file was applied;
///    its identity checked;
/// 9. the header upkeep (`header_upkeep`);
/// 10. the files in `vault/` that no row names are removed
///     (`session.documents().sweep_orphans()`): what an interrupted `put` left behind.
pub(crate) fn unlock_with(
    paths: &VaultPaths,
    passphrase: &Passphrase,
    now: OffsetDateTime,
    migrations: &[db::Migration],
) -> Result<VaultSession> {
    let (vault_lock, found, source) = open_folder(paths)?;

    let data_key = {
        let key_a = kdf::derive_key_a(passphrase, &found.kdf_salt, &found.kdf)?;
        let aad = wrap::aad_passphrase(
            found.format,
            &found.vault_id,
            found.kind,
            &found.kdf,
            &found.kdf_salt,
        );
        wrap::unwrap(&key_a, &found.wrap_passphrase, &aad).ok_or(Error::WrongPassphrase)?
    };
    found.verify_check(&data_key)?;

    let conn = open_database(paths, &found, &data_key, migrations, now)?;
    header_upkeep(paths, &found, source)?;

    let session = VaultSession::new(conn, data_key, found, source, paths.clone(), vault_lock);
    session.documents().sweep_orphans()?;
    Ok(session)
}

/// Steps 1 to 6 of `unlock_with`: the vault's own lock, held, and the header with the file it
/// came from.
fn open_folder(paths: &VaultPaths) -> Result<(VaultLock, Header, HeaderSource)> {
    swap::refuse_unusable(paths)?;
    swap::refuse_real_in_debug(paths)?;

    let interrupted =
        swap::exists(&paths.sibling(swap::OLD))? || swap::exists(&paths.sibling(swap::NEW))?;
    if !interrupted && !swap::holds_vault(paths.root()) {
        return Err(Error::NotFound);
    }

    let swap_lock = SwapLock::acquire(paths)?;
    swap::repair_siblings(paths, &swap_lock)?;

    if !swap::holds_vault(paths.root()) {
        return Err(Error::NotFound);
    }

    let vault_lock = VaultLock::acquire(paths)?;
    swap::repair_in_root(paths, &vault_lock)?;
    drop(swap_lock);

    let (found, source) = header::load(paths)?;
    if cfg!(debug_assertions) && found.kind == VaultKind::Real {
        return Err(Error::RealVaultInDevBuild);
    }
    Ok((vault_lock, found, source))
}

/// Step 8 of `unlock_with`: the database of the vault whose header is `found`, opened with the
/// sub-key of `data_key`, upgraded with `migrations` after `snapshot_before_upgrade` (the log
/// row `database.upgraded` when at least one file was applied) and checked against the header.
fn open_database(
    paths: &VaultPaths,
    found: &Header,
    data_key: &SecretBytes<32>,
    migrations: &[db::Migration],
    now: OffsetDateTime,
) -> Result<rusqlite::Connection> {
    if !swap::exists(&paths.database())? {
        return Err(Error::HeaderDatabaseMismatch);
    }
    let mut conn = db::open(
        &paths.database(),
        &wrap::subkey(data_key, &found.vault_id, Purpose::Database),
    )?;
    let applied = db::migrate(&mut conn, migrations, &mut |conn| {
        snapshot_before_upgrade(conn, paths, found, data_key, now)
    })?;
    if applied > 0 {
        crate::log::record_at(&conn, LogCode::DatabaseUpgraded, &[], now)?;
    }
    db::check_identity(&conn, &found.vault_id, found.key_generation)?;
    Ok(conn)
}

/// The hook `db::migrate` calls before it upgrades a database that holds data: a backup of the
/// vault into `<root>.snapshots/` (`backup::write`). An upgrade never runs without it:
/// - written: the upgrade goes ahead;
/// - `BackupExists`: an earlier attempt in the same second took the snapshot. If the folder
///   `<root>.snapshots/<backup::folder_name(now)>` passes `backup::verify_with_key` and its
///   header has this vault id and key generation, it counts as taken;
/// - `DocumentCorrupt`, or `BackupInvalid` with the reason `database` or `identity`: the
///   vault's own content cannot be signed (a document file missing or altered, a database copy
///   that fails its check). The snapshot is then the whole copy `backup::copy_whole` makes; once
///   it is made the upgrade goes ahead, and any failure of it (a copy of the same name already
///   there included) is `UpgradeNeedsBackup`. Refusing the upgrade instead would lock the owner
///   out of a vault with one damaged document after any update that adds a migration;
/// - any other error is `UpgradeNeedsBackup`, and nothing is upgraded.
///
/// An interrupted upgrade is tried again at the next unlock, snapshot first; a retry in a later
/// second leaves a second snapshot.
fn snapshot_before_upgrade(
    conn: &rusqlite::Connection,
    paths: &VaultPaths,
    found: &Header,
    data_key: &SecretBytes<32>,
    now: OffsetDateTime,
) -> Result<()> {
    match backup::write(conn, found, data_key, paths, &paths.snapshots(), now) {
        Ok(_) => Ok(()),
        Err(Error::BackupExists) => {
            let taken = paths.snapshots().join(backup::folder_name(now));
            match backup::verify_with_key(&taken, data_key) {
                Ok(header)
                    if header.vault_id == found.vault_id
                        && header.key_generation == found.key_generation =>
                {
                    Ok(())
                }
                _ => Err(Error::UpgradeNeedsBackup),
            }
        }
        Err(
            Error::DocumentCorrupt
            | Error::BackupInvalid {
                reason: "database" | "identity",
            },
        ) => backup::copy_whole(paths, now)
            .map(|_| ())
            .map_err(|_| Error::UpgradeNeedsBackup),
        Err(_) => Err(Error::UpgradeNeedsBackup),
    }
}

/// Step 9 of `unlock_with`, once the vault has opened with `found`:
/// - loaded from `vault.json.prev`: `header::write_atomic` puts `found` in place of the damaged
///   `vault.json` (the session still reports `HeaderSource::Previous`);
/// - loaded from `vault.json`, and `vault.json.prev` exists with other bytes:
///   `header::retire_previous`. This finishes a header change cut off right after its rename,
///   whose kept copy may still hold the old wraps.
fn header_upkeep(paths: &VaultPaths, found: &Header, source: HeaderSource) -> Result<()> {
    match source {
        HeaderSource::Previous => header::write_atomic(paths, found),
        HeaderSource::Current => {
            let read_error = |e: std::io::Error| Error::Io {
                op: "read_header",
                kind: e.kind(),
            };
            let kept = match std::fs::read(paths.header_prev()) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(read_error(e)),
            };
            if kept != std::fs::read(paths.header()).map_err(read_error)? {
                header::retire_previous(paths)?;
            }
            Ok(())
        }
    }
}

/// `recover_at` at the present time (docs/plan.md section 5.4).
pub fn recover(
    paths: &VaultPaths,
    key: &RecoveryKey,
    new_passphrase: &Passphrase,
) -> Result<(VaultSession, RecoveryKey)> {
    recover_at(paths, key, new_passphrase, OffsetDateTime::now_utc())
}

/// Opens the vault at `paths` with its recovery key, and makes the owner choose a new
/// passphrase and take a new recovery key (docs/design.md section 9.2). In order:
/// 1. `new_passphrase` must reach the strength floor and `now` must have an RFC 3339 form;
///    nothing has been touched yet;
/// 2. steps 1 to 6 of `unlock_with` (the vault's own lock, the header);
/// 3. key B, the recovery wrap (`WrongRecoveryKey`), the header check (`HeaderTampered`);
/// 4. step 8 of `unlock_with` (the database, with the backup before an upgrade);
/// 5. a new hashing salt, recovery salt and recovery key; both wraps made again with the same
///    data key and hashing settings; `passphrase_set_at = now`; sealed; then
///    `session::replace_header`, logged as `vault.recovery_used`;
/// 6. nothing that can fail: the change is done, and its new recovery key must reach the
///    caller. Step 9 of `unlock_with` has nothing to do for the header just written (the
///    pattern retired the kept copy, or left it to the next unlock), so it is not run.
///    Step 10 is run after the change, and its error is not returned: the next unlock sweeps
///    again.
///
/// The key generation does not change. The session reports the file the header was first
/// loaded from, as `unlock` does. An error is returned only while the old header is still in
/// place (`session::replace_header`); an interruption after the new header's rename leaves a
/// vault that opens with the new passphrase, although its new recovery key never reached the
/// caller (docs/plans/stage-1-vault.md, problem 16).
pub fn recover_at(
    paths: &VaultPaths,
    key: &RecoveryKey,
    new_passphrase: &Passphrase,
    now: OffsetDateTime,
) -> Result<(VaultSession, RecoveryKey)> {
    new_passphrase.check_strength()?;
    time_text(now)?;
    let (vault_lock, found, source) = open_folder(paths)?;

    let data_key = {
        let key_b = wrap::derive_key_b(key.expose(), &found.recovery_salt);
        let aad = wrap::aad_recovery(
            found.format,
            &found.vault_id,
            found.kind,
            &found.recovery_salt,
        );
        wrap::unwrap(&key_b, &found.wrap_recovery, &aad).ok_or(Error::WrongRecoveryKey)?
    };
    found.verify_check(&data_key)?;

    let conn = open_database(paths, &found, &data_key, db::MIGRATIONS, now)?;

    let recovery_key = RecoveryKey::generate()?;
    let mut next = found;
    next.kdf_salt = random_array()?;
    next.recovery_salt = random_array()?;
    let key_a = kdf::derive_key_a(new_passphrase, &next.kdf_salt, &next.kdf)?;
    let key_b = wrap::derive_key_b(recovery_key.expose(), &next.recovery_salt);
    next.wrap_passphrase = wrap::wrap(
        &key_a,
        &data_key,
        &wrap::aad_passphrase(
            next.format,
            &next.vault_id,
            next.kind,
            &next.kdf,
            &next.kdf_salt,
        ),
    )?;
    next.wrap_recovery = wrap::wrap(
        &key_b,
        &data_key,
        &wrap::aad_recovery(next.format, &next.vault_id, next.kind, &next.recovery_salt),
    )?;
    next.passphrase_set_at = now;
    next.seal(&data_key);

    let written = session::replace_header(
        paths,
        &conn,
        &next,
        session::NewKeys {
            passphrase: Some(&key_a),
            recovery: Some(&key_b),
        },
        LogCode::RecoveryUsed,
        now,
    )?;

    let session = VaultSession::new(conn, data_key, written, source, paths.clone(), vault_lock);
    // Not returned (step 6): the change is done.
    let _ = session.documents().sweep_orphans();
    Ok((session, recovery_key))
}

/// Checks that `key` opens the vault at `paths` (the "test my recovery key" action of
/// docs/design.md section 9.2). It takes no lock and writes nothing, so it works while a
/// session is open. In order: a root that is not a name, or a symbolic link among the swap's
/// names, is `FolderUnusable` (`swap::refuse_unusable`); a debug build refuses a real vault (`swap::refuse_real_in_debug`);
/// `header::load`, and a `Real` header in a debug build is
/// `RealVaultInDevBuild`; key B; the recovery wrap (`WrongRecoveryKey`); the header check
/// (`HeaderTampered`).
pub fn test_recovery_key(paths: &VaultPaths, key: &RecoveryKey) -> Result<()> {
    swap::refuse_unusable(paths)?;
    swap::refuse_real_in_debug(paths)?;
    let (found, _) = header::load(paths)?;
    if cfg!(debug_assertions) && found.kind == VaultKind::Real {
        return Err(Error::RealVaultInDevBuild);
    }
    let key_b = wrap::derive_key_b(key.expose(), &found.recovery_salt);
    let aad = wrap::aad_recovery(
        found.format,
        &found.vault_id,
        found.kind,
        &found.recovery_salt,
    );
    let data_key =
        wrap::unwrap(&key_b, &found.wrap_recovery, &aad).ok_or(Error::WrongRecoveryKey)?;
    found.verify_check(&data_key)
}

/// What the header at `paths` says (`header::load`, with its fallback to `vault.json.prev`),
/// once `swap::refuse_unusable` has found the root usable, so that a caller learns of a root
/// that is not a name or is a link before it asks for a secret. It takes no lock, uses no key and writes
/// nothing.
pub fn peek(paths: &VaultPaths) -> Result<UnverifiedDescription> {
    swap::refuse_unusable(paths)?;
    let (found, _) = header::load(paths)?;
    Ok(UnverifiedDescription {
        vault_id: found.vault_id,
        kind: found.kind,
        key_generation: found.key_generation,
        created_at: found.created_at,
        passphrase_set_at: found.passphrase_set_at,
    })
}
