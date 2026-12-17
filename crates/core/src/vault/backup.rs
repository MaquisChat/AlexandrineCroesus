//! Backups (docs/design.md section 9.6): a self-contained folder that holds the encrypted
//! database, the header and every document file, and a signed list of them.
//!
//! A backup is the folder `Croesus-backup-<UTC time as YYYYMMDDTHHMMSSZ>` in a destination the
//! caller chooses. It holds `croesus.db` (an encrypted copy made with `VACUUM INTO`, under the
//! same key), `vault.json` (the session's header), `vault/` (a copy of every document file a
//! row names) and `manifest.json`: the size and SHA-256 of each of those files, signed with an
//! HMAC-SHA256 under the backup sub-key of the data key. It is built as `<name>.partial`,
//! renamed into place and then verified; a failed verification deletes it. Opening it needs
//! the passphrase or the recovery key, and a change to any byte of it is found by `verify`.
//!
//! `restore` puts a verified backup in place of a vault with the staged folder swap (task
//! 1.6a), after keeping the present state: a backup of it in `<root>.snapshots/` when the same
//! passphrase or recovery key opens it, otherwise the whole folder set aside there. `unlock`
//! takes a backup into `<root>.snapshots/` before it upgrades the database, or a whole copy of
//! the folder (`copy_whole`) when the vault's own content is too damaged to be signed. No backup
//! is written into, or restored from, the vault folder or a folder a swap discards.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, SignedDuration, UtcOffset};

use super::documents::is_document_file_name;
use super::fsutil::{
    copy_private_file, create_private_dir, create_private_dir_flushed, remove_tree_marker_last,
    sync_dir, write_private_file,
};
use super::header::{self, Header};
use super::kdf::derive_key_a;
use super::lockfile::{SwapLock, VaultLock};
use super::passphrase::Passphrase;
use super::recovery::RecoveryKey;
use super::secret::{SecretBytes, from_hex, to_hex};
use super::session::{Reauth, VaultSession};
use super::swap::OldFolder;
use super::wrap::{Purpose, aad_passphrase, aad_recovery, derive_key_b, lp, subkey, unwrap};
use super::{VaultId, VaultKind, VaultPaths, db, fault, swap};
use crate::error::{Error, Result};
use crate::log::{LogCode, record_at};
use crate::settings::{self, time_text};

/// The start of every backup folder's name.
const FOLDER_PREFIX: &str = "Croesus-backup-";
/// The start of the name of a vault folder `restore` set aside whole in `<root>.snapshots/`.
const REPLACED_PREFIX: &str = "Croesus-replaced-";
/// The start of the name of the whole copy of a vault `copy_whole` makes in `<root>.snapshots/`
/// before an upgrade, when the vault's own content stops a signed backup.
const COPY_PREFIX: &str = "Croesus-copy-";
/// The end of the name of a backup folder still being written.
const PARTIAL_SUFFIX: &str = ".partial";
/// The files and the folder of a backup, as the manifest names them.
const MANIFEST_FILE: &str = "manifest.json";
const DATABASE_FILE: &str = "croesus.db";
const HEADER_FILE: &str = "vault.json";
/// The header kept from before the last write, in a vault folder or a whole copy.
const PREVIOUS_HEADER_FILE: &str = "vault.json.prev";
const DOCUMENTS_FOLDER: &str = "vault";
/// The lock file in a vault's root, which `copy_whole` leaves out.
const LOCK_FILE: &str = "vault.lock";
/// The manifest format this program writes and reads.
const MANIFEST_FORMAT: u32 = 1;
/// The first field of the manifest's canonical bytes.
const MANIFEST_LABEL: &[u8] = b"croesus/v1/backup-manifest";
/// How long after the last backup the next one is due.
const BACKUP_INTERVAL_SECONDS: i64 = 24 * 60 * 60;

/// What `create` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    pub path: PathBuf,
    /// The time in the manifest: `now` in UTC to the whole second.
    pub created_at: OffsetDateTime,
    pub key_generation: u64,
    /// How many files the manifest lists.
    pub files: u32,
}

/// What opens a backup, and the vault a restore replaces: its passphrase or its recovery key.
pub enum Credential<'a> {
    Passphrase(&'a Passphrase),
    RecoveryKey(&'a RecoveryKey),
}

impl Credential<'_> {
    /// The data key `header` wraps for this credential, checked against the header: a wrap
    /// that does not open is `WrongPassphrase` or `WrongRecoveryKey`, a header check that does
    /// not fit `HeaderTampered`.
    fn open(&self, header: &Header) -> Result<SecretBytes<32>> {
        let data_key = match self {
            Credential::Passphrase(passphrase) => {
                let key_a = derive_key_a(passphrase, &header.kdf_salt, &header.kdf)?;
                let aad = aad_passphrase(
                    header.format,
                    &header.vault_id,
                    header.kind,
                    &header.kdf,
                    &header.kdf_salt,
                );
                unwrap(&key_a, &header.wrap_passphrase, &aad).ok_or(Error::WrongPassphrase)?
            }
            Credential::RecoveryKey(key) => {
                let key_b = derive_key_b(key.expose(), &header.recovery_salt);
                let aad = aad_recovery(
                    header.format,
                    &header.vault_id,
                    header.kind,
                    &header.recovery_salt,
                );
                unwrap(&key_b, &header.wrap_recovery, &aad).ok_or(Error::WrongRecoveryKey)?
            }
        };
        header.verify_check(&data_key)?;
        Ok(data_key)
    }
}

/// What `restore` did with the vault it replaced.
#[derive(Debug, PartialEq, Eq)]
pub enum Previous {
    /// There was no vault in the folder.
    None,
    /// A verified backup of it, at this path in `<root>.snapshots/`; the folder is gone.
    BackedUp(PathBuf),
    /// The folder itself, kept whole at this path in `<root>.snapshots/`: the credential did
    /// not open it, it could not be backed up, or it held a file that is not the vault's own.
    SetAside(PathBuf),
}

/// What `restore` put in place, and what it did with the vault that was there.
#[derive(Debug, PartialEq, Eq)]
pub struct RestoreReport {
    pub vault_id: VaultId,
    pub key_generation: u64,
    pub backup_created_at: OffsetDateTime,
    pub previous: Previous,
    /// The recovery key opened the backup. Using it forces a new passphrase and a new recovery
    /// key (docs/design.md section 9.2), so the caller goes on to `recover` with the same key
    /// before the vault is used; the restored header still opens with it until then.
    pub needs_recover: bool,
}

/// What a backup's `vault.json` and `manifest.json` say before any key has checked them.
/// Nothing in it is proven until the backup opens with its passphrase or recovery key:
/// anyone who can write the files can change them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnverifiedBackup {
    pub path: PathBuf,
    pub vault_id: VaultId,
    pub kind: VaultKind,
    pub key_generation: u64,
    pub backup_created_at: OffsetDateTime,
    /// When the passphrase this backup opens with was set.
    pub passphrase_set_at: OffsetDateTime,
}

/// What a folder this module makes in a backup destination or in `<root>.snapshots` is, by its
/// name. Each holds a header of the vault it was made from, and opens with that vault's
/// passphrase or recovery key as they were when it was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyKind {
    /// A backup, `Croesus-backup-<time>`.
    Backup,
    /// A backup or a whole copy stopped before its final rename, `Croesus-backup-<time>.partial`
    /// or `Croesus-copy-<time>.partial`. The next backup to the same folder deletes it.
    Unfinished,
    /// A vault folder `restore` kept whole, `Croesus-replaced-<time>`.
    SetAside,
    /// A whole copy of the vault taken before an upgrade, `Croesus-copy-<time>`.
    WholeCopy,
}

/// A folder `copies_in` found: where it is, what it is, the vault and key generation its header
/// states, and the time in its name. Nothing in it is proven: anyone who can write the files
/// can change them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierCopy {
    pub path: PathBuf,
    pub kind: CopyKind,
    pub vault_id: VaultId,
    pub key_generation: u64,
    pub created_at: OffsetDateTime,
}

/// One file the manifest lists: its path inside the backup (with `/`), size and SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManifestEntry {
    pub path: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// `manifest.json`, as its values. `files` is sorted by `path`, each path once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Manifest {
    pub format: u32,
    pub vault_id: VaultId,
    pub key_generation: u64,
    pub created_at: OffsetDateTime,
    pub files: Vec<ManifestEntry>,
    pub hmac: [u8; 32],
}

/// The file as JSON holds it. Fields are written in this order; an unknown, missing,
/// repeated or wrongly typed field is refused.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestFile {
    format: u32,
    vault_id: String,
    key_generation: u64,
    created_at: String,
    files: Vec<EntryFile>,
    hmac: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryFile {
    path: String,
    size: u64,
    sha256: String,
}

impl Manifest {
    /// The file's bytes: pretty-printed JSON with the fields in a fixed order, then a newline.
    pub(crate) fn to_json(&self) -> Vec<u8> {
        let file = ManifestFile {
            format: self.format,
            vault_id: self.vault_id.to_string(),
            key_generation: self.key_generation,
            created_at: manifest_time_text(self.created_at),
            files: self
                .files
                .iter()
                .map(|entry| EntryFile {
                    path: entry.path.clone(),
                    size: entry.size,
                    sha256: to_hex(&entry.sha256),
                })
                .collect(),
            hmac: to_hex(&self.hmac),
        };
        let mut out =
            serde_json::to_vec_pretty(&file).expect("the manifest holds only text and numbers");
        out.push(b'\n');
        out
    }

    /// Reads a manifest, strictly; any fault is `BackupInvalid { reason: "manifest" }`. Refused:
    /// JSON that is not exactly the fields above; a format other than 1; a vault id or hash
    /// that is not lower-case hex of its length; a key generation of 0; a time not written
    /// `YYYY-MM-DDTHH:MM:SSZ`; a path other than `croesus.db`, `vault.json` or `vault/` and a
    /// name `DocumentStore::put` gives; paths not in strictly increasing order; a list without
    /// `croesus.db` or `vault.json`.
    pub(crate) fn from_json(bytes: &[u8]) -> Result<Manifest> {
        let refused = || invalid("manifest");
        let file: ManifestFile = serde_json::from_slice(bytes).map_err(|_| refused())?;
        if file.format != MANIFEST_FORMAT || file.key_generation < 1 {
            return Err(refused());
        }
        let vault_id = VaultId(hex_array(&file.vault_id).ok_or_else(refused)?);
        let created_at = parse_time(&file.created_at).ok_or_else(refused)?;
        let mut files: Vec<ManifestEntry> = Vec::with_capacity(file.files.len());
        for entry in file.files {
            let in_order = files.last().is_none_or(|last| last.path < entry.path);
            if !in_order || !is_listable_path(&entry.path) {
                return Err(refused());
            }
            files.push(ManifestEntry {
                sha256: hex_array(&entry.sha256).ok_or_else(refused)?,
                path: entry.path,
                size: entry.size,
            });
        }
        let lists = |path: &str| files.iter().any(|entry| entry.path == path);
        if !lists(DATABASE_FILE) || !lists(HEADER_FILE) {
            return Err(refused());
        }
        Ok(Manifest {
            format: file.format,
            vault_id,
            key_generation: file.key_generation,
            created_at,
            files,
            hmac: hex_array(&file.hmac).ok_or_else(refused)?,
        })
    }

    /// The entry for `path`, if the manifest lists it.
    fn entry(&self, path: &str) -> Option<&ManifestEntry> {
        self.files
            .binary_search_by(|entry| entry.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.files[i])
    }

    /// HMAC-SHA256 of the canonical bytes under the backup sub-key of `data_key` for the
    /// vault `id`.
    fn mac(&self, data_key: &SecretBytes<32>, id: &VaultId) -> Hmac<Sha256> {
        let key = subkey(data_key, id, Purpose::Backup);
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key.expose())
            .expect("HMAC takes a key of any length");
        mac.update(&manifest_canonical_bytes(self));
        mac
    }
}

/// `lp("croesus/v1/backup-manifest") lp(format) lp(vault id) lp(key_generation as u64)
/// lp(created_at)`, then for each file in order `lp(path) lp(size as u64) lp(sha256)`:
/// numbers big-endian, the vault id and hashes as their bytes, text as UTF-8. 218 bytes for
/// the plan's example.
pub(crate) fn manifest_canonical_bytes(m: &Manifest) -> Vec<u8> {
    let mut out = Vec::with_capacity(94 + 100 * m.files.len());
    lp(&mut out, MANIFEST_LABEL);
    lp(&mut out, &m.format.to_be_bytes());
    lp(&mut out, &m.vault_id.0);
    lp(&mut out, &m.key_generation.to_be_bytes());
    lp(&mut out, manifest_time_text(m.created_at).as_bytes());
    for entry in &m.files {
        lp(&mut out, entry.path.as_bytes());
        lp(&mut out, &entry.size.to_be_bytes());
        lp(&mut out, &entry.sha256);
    }
    out
}

/// `create`'s folder name: `"Croesus-backup-"` and the time in UTC as `YYYYMMDDTHHMMSSZ`.
/// Callers first check that `now` has an RFC 3339 form (`settings::time_text`); every such
/// time has a UTC form.
pub(crate) fn folder_name(now: OffsetDateTime) -> String {
    format!("{FOLDER_PREFIX}{}", utc_stamp(now))
}

/// `now` in UTC as `YYYYMMDDTHHMMSSZ`, the end of the names of backup and set-aside folders.
fn utc_stamp(now: OffsetDateTime) -> String {
    let utc = now.checked_to_offset(UtcOffset::UTC).unwrap_or(now);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        utc.year(),
        u8::from(utc.month()),
        utc.day(),
        utc.hour(),
        utc.minute(),
        utc.second()
    )
}

/// Writes a backup of the session's vault into `destination` (`write`), then records its
/// time (`settings::set_last_backup_at`) and the log row `backup.written`.
pub fn create(
    session: &VaultSession,
    destination: &Path,
    now: OffsetDateTime,
) -> Result<BackupInfo> {
    let info = write(
        session.conn(),
        session.header(),
        session.data_key(),
        session.paths(),
        destination,
        now,
    )?;
    settings::set_last_backup_at(session.conn(), now)?;
    record_at(session.conn(), LogCode::BackupWritten, &[], now)?;
    Ok(info)
}

/// Checks the backup at `backup` with the session's data key (`verify_with_key`). A backup of
/// another vault, or of this one before its keys were rotated, fails at its `hmac`.
pub fn verify(session: &VaultSession, backup: &Path) -> Result<()> {
    verify_with_key(backup, session.data_key()).map(|_| ())
}

/// What the backup at `backup` says about itself: steps 1 and 2 of `verify_with_key`, which
/// read `manifest.json` and `vault.json` and use no key.
pub fn describe_backup(backup: &Path) -> Result<UnverifiedBackup> {
    let (manifest, header) = read_manifest_and_header(backup)?;
    Ok(UnverifiedBackup {
        path: backup.to_path_buf(),
        vault_id: header.vault_id,
        kind: header.kind,
        key_generation: header.key_generation,
        backup_created_at: manifest.created_at,
        passphrase_set_at: header.passphrase_set_at,
    })
}

/// Every folder in `destination` named `Croesus-backup-…` (and not `….partial`) that
/// `describe_backup` can describe, oldest first (by the manifest's time, then by path). Links
/// are not followed. A missing destination holds none.
pub fn list(destination: &Path) -> Result<Vec<UnverifiedBackup>> {
    let entries = match fs::read_dir(destination) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_error("read_dir")(e)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io_error("read_dir"))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with(FOLDER_PREFIX)
            || name.ends_with(PARTIAL_SUFFIX)
            || !entry.file_type().map_err(io_error("file_type"))?.is_dir()
        {
            continue;
        }
        if let Ok(described) = describe_backup(&entry.path()) {
            found.push(described);
        }
    }
    found.sort_by(|a, b| (a.backup_created_at, &a.path).cmp(&(b.backup_created_at, &b.path)));
    Ok(found)
}

/// Every folder in `folder` (a link is not followed) whose name `copy_kind` recognises and whose
/// header loads (`header::load`, with its fallback to `vault.json.prev`), oldest first (by the
/// time in its name, then by path). A missing folder holds none. Rotation lists the ones of its
/// vault at a lower key generation (added by the stage 1 security review, findings F15 and F28:
/// every one of them still opens with the old keys).
pub fn copies_in(folder: &Path) -> Result<Vec<EarlierCopy>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_error("read_dir")(e)),
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io_error("read_dir"))?;
        let name = entry.file_name();
        let Some((kind, created_at)) = name.to_str().and_then(copy_kind) else {
            continue;
        };
        if !entry.file_type().map_err(io_error("file_type"))?.is_dir() {
            continue;
        }
        let path = entry.path();
        if let Ok((header, _)) = header::load(&VaultPaths::new(&path)) {
            found.push(EarlierCopy {
                path,
                kind,
                vault_id: header.vault_id,
                key_generation: header.key_generation,
                created_at,
            });
        }
    }
    found.sort_by(|a, b| (a.created_at, &a.path).cmp(&(b.created_at, &b.path)));
    Ok(found)
}

/// The kind of a folder this module names `name`, and the time in the name; `None` for any
/// other name.
fn copy_kind(name: &str) -> Option<(CopyKind, OffsetDateTime)> {
    let (rest, unfinished) = match name.strip_suffix(PARTIAL_SUFFIX) {
        Some(rest) => (rest, true),
        None => (name, false),
    };
    let (kind, stamp) = [
        (FOLDER_PREFIX, CopyKind::Backup),
        (COPY_PREFIX, CopyKind::WholeCopy),
        (REPLACED_PREFIX, CopyKind::SetAside),
    ]
    .into_iter()
    .find_map(|(prefix, kind)| rest.strip_prefix(prefix).map(|stamp| (kind, stamp)))?;
    let kind = match (kind, unfinished) {
        // A folder set aside is renamed into place whole; it is never written as `….partial`.
        (CopyKind::SetAside, true) => return None,
        (_, true) => CopyKind::Unfinished,
        (kind, false) => kind,
    };
    Some((kind, parse_stamp(stamp)?))
}

/// The time a name's end `YYYYMMDDTHHMMSSZ` states, written exactly as `utc_stamp` writes it.
fn parse_stamp(stamp: &str) -> Option<OffsetDateTime> {
    let digits = stamp.as_bytes();
    let fits = digits.len() == 16
        && digits[8] == b'T'
        && digits[15] == b'Z'
        && digits[..8]
            .iter()
            .chain(&digits[9..15])
            .all(u8::is_ascii_digit);
    if !fits {
        return None;
    }
    let text = format!(
        "{}-{}-{}T{}:{}:{}Z",
        &stamp[..4],
        &stamp[4..6],
        &stamp[6..8],
        &stamp[9..11],
        &stamp[11..13],
        &stamp[13..15]
    );
    parse_time(&text).filter(|time| utc_stamp(*time) == stamp)
}

/// Puts the backup at `backup` in place of the vault at `paths`, which may be absent or an empty
/// folder. In order (R the root, N `<root>.rotating`):
/// 1. `now` must have an RFC 3339 form; a root that is not a name, or a symbolic link among R,
///    N, `<root>.old` and `<root>.trash`, is `FolderUnusable` (`swap::refuse_unusable`); a
///    backup that lies inside R, N, `<root>.old` or `<root>.trash` is `BackupInvalid { reason: "inside_vault" }` (`refuse_inside_vault`): the
///    swap or its repair would move or delete it; the backup's `vault.json` must be a regular
///    file (`BackupInvalid { reason: "missing_file" }`) and pass `Header::from_json` (its error
///    is returned unchanged); in a debug build a `Real` header is `RealVaultInDevBuild`, and so is
///    a real vault at `paths` (`swap::refuse_real_in_debug`). Nothing has been touched;
/// 2. the swap lock (busy: `InUse`) and the repair beside the root. If R holds a vault, its own
///    lock (busy: `InUse`) and the repair inside it; otherwise R must be empty or absent
///    (`FolderNotEmpty`);
/// 3. the backup's data key, opened with `credential` (`WrongPassphrase` or
///    `WrongRecoveryKey`) and checked against its header; `verify_with_key`, whose header must be
///    the one step 1 read (`"manifest"`); the copy's database must not have been upgraded past
///    this build's migrations (`db::refuse_too_new`: `DatabaseTooNew`; added by the stage 1
///    security review, finding F31: such a backup replaced the working vault with one this
///    build cannot open). A refusal up to here has changed nothing on disk;
/// 4. the present state kept, if R holds a vault: `header::load`, the same credential, the
///    database opened under its sub-key, and `write` into `<root>.snapshots/`
///    (`Previous::BackedUp`). If any of it fails (an injected fault is returned as it is), the
///    `*.partial` folders this module makes there are deleted and R will be kept whole as
///    `<root>.snapshots/Croesus-replaced-<YYYYMMDDTHHMMSSZ>` (`Previous::SetAside`; a folder of
///    that name already there is `BackupExists`, and nothing has changed). R that holds
///    anything but a vault folder's own files (`swap::holds_only_vault_files`) is kept whole in
///    the same way, without a backup: a backup holds only the vault's own files, and R is then
///    deleted (added by the stage 1 security review, finding F18);
/// 5. N built: every file the manifest lists copied into it, each copy's size (`"size"`) and
///    SHA-256 (`"hash"`) checked against the manifest; N and `N/vault` flushed (point
///    `restore.staged_built`). A failure leaves N for the next repair to delete;
/// 6. `swap::install`, keeping R as step 4 decided or discarding it.
///
/// No session is returned: the caller then unlocks with the passphrase, or, when the report's
/// `needs_recover` says the recovery key opened the backup, recovers with that key.
pub fn restore(
    backup: &Path,
    paths: &VaultPaths,
    credential: Credential<'_>,
    now: OffsetDateTime,
) -> Result<RestoreReport> {
    let stamp = utc_stamp(whole_second(now)?);
    swap::refuse_unusable(paths)?;
    refuse_inside_vault(paths, backup)?;
    let header_path = backup.join(HEADER_FILE);
    if !is_regular_file(&header_path).unwrap_or(false) {
        return Err(invalid("missing_file"));
    }
    let found = Header::from_json(&fs::read(&header_path).map_err(io_error("read_header"))?)?;
    if cfg!(debug_assertions) && found.kind == VaultKind::Real {
        return Err(Error::RealVaultInDevBuild);
    }
    swap::refuse_real_in_debug(paths)?;

    let swap_lock = SwapLock::acquire(paths)?;
    swap::repair_siblings(paths, &swap_lock)?;
    let vault_lock = if swap::holds_vault(paths.root()) {
        let lock = VaultLock::acquire(paths)?;
        swap::repair_in_root(paths, &lock)?;
        Some(lock)
    } else if swap::is_empty_or_absent(paths.root())? {
        None
    } else {
        return Err(Error::FolderNotEmpty);
    };

    let data_key = credential.open(&found)?;
    let (manifest, verified, user_version) = verify_fully(backup, &data_key)?;
    if verified != found {
        return Err(invalid("manifest"));
    }
    db::refuse_too_new(user_version, db::MIGRATIONS)?;

    let set_aside = || -> Result<Previous> {
        let snapshots = paths.snapshots();
        if swap::exists(&snapshots)? {
            remove_partial_folders(&snapshots)?;
        }
        let kept = snapshots.join(format!("{REPLACED_PREFIX}{stamp}"));
        if swap::exists(&kept)? {
            return Err(Error::BackupExists);
        }
        Ok(Previous::SetAside(kept))
    };
    let previous = if vault_lock.is_none() {
        Previous::None
    } else if !swap::holds_only_vault_files(paths.root())? {
        // A backup holds only the vault's own files, and the folder is then deleted whole
        // (security review, finding F18).
        set_aside()?
    } else {
        match back_up_present(paths, &credential, now) {
            Ok(snapshot) => Previous::BackedUp(snapshot),
            Err(e @ Error::InjectedFault { .. }) => return Err(e),
            Err(_) => set_aside()?,
        }
    };

    build_staged(backup, &manifest, paths)?;
    fault::point("restore.staged_built")?;

    let old = match &previous {
        Previous::SetAside(kept) => OldFolder::KeepAs(kept),
        Previous::None | Previous::BackedUp(_) => OldFolder::Discard,
    };
    swap::install(paths, &swap_lock, old)?;
    drop(vault_lock);
    drop(swap_lock);
    Ok(RestoreReport {
        vault_id: found.vault_id,
        key_generation: found.key_generation,
        backup_created_at: manifest.created_at,
        previous,
        needs_recover: matches!(credential, Credential::RecoveryKey(_)),
    })
}

/// Step 4 of `restore`: a backup of the vault at `paths`, opened with `credential`, written into
/// `<root>.snapshots/`; the path of its folder. A missing database is
/// `HeaderDatabaseMismatch`, before `db::open` could make an empty one in the kept vault.
fn back_up_present(
    paths: &VaultPaths,
    credential: &Credential<'_>,
    now: OffsetDateTime,
) -> Result<PathBuf> {
    let (present, _) = header::load(paths)?;
    let data_key = credential.open(&present)?;
    if !is_regular_file(&paths.database())? {
        return Err(Error::HeaderDatabaseMismatch);
    }
    let conn = db::open(
        &paths.database(),
        &subkey(&data_key, &present.vault_id, Purpose::Database),
    )?;
    let written = write(&conn, &present, &data_key, paths, &paths.snapshots(), now);
    drop(conn.close());
    Ok(written?.path)
}

/// Step 5 of `restore`: `<root>.rotating` with `vault/`, and a copy of every file `manifest`
/// lists, each read back and checked against it; both folders flushed.
fn build_staged(backup: &Path, manifest: &Manifest, paths: &VaultPaths) -> Result<()> {
    let staged = VaultPaths::new(paths.sibling(swap::NEW));
    create_private_dir(staged.root())?;
    create_private_dir(&staged.documents())?;
    for entry in &manifest.files {
        let copy = staged.root().join(&entry.path);
        copy_private_file(&backup.join(&entry.path), &copy)?;
        let (size, sha256) = hash_file(&copy)?;
        if size != entry.size {
            return Err(invalid("size"));
        }
        if sha256 != entry.sha256 {
            return Err(invalid("hash"));
        }
    }
    sync_dir(&staged.documents())?;
    sync_dir(staged.root())
}

/// Deletes the backup folder at `backup`, or another folder `copies_in` lists. In order:
/// `reauth` must pass `Reauth::check`; `copy_kind` must recognise the folder's name
/// (`BackupInvalid { reason: "name" }`); it must be a folder (a link is not followed;
/// `"manifest"`). Then, for a `CopyKind::Backup`: its `manifest.json` is a regular file that
/// passes `Manifest::from_json` (`"manifest"`) and names this session's vault
/// (`BackupOtherVault`); it may hold nothing but `manifest.json`, the folder `vault`, regular
/// files the manifest lists and the Finder's `.DS_Store` (`holds_only_listed`; `"extra_file"`);
/// it is removed `manifest.json` last. For any other
/// kind (added by the stage 1 security review, findings F15 and F28): its header loads
/// (`header::load`; `"header"`) and names this session's vault (`BackupOtherVault`); it may
/// hold nothing but what a vault folder holds (`swap::holds_only_vault_files`: the regular files
/// `vault.json`, `vault.json.prev`, `vault.json.new`, `croesus.db`, `croesus.db-journal`,
/// `manifest.json`, `vault.lock`, `COMPLETE` and `.DS_Store`, and the folder `vault` with
/// regular files named as `DocumentStore::put` names them, with or without `.partial`, and
/// `.DS_Store`) (`"extra_file"`); it is removed with the header file it loaded from last. Then the folder that holds it is
/// flushed, so that a deletion cut short can be run again. No signature is checked: a copy made
/// before the keys were rotated no longer verifies, and those are what rotation asks the owner
/// to delete.
pub fn delete(
    session: &VaultSession,
    reauth: &Reauth,
    backup: &Path,
    now: OffsetDateTime,
) -> Result<()> {
    reauth.check(session, now)?;
    let (kind, _) = backup
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(copy_kind)
        .ok_or_else(|| invalid("name"))?;
    if !fs::symlink_metadata(backup).is_ok_and(|meta| meta.is_dir()) {
        return Err(invalid("manifest"));
    }
    if kind == CopyKind::Backup {
        let manifest = read_manifest(backup)?;
        if manifest.vault_id != session.vault_id() {
            return Err(Error::BackupOtherVault);
        }
        holds_only_listed(backup, &manifest)?;
        return remove_tree_marker_last(backup, MANIFEST_FILE);
    }
    let (found, source) = header::load(&VaultPaths::new(backup)).map_err(|_| invalid("header"))?;
    if found.vault_id != session.vault_id() {
        return Err(Error::BackupOtherVault);
    }
    if !swap::holds_only_vault_files(backup)? {
        return Err(invalid("extra_file"));
    }
    let marker = match source {
        header::HeaderSource::Current => HEADER_FILE,
        header::HeaderSource::Previous => PREVIOUS_HEADER_FILE,
    };
    remove_tree_marker_last(backup, marker)
}

/// Whether a backup is due: none yet, 24 hours or more since `last`, or `last` later than
/// `now`. A `last` in the future was written while the clock was ahead; waiting for it would
/// stop the daily backup for as long as the clock was wrong (security review, finding F36).
/// The backup then taken records `now`, so the next one is due 24 hours later.
pub fn backup_due(now: OffsetDateTime, last: Option<OffsetDateTime>) -> bool {
    last.is_none_or(|last| {
        last > now || now - last >= SignedDuration::seconds(BACKUP_INTERVAL_SECONDS)
    })
}

/// Writes a backup of the vault at `root`, whose open database is `conn`, header `header` and
/// data key `data_key`, into `destination`. `now` must have an RFC 3339 form
/// (`settings::time_text`) before anything is touched. Then, in order (P is
/// `<destination>/<folder_name(now)>.partial`):
/// 1. a destination that is the root, or lies inside it or inside `<root>.rotating`,
///    `<root>.old` or `<root>.trash`, is `BackupInvalid { reason: "inside_vault" }`, before
///    anything is touched (`refuse_inside_vault`): a rotation or a restore discards those folders
///    whole, with every backup in them. Then `PRAGMA cipher_integrity_check` on `conn` must
///    return no row (`BackupInvalid { reason: "database" }`, before anything is touched):
///    SQLCipher reads a page that fails its check as zeros without an error, so a copy of a
///    damaged database would pass its own checks (security review, finding F14). A missing
///    destination is created private, and each
///    folder created is flushed into the folder that holds it; every `*.partial` folder this
///    module makes in it is deleted (`remove_partial_folders`);
/// 2. a folder of the final name already there is `BackupExists`;
/// 3. P and `P/vault`, private;
/// 4. `db::snapshot_into(conn, P/croesus.db)` (point `backup.database_copied`);
/// 5. `P/vault.json` from `header`; every file the `documents` table names copied into
///    `P/vault/` (a name not of the form `put` gives, or a file that is missing or not a
///    regular file, is `DocumentCorrupt`) (point `backup.documents_copied`);
/// 6. the manifest, from the files as written, read back; `P/manifest.json`; `P/vault` and P
///    flushed (point `backup.manifest_written`);
/// 7. P renamed to the final name; the destination flushed;
/// 8. `verify_with_key`: if it fails, the folder is deleted and its error returned.
///
/// An interruption before step 7 leaves only P, which the next `write` to the destination
/// deletes; `list` never shows it.
pub(crate) fn write(
    conn: &rusqlite::Connection,
    header: &Header,
    data_key: &SecretBytes<32>,
    root: &VaultPaths,
    destination: &Path,
    now: OffsetDateTime,
) -> Result<BackupInfo> {
    let created_at = whole_second(now)?;
    refuse_inside_vault(root, destination)?;
    // SQLCipher hands `VACUUM INTO` a page whose check fails as zeros, with no error, so the
    // copy alone would verify (security review, finding F14). The check reads the file's pages
    // directly, not through this connection's page cache.
    if !db::pragma_rows(conn, "cipher_integrity_check")?.is_empty() {
        return Err(invalid("database"));
    }

    if !swap::exists(destination)? {
        create_private_dir_flushed(destination)?;
    }
    remove_partial_folders(destination)?;

    let name = folder_name(created_at);
    let final_path = destination.join(&name);
    if swap::exists(&final_path)? {
        return Err(Error::BackupExists);
    }

    let partial = destination.join(format!("{name}{PARTIAL_SUFFIX}"));
    let staged = VaultPaths::new(&partial);
    create_private_dir(staged.root())?;
    create_private_dir(&staged.documents())?;

    db::snapshot_into(conn, &staged.database())?;
    fault::point("backup.database_copied")?;

    write_private_file(&staged.header(), &header.to_json())?;
    let documents = document_files(conn)?;
    for file in &documents {
        let from = root.documents().join(file);
        if !is_regular_file(&from)? {
            return Err(Error::DocumentCorrupt);
        }
        copy_private_file(&from, &staged.documents().join(file))?;
    }
    fault::point("backup.documents_copied")?;

    let mut files = Vec::with_capacity(documents.len() + 2);
    files.push(read_back(DATABASE_FILE.to_owned(), &staged.database())?);
    files.push(read_back(HEADER_FILE.to_owned(), &staged.header())?);
    for file in &documents {
        files.push(read_back(
            format!("{DOCUMENTS_FOLDER}/{file}"),
            &staged.documents().join(file),
        )?);
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut manifest = Manifest {
        format: MANIFEST_FORMAT,
        vault_id: header.vault_id,
        key_generation: header.key_generation,
        created_at,
        files,
        hmac: [0; 32],
    };
    manifest.hmac = manifest
        .mac(data_key, &header.vault_id)
        .finalize()
        .into_bytes()
        .into();
    write_private_file(&partial.join(MANIFEST_FILE), &manifest.to_json())?;
    sync_dir(&staged.documents())?;
    sync_dir(&partial)?;
    fault::point("backup.manifest_written")?;

    fs::rename(&partial, &final_path).map_err(io_error("rename"))?;
    sync_dir(destination)?;

    if let Err(e) = verify_with_key(&final_path, data_key) {
        // The verification's error is the one returned; a folder that cannot be deleted stays.
        if fs::remove_dir_all(&final_path).is_ok() {
            let _ = sync_dir(destination);
        }
        return Err(e);
    }
    Ok(BackupInfo {
        path: final_path,
        created_at,
        key_generation: header.key_generation,
        files: u32::try_from(manifest.files.len()).unwrap_or(u32::MAX),
    })
}

/// A whole copy of the vault at `paths`, which stands for the backup before an upgrade when the
/// vault's own content stops `write` (a document file missing or altered, a database copy that
/// fails its check): a signed backup cannot be made of such a vault, and refusing the upgrade
/// would lock the owner out of it after an update. In order (S is `<root>.snapshots`):
/// 1. `now` must have an RFC 3339 form; a missing S is created private, and each folder created
///    is flushed into the folder that holds it; every `*.partial` folder this module makes in S
///    is deleted;
/// 2. a folder `Croesus-copy-<YYYYMMDDTHHMMSSZ>` already there is `BackupExists`;
/// 3. `<that name>.partial` and its `vault/`, private; a private copy of every regular file in
///    the root but `vault.lock`, and of every regular file in `vault/` (links and other folders
///    are not copied); both folders flushed;
/// 4. renamed to the final name; S flushed.
///
/// Returns the copy's path. Nothing in it is checked: it holds the vault as it was, damage
/// included, and opens with the vault's passphrase or recovery key. The database is copied as
/// its file holds it, which is whole while no transaction is open (journal mode `DELETE`), as
/// when `db::migrate` calls the hook.
pub(crate) fn copy_whole(paths: &VaultPaths, now: OffsetDateTime) -> Result<PathBuf> {
    let stamp = utc_stamp(whole_second(now)?);
    let snapshots = paths.snapshots();
    if !swap::exists(&snapshots)? {
        create_private_dir_flushed(&snapshots)?;
    }
    remove_partial_folders(&snapshots)?;
    let name = format!("{COPY_PREFIX}{stamp}");
    let final_path = snapshots.join(&name);
    if swap::exists(&final_path)? {
        return Err(Error::BackupExists);
    }
    let partial = snapshots.join(format!("{name}{PARTIAL_SUFFIX}"));
    let staged = VaultPaths::new(&partial);
    create_private_dir(staged.root())?;
    create_private_dir(&staged.documents())?;
    copy_regular_files(paths.root(), staged.root(), Some(LOCK_FILE))?;
    copy_regular_files(&paths.documents(), &staged.documents(), None)?;
    sync_dir(&staged.documents())?;
    sync_dir(staged.root())?;
    fs::rename(&partial, &final_path).map_err(io_error("rename"))?;
    sync_dir(&snapshots)?;
    Ok(final_path)
}

/// Copies every regular file directly in `from` into `to` with `copy_private_file`, but the one
/// named `except`; links, folders and anything else are left. A missing `from` holds none.
fn copy_regular_files(from: &Path, to: &Path, except: Option<&str>) -> Result<()> {
    let entries = match fs::read_dir(from) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(io_error("read_dir")(e)),
    };
    for entry in entries {
        let entry = entry.map_err(io_error("read_dir"))?;
        let name = entry.file_name();
        let skipped = except.is_some_and(|except| name == except);
        if skipped || !entry.file_type().map_err(io_error("file_type"))?.is_file() {
            continue;
        }
        copy_private_file(&entry.path(), &to.join(&name))?;
    }
    Ok(())
}

/// Checks the backup at `backup` with `data_key` and returns its header. In order; unless
/// another error is named, a refusal is `BackupInvalid { reason }`:
/// 1. `manifest.json` must be a regular file that reads and passes `Manifest::from_json`
///    (`"manifest"`);
/// 2. `vault.json` must be a regular file (`"missing_file"`) and pass `Header::from_json` (its
///    error is returned unchanged); the manifest's vault id and key generation must be the
///    header's (`"manifest"`);
/// 3. the `hmac` must verify under the backup sub-key of `data_key` and the header's vault id
///    (`"hmac"`);
/// 4. every file the manifest lists is a regular file (`"missing_file"`) of that size
///    (`"size"`) and SHA-256 (`"hash"`); the folder and its `vault/` hold nothing else except
///    `manifest.json`, the folder `vault` and the Finder's `.DS_Store` (`"extra_file"`;
///    `holds_only_listed`);
/// 5. `croesus.db` opens with `db::open` under the database sub-key, and
///    `cipher_integrity_check` and `integrity_check` find nothing (`"database"`);
/// 6. `db::check_identity` passes and every `documents` row has a manifest entry
///    `vault/<vault_file>` with the row's hash (`"identity"`).
///
/// Links are not followed. A file that is there but cannot be read is `io.failed`.
pub(crate) fn verify_with_key(backup: &Path, data_key: &SecretBytes<32>) -> Result<Header> {
    verify_fully(backup, data_key).map(|(_, header, _)| header)
}

/// `verify_with_key`, returning the manifest it checked as well, and the `user_version` of the
/// copy's database (`"database"` if it cannot be read).
fn verify_fully(backup: &Path, data_key: &SecretBytes<32>) -> Result<(Manifest, Header, i64)> {
    let (manifest, header) = read_manifest_and_header(backup)?;
    manifest
        .mac(data_key, &header.vault_id)
        .verify_slice(&manifest.hmac)
        .map_err(|_| invalid("hmac"))?;
    check_files(backup, &manifest)?;
    let conn = open_database_copy(backup, &header, data_key).map_err(|_| invalid("database"))?;
    check_rows(&conn, &header, &manifest).map_err(|_| invalid("identity"))?;
    let user_version = db::user_version(&conn).map_err(|_| invalid("database"))?;
    drop(conn.close());
    Ok((manifest, header, user_version))
}

/// Step 1 of `verify_with_key`: `manifest.json` is a regular file that reads and passes
/// `Manifest::from_json` (`"manifest"`).
fn read_manifest(backup: &Path) -> Result<Manifest> {
    let manifest_path = backup.join(MANIFEST_FILE);
    if !is_regular_file(&manifest_path).unwrap_or(false) {
        return Err(invalid("manifest"));
    }
    let bytes = fs::read(&manifest_path).map_err(|_| invalid("manifest"))?;
    Manifest::from_json(&bytes)
}

/// Steps 1 and 2 of `verify_with_key`.
fn read_manifest_and_header(backup: &Path) -> Result<(Manifest, Header)> {
    let manifest = read_manifest(backup)?;

    let header_path = backup.join(HEADER_FILE);
    if !is_regular_file(&header_path).unwrap_or(false) {
        return Err(invalid("missing_file"));
    }
    let bytes = fs::read(&header_path).map_err(io_error("read_header"))?;
    let header = Header::from_json(&bytes)?;
    if manifest.vault_id != header.vault_id || manifest.key_generation != header.key_generation {
        return Err(invalid("manifest"));
    }
    Ok((manifest, header))
}

/// Step 4 of `verify_with_key`.
fn check_files(backup: &Path, manifest: &Manifest) -> Result<()> {
    for entry in &manifest.files {
        let path = backup.join(&entry.path);
        let size = match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => meta.len(),
            _ => return Err(invalid("missing_file")),
        };
        // Checked before the file is read, so that a file of another size is not hashed. A
        // file that changes after this check is found by its hash.
        if size != entry.size {
            return Err(invalid("size"));
        }
        let (_, sha256) = hash_file(&path)?;
        if sha256 != entry.sha256 {
            return Err(invalid("hash"));
        }
    }
    holds_only_listed(backup, manifest)
}

/// The folder `backup` and its `vault/` hold nothing but `manifest.json`, the folder `vault`,
/// regular files the manifest lists, and in each folder the regular file `.DS_Store` the Mac's
/// Finder leaves in a folder it has shown (`swap::FINDER_FILE`; `"extra_file"`). That file was
/// added by the stage 1 security review (finding F27): a backup the owner had looked at in the
/// Finder could be neither restored nor deleted. `restore` never copies it (only listed files
/// are), and `delete` removes it with the rest. Links are not followed.
fn holds_only_listed(backup: &Path, manifest: &Manifest) -> Result<()> {
    for entry in fs::read_dir(backup).map_err(io_error("read_dir"))? {
        let entry = entry.map_err(io_error("read_dir"))?;
        let kind = entry.file_type().map_err(io_error("file_type"))?;
        let name = entry.file_name();
        match name.to_str() {
            Some(MANIFEST_FILE | swap::FINDER_FILE) if kind.is_file() => {}
            Some(DOCUMENTS_FOLDER) if kind.is_dir() => {
                for inner in fs::read_dir(entry.path()).map_err(io_error("read_dir"))? {
                    let inner = inner.map_err(io_error("read_dir"))?;
                    let listed = inner.file_type().map_err(io_error("file_type"))?.is_file()
                        && inner.file_name().to_str().is_some_and(|inner_name| {
                            inner_name == swap::FINDER_FILE
                                || manifest
                                    .entry(&format!("{DOCUMENTS_FOLDER}/{inner_name}"))
                                    .is_some()
                        });
                    if !listed {
                        return Err(invalid("extra_file"));
                    }
                }
            }
            Some(other) if kind.is_file() && manifest.entry(other).is_some() => {}
            _ => return Err(invalid("extra_file")),
        }
    }
    Ok(())
}

/// Step 5 of `verify_with_key`: the copy's database, open and checked. Every failure is
/// mapped to `"database"` by the caller.
fn open_database_copy(
    backup: &Path,
    header: &Header,
    data_key: &SecretBytes<32>,
) -> Result<rusqlite::Connection> {
    let conn = db::open(
        &VaultPaths::new(backup).database(),
        &subkey(data_key, &header.vault_id, Purpose::Database),
    )?;
    if !db::pragma_rows(&conn, "cipher_integrity_check")?.is_empty()
        || db::pragma_rows(&conn, "integrity_check")?
            != [rusqlite::types::Value::Text("ok".to_string())]
    {
        return Err(Error::Database {
            code: db::INTEGRITY,
        });
    }
    Ok(conn)
}

/// Step 6 of `verify_with_key`. Every failure is mapped to `"identity"` by the caller.
fn check_rows(conn: &rusqlite::Connection, header: &Header, manifest: &Manifest) -> Result<()> {
    db::check_identity(conn, &header.vault_id, header.key_generation)?;
    let mut statement = conn
        .prepare("SELECT vault_file, cipher_sha256 FROM documents")
        .map_err(db::map_sqlite)?;
    let rows = statement
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(db::map_sqlite)?;
    for row in rows {
        let (file, sha256) = row.map_err(db::map_sqlite)?;
        let fits = manifest
            .entry(&format!("{DOCUMENTS_FOLDER}/{file}"))
            .is_some_and(|entry| to_hex(&entry.sha256) == sha256);
        if !fits {
            return Err(invalid("identity"));
        }
    }
    Ok(())
}

/// The file names the `documents` table holds, in id order. A name not of the form
/// `DocumentStore::put` gives is `DocumentCorrupt`, so a row cannot make a backup read or
/// write outside `vault/`.
fn document_files(conn: &rusqlite::Connection) -> Result<Vec<String>> {
    let mut statement = conn
        .prepare("SELECT vault_file FROM documents ORDER BY id")
        .map_err(db::map_sqlite)?;
    let names = statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(db::map_sqlite)?
        .collect::<rusqlite::Result<Vec<String>>>()
        .map_err(db::map_sqlite)?;
    if !names.iter().all(|name| is_document_file_name(name)) {
        return Err(Error::DocumentCorrupt);
    }
    Ok(names)
}

/// A `path` that is the root of the vault at `paths`, or lies inside it or inside
/// `<root>.rotating`, `<root>.old` or `<root>.trash`, is
/// `BackupInvalid { reason: "inside_vault" }`: a rotation or a restore discards those folders
/// whole, and the repair of a swap moves or deletes them. Each path is compared as `resolved`
/// gives it, so a link or a `..` does not hide where `path` leads.
fn refuse_inside_vault(paths: &VaultPaths, path: &Path) -> Result<()> {
    let target = resolved(path)?;
    for folder in [
        paths.root().to_path_buf(),
        paths.sibling(swap::NEW),
        paths.sibling(swap::OLD),
        paths.sibling(swap::TRASH),
    ] {
        if target.starts_with(resolved(&folder)?) {
            return Err(invalid("inside_vault"));
        }
    }
    Ok(())
}

/// `path` as the file system leads to it: its longest ancestor that exists, with every link and
/// `..` resolved (`fs::canonicalize`; an empty ancestor is the current folder), then the rest of
/// `path`, which does not exist yet. A rest that holds anything but plain names (a `..` after a
/// folder that does not exist yet) is `BackupInvalid { reason: "path" }`: where it leads
/// depends on folders not yet made, so it cannot be checked.
fn resolved(path: &Path) -> Result<PathBuf> {
    for ancestor in path.ancestors() {
        let existing = if ancestor.as_os_str().is_empty() {
            Path::new(".")
        } else {
            ancestor
        };
        let base = match fs::canonicalize(existing) {
            Ok(base) => base,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                continue;
            }
            Err(e) => return Err(io_error("canonicalize")(e)),
        };
        let Ok(rest) = path.strip_prefix(ancestor) else {
            continue;
        };
        if !rest.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(invalid("path"));
        }
        return Ok(base.join(rest));
    }
    Err(invalid("path"))
}

/// Deletes every folder in `destination` named `Croesus-backup-*.partial` or
/// `Croesus-copy-*.partial` (a link of that name is left alone), then flushes `destination` if
/// it deleted any.
fn remove_partial_folders(destination: &Path) -> Result<()> {
    let mut removed = false;
    for entry in fs::read_dir(destination).map_err(io_error("read_dir"))? {
        let entry = entry.map_err(io_error("read_dir"))?;
        let name = entry.file_name();
        let partial = name.to_str().is_some_and(|name| {
            (name.starts_with(FOLDER_PREFIX) || name.starts_with(COPY_PREFIX))
                && name.ends_with(PARTIAL_SUFFIX)
        });
        if partial && entry.file_type().map_err(io_error("file_type"))?.is_dir() {
            fs::remove_dir_all(entry.path()).map_err(io_error("remove_dir"))?;
            removed = true;
        }
    }
    if removed {
        sync_dir(destination)?;
    }
    Ok(())
}

/// The manifest entry for the file just written at `file`, read back from disk.
fn read_back(path: String, file: &Path) -> Result<ManifestEntry> {
    let (size, sha256) = hash_file(file)?;
    Ok(ManifestEntry { path, size, sha256 })
}

/// The size and SHA-256 of the file at `path`, read in pieces.
fn hash_file(path: &Path) -> Result<(u64, [u8; 32])> {
    let mut file = File::open(path).map_err(io_error("open"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut size: u64 = 0;
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                hasher.update(&buffer[..n]);
                size = size.saturating_add(n as u64);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io_error("read")(e)),
        }
    }
    Ok((size, hasher.finalize().into()))
}

/// Whether a regular file is at `path` (a link is not followed). Nothing there is `false`.
fn is_regular_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.is_file()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io_error("stat")(e)),
    }
}

/// A path the manifest may list: `croesus.db`, `vault.json`, or `vault/` and a name
/// `DocumentStore::put` gives.
fn is_listable_path(path: &str) -> bool {
    path == DATABASE_FILE
        || path == HEADER_FILE
        || path
            .strip_prefix(DOCUMENTS_FOLDER)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(is_document_file_name)
}

/// `now` in UTC to the whole second, as the manifest writes it. A time with no RFC 3339 form
/// is `io.failed op=time kind=InvalidInput` (`settings::time_text`).
fn whole_second(now: OffsetDateTime) -> Result<OffsetDateTime> {
    parse_time(&time_text(now)?).ok_or(Error::Io {
        op: "time",
        kind: io::ErrorKind::InvalidInput,
    })
}

/// A time written exactly as this program writes it, `YYYY-MM-DDTHH:MM:SSZ`.
fn parse_time(text: &str) -> Option<OffsetDateTime> {
    let time = OffsetDateTime::parse(text, &Rfc3339).ok()?;
    (time_text(time).ok().as_deref() == Some(text)).then_some(time)
}

/// The manifest's time as text. `from_json` and `write` admit only times that have this form.
fn manifest_time_text(time: OffsetDateTime) -> String {
    time_text(time).expect("a manifest's time has an RFC 3339 form: from_json and write check it")
}

/// Exactly `N` bytes written as lower-case hex.
fn hex_array<const N: usize>(text: &str) -> Option<[u8; N]> {
    from_hex(text).and_then(|bytes| <[u8; N]>::try_from(bytes).ok())
}

fn invalid(reason: &'static str) -> Error {
    Error::BackupInvalid { reason }
}

fn io_error(op: &'static str) -> impl FnOnce(io::Error) -> Error {
    move |e| Error::Io { op, kind: e.kind() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use hmac::{Hmac, KeyInit, Mac};
    use sha2::Sha256;
    use time::SignedDuration;

    use crate::error::Error;
    use crate::settings;
    use crate::vault::secret::{SecretBytes, to_hex};
    use crate::vault::testkit::*;
    use crate::vault::wrap::{Purpose, subkey};
    // Named one by one: `crate::vault::*` would bring in the vault's own `create`.
    use crate::vault::{
        KdfParams, Passphrase, VaultId, VaultKind, VaultSession, create_at, recover_at,
        test_recovery_key, unlock_at, unlock_with,
    };

    /// The helpers of task 1.5a (db.rs), for the tests of task 1.8b.
    fn user_version(c: &rusqlite::Connection) -> i64 {
        c.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }
    fn table_exists(c: &rusqlite::Connection, name: &str) -> bool {
        c.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    /// The manifest of the plan's example (task 1.8a), as its file holds it: the known answer
    /// for K.
    const K_MANIFEST: &str = r#"{
  "format": 1,
  "vault_id": "000102030405060708090a0b0c0d0e0f",
  "key_generation": 1,
  "created_at": "2026-12-01T00:00:00Z",
  "files": [
    {
      "path": "croesus.db",
      "size": 8192,
      "sha256": "c0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedf"
    },
    {
      "path": "vault.json",
      "size": 1361,
      "sha256": "e0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff"
    }
  ],
  "hmac": "a4c73898fd2a5ddaf64cffe010f0f260183662c2303df6541963f6db34abd7bf"
}
"#;

    /// `s` of the test conventions in a new temporary folder, with the settings row
    /// ("note", "CANARY-7QX2M9KA") and two documents.
    fn marked_vault() -> (tempfile::TempDir, VaultSession) {
        let tmp = tempfile::tempdir().unwrap();
        let (s, _rk) = new_vault(&tmp.path().join("vault"));
        settings::set(s.conn(), "note", "CANARY-7QX2M9KA").unwrap();
        {
            let d = s.documents();
            d.put(b"CANARY-R6N1YD4H invented receipt one", t0())
                .unwrap();
            d.put(b"CANARY-R6N1YD4H invented receipt two", t0())
                .unwrap();
        }
        (tmp, s)
    }

    /// The names of the entries in `dir`, sorted.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Every file under `dir`, at any depth.
    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.extend(files_under(&path));
            } else {
                files.push(path);
            }
        }
        files
    }

    /// A copy of the folder `from` and everything in it, at `to`.
    fn copy_tree(from: &Path, to: &Path) {
        std::fs::create_dir(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), &target).unwrap();
            }
        }
    }

    /// Flips one bit of the byte in the middle of the file at `path`.
    fn flip_a_byte(path: &Path) {
        let mut bytes = std::fs::read(path).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0x01;
        std::fs::write(path, &bytes).unwrap();
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    /// 32 lower-case hex digits, then ".age".
    fn is_document_name(name: &str) -> bool {
        name.strip_suffix(".age").is_some_and(|stem| {
            stem.len() == 32
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    }

    #[test]
    fn manifest_known_answer() {
        let m = Manifest::from_json(K_MANIFEST.as_bytes()).unwrap();
        assert_eq!(m.to_json(), K_MANIFEST.as_bytes());
        assert_eq!(manifest_canonical_bytes(&m).len(), 218);
        let key = subkey(
            &SecretBytes::from_array(seq(0x40)),
            &VaultId(seq(0x00)),
            Purpose::Backup,
        );
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key.expose()).unwrap();
        mac.update(&manifest_canonical_bytes(&m));
        assert_eq!(
            to_hex(&mac.finalize().into_bytes()),
            "a4c73898fd2a5ddaf64cffe010f0f260183662c2303df6541963f6db34abd7bf"
        );
    }

    #[test]
    fn backup_folder_has_the_exact_layout() {
        let (_tmp, s) = marked_vault();
        let dest = tempfile::tempdir().unwrap();
        let info = create(&s, dest.path(), t0()).unwrap();
        assert_eq!(
            info.path,
            dest.path().join("Croesus-backup-20261201T000000Z")
        );
        assert_eq!((info.files, info.key_generation), (4, 1));
        assert_eq!(info.created_at, t0());
        assert_eq!(
            names_in(&info.path),
            ["croesus.db", "manifest.json", "vault", "vault.json"]
        );
        let documents = names_in(&info.path.join("vault"));
        assert_eq!(documents.len(), 2);
        assert!(documents.iter().all(|name| is_document_name(name)));
        assert_eq!(documents, names_in(&s.paths().documents()));
        assert_eq!(settings::last_backup_at(s.conn()).unwrap(), Some(t0()));
        assert_private(&info.path);
        verify(&s, &info.path).unwrap();
    }

    #[test]
    fn backup_holds_no_marker_and_no_plain_database() {
        let (_tmp, s) = marked_vault();
        let dest = tempfile::tempdir().unwrap();
        let info = create(&s, dest.path(), t0()).unwrap();
        let files = files_under(&info.path);
        assert_eq!(files.len(), 5);
        for file in files {
            let bytes = std::fs::read(&file).unwrap();
            assert!(!contains(&bytes, b"CANARY"), "{}", file.display());
            assert!(!contains(&bytes, b"SQLite format 3"), "{}", file.display());
        }
    }

    #[test]
    fn damaged_backup_is_refused() {
        let (_tmp, s) = marked_vault();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let other_tmp = tempfile::tempdir().unwrap();
        let (other, _rk) = new_vault(&other_tmp.path().join("vault"));
        let copies = tempfile::tempdir().unwrap();
        let first_document =
            |copy: &Path| copy.join("vault").join(&names_in(&copy.join("vault"))[0]);
        for (i, (damage, reason)) in [
            ("flip a byte in croesus.db", "hash"),
            ("flip a byte in a document", "hash"),
            ("delete a document", "missing_file"),
            ("add vault/extra.age", "extra_file"),
            ("change a size in manifest.json", "hmac"),
            ("replace vault.json with another vault's", "manifest"),
            ("delete vault.json", "missing_file"),
        ]
        .into_iter()
        .enumerate()
        {
            let copy = copies.path().join(format!("copy-{i}"));
            copy_tree(&backup, &copy);
            verify(&s, &copy).unwrap();
            match damage {
                "flip a byte in croesus.db" => flip_a_byte(&copy.join("croesus.db")),
                "flip a byte in a document" => flip_a_byte(&first_document(&copy)),
                "delete a document" => std::fs::remove_file(first_document(&copy)).unwrap(),
                "add vault/extra.age" => {
                    std::fs::write(copy.join("vault/extra.age"), b"invented extra file").unwrap()
                }
                "change a size in manifest.json" => {
                    let path = copy.join("manifest.json");
                    let mut m: serde_json::Value =
                        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                    let size = m["files"][0]["size"].as_u64().unwrap();
                    m["files"][0]["size"] = (size + 1).into();
                    std::fs::write(&path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
                }
                "replace vault.json with another vault's" => {
                    std::fs::copy(other.paths().header(), copy.join("vault.json")).unwrap();
                }
                "delete vault.json" => std::fs::remove_file(copy.join("vault.json")).unwrap(),
                _ => unreachable!(),
            }
            let result = verify(&s, &copy);
            assert!(
                matches!(result, Err(Error::BackupInvalid { reason: r }) if r == reason),
                "{damage}: {result:?}"
            );
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn interrupted_backup_leaves_no_final_folder() {
        use crate::vault::fault;
        let (_tmp, s) = marked_vault();
        for point in [
            "backup.database_copied",
            "backup.documents_copied",
            "backup.manifest_written",
        ] {
            let dest = tempfile::tempdir().unwrap();
            fault::arm(point);
            let result = create(&s, dest.path(), t0());
            assert!(
                matches!(result, Err(Error::InjectedFault { point: p }) if p == point),
                "{point}: {result:?}"
            );
            assert!(list(dest.path()).unwrap().is_empty());
            assert_eq!(
                names_in(dest.path()),
                ["Croesus-backup-20261201T000000Z.partial"]
            );
            // A second later, so that the folder left behind has another name than the new one.
            let info = create(&s, dest.path(), t0() + SignedDuration::seconds(1)).unwrap();
            assert_eq!(names_in(dest.path()), ["Croesus-backup-20261201T000001Z"]);
            verify(&s, &info.path).unwrap();
        }
    }

    #[test]
    fn describe_reads_without_unlocking() {
        let tmp = tempfile::tempdir().unwrap();
        let (s, _rk) = new_vault(&tmp.path().join("vault"));
        let dest = tempfile::tempdir().unwrap();
        let info = create(&s, dest.path(), t0()).unwrap();
        let d = describe_backup(&info.path).unwrap();
        assert_eq!(
            (
                d.vault_id,
                d.kind,
                d.key_generation,
                d.backup_created_at,
                d.passphrase_set_at
            ),
            (s.vault_id(), VaultKind::Invented, 1, t0(), t0())
        );
        assert_eq!(d.path, info.path);
    }

    #[test]
    fn second_backup_in_the_same_second_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let (s, _rk) = new_vault(&tmp.path().join("vault"));
        let dest = tempfile::tempdir().unwrap();
        create(&s, dest.path(), t0()).unwrap();
        assert!(matches!(
            create(&s, dest.path(), t0()),
            Err(Error::BackupExists)
        ));
        assert!(matches!(
            create(&s, dest.path(), t0() + SignedDuration::milliseconds(500)),
            Err(Error::BackupExists)
        ));
    }

    #[test]
    fn backup_due_after_24_hours() {
        assert!(backup_due(t0(), None));
        assert!(!backup_due(
            t0() + SignedDuration::seconds(86_399),
            Some(t0())
        ));
        assert!(backup_due(
            t0() + SignedDuration::seconds(86_400),
            Some(t0())
        ));
    }

    // Added by the stage 1 security review (finding F36): a last backup written while the clock
    // was ahead made no backup due until 24 hours after that future time.
    #[test]
    fn a_last_backup_dated_in_the_future_is_due() {
        for ahead in [
            SignedDuration::seconds(1),
            SignedDuration::hours(25),
            SignedDuration::days(365),
        ] {
            assert!(backup_due(t0(), Some(t0() + ahead)), "{ahead:?}");
        }
    }

    // Not in the plan's list: pins `list`. Oldest first; a folder still being written, a
    // folder of another name and one that cannot be described are left out; a missing
    // destination holds none.
    #[test]
    fn list_gives_describable_backups_oldest_first() {
        let tmp = tempfile::tempdir().unwrap();
        let (s, _rk) = new_vault(&tmp.path().join("vault"));
        let dest = tempfile::tempdir().unwrap();
        let later = create(&s, dest.path(), t0() + SignedDuration::hours(1)).unwrap();
        let earlier = create(&s, dest.path(), t0()).unwrap();
        for name in [
            "Croesus-backup-20261202T000000Z.partial",
            "Croesus-backup-broken",
            "photos",
        ] {
            std::fs::create_dir(dest.path().join(name)).unwrap();
        }
        let found = list(dest.path()).unwrap();
        assert_eq!(
            found
                .iter()
                .map(|b| (b.path.clone(), b.backup_created_at, b.passphrase_set_at))
                .collect::<Vec<_>>(),
            [
                (earlier.path, t0(), t0()),
                (later.path, t0() + SignedDuration::hours(1), t0())
            ]
        );
        assert!(list(&dest.path().join("absent")).unwrap().is_empty());
    }

    /// Rewrites the manifest of `backup` from the files now in it (an entry whose file is gone
    /// is dropped) and signs it with the data key of `s`: damage made by someone who holds the
    /// key, so that only the checks inside the backup can find it.
    fn re_sign(s: &VaultSession, backup: &Path) {
        let path = backup.join("manifest.json");
        let mut m = Manifest::from_json(&std::fs::read(&path).unwrap()).unwrap();
        m.files.retain(|entry| backup.join(&entry.path).exists());
        for entry in &mut m.files {
            (entry.size, entry.sha256) = hash_file(&backup.join(&entry.path)).unwrap();
        }
        m.hmac = m
            .mac(s.data_key(), &m.vault_id)
            .finalize()
            .into_bytes()
            .into();
        std::fs::write(&path, m.to_json()).unwrap();
    }

    // Not in the plan's list: pins steps 3, 5 and 6 of `verify_with_key` with damage that the
    // file list cannot show, and a backup of another vault.
    #[test]
    fn the_inside_of_a_backup_is_checked_too() {
        let (_tmp, s) = marked_vault();
        // The last pages of the copy then belong to a table that neither `db::open` nor step 6
        // reads, so that only the page checks of step 5 can find a damaged one (as in
        // documents::tests::verify_finds_a_damaged_page).
        s.conn()
            .execute_batch(
                "CREATE TABLE filler (x BLOB); INSERT INTO filler VALUES (zeroblob(20000));",
            )
            .unwrap();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let copies = tempfile::tempdir().unwrap();

        let copy = copies.path().join("database");
        copy_tree(&backup, &copy);
        let mut bytes = std::fs::read(copy.join("croesus.db")).unwrap();
        let in_last_page = bytes.len() - 4096 + 100;
        bytes[in_last_page] ^= 0x01;
        std::fs::write(copy.join("croesus.db"), &bytes).unwrap();
        re_sign(&s, &copy);
        assert!(matches!(
            verify(&s, &copy),
            Err(Error::BackupInvalid { reason: "database" })
        ));

        let copy = copies.path().join("identity");
        copy_tree(&backup, &copy);
        let first = names_in(&copy.join("vault")).remove(0);
        std::fs::remove_file(copy.join("vault").join(first)).unwrap();
        re_sign(&s, &copy);
        assert!(matches!(
            verify(&s, &copy),
            Err(Error::BackupInvalid { reason: "identity" })
        ));

        let other_tmp = tempfile::tempdir().unwrap();
        let (other, _rk) = new_vault(&other_tmp.path().join("vault"));
        let others = create(&other, dest.path(), t0() + SignedDuration::hours(1))
            .unwrap()
            .path;
        verify(&other, &others).unwrap();
        assert!(matches!(
            verify(&s, &others),
            Err(Error::BackupInvalid { reason: "hmac" })
        ));
    }

    // Not in the plan's list: pins the rest of step 4 of `verify_with_key`. The plan's list adds
    // a file inside `vault/` only, and every change to a file's size also changes its hash.
    #[test]
    fn more_damage_is_named() {
        let (_tmp, s) = marked_vault();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let copies = tempfile::tempdir().unwrap();
        for (i, (damage, reason)) in [
            ("add a file beside the manifest", "extra_file"),
            ("add a folder beside the manifest", "extra_file"),
            ("cut a document short", "size"),
        ]
        .into_iter()
        .enumerate()
        {
            let copy = copies.path().join(format!("copy-{i}"));
            copy_tree(&backup, &copy);
            match damage {
                "add a file beside the manifest" => {
                    std::fs::write(copy.join("notes.txt"), b"invented notes").unwrap()
                }
                "add a folder beside the manifest" => {
                    std::fs::create_dir(copy.join("vault.json.prev")).unwrap()
                }
                "cut a document short" => {
                    let first = copy
                        .join("vault")
                        .join(names_in(&copy.join("vault")).remove(0));
                    let bytes = std::fs::read(&first).unwrap();
                    std::fs::write(&first, &bytes[..bytes.len() - 1]).unwrap();
                }
                _ => unreachable!(),
            }
            let result = verify(&s, &copy);
            assert!(
                matches!(result, Err(Error::BackupInvalid { reason: r }) if r == reason),
                "{damage}: {result:?}"
            );
        }
    }

    // Not in the plan's list: pins step 8 of `write` (a backup that fails its verification is
    // deleted) and step 5 (a document file that is missing). Neither records a backup.
    #[test]
    fn a_damaged_vault_gives_no_backup() {
        let (_tmp, s) = marked_vault();
        let dest = tempfile::tempdir().unwrap();
        let first = s
            .paths()
            .documents()
            .join(names_in(&s.paths().documents()).remove(0));
        let kept = std::fs::read(&first).unwrap();

        flip_a_byte(&first);
        assert!(matches!(
            create(&s, dest.path(), t0()),
            Err(Error::BackupInvalid { reason: "identity" })
        ));
        assert!(names_in(dest.path()).is_empty());

        std::fs::remove_file(&first).unwrap();
        assert!(matches!(
            create(&s, dest.path(), t0()),
            Err(Error::DocumentCorrupt)
        ));
        assert!(list(dest.path()).unwrap().is_empty());
        assert_eq!(settings::last_backup_at(s.conn()).unwrap(), None);

        std::fs::write(&first, &kept).unwrap();
        create(&s, dest.path(), t0()).unwrap();
        assert_eq!(names_in(dest.path()), ["Croesus-backup-20261201T000000Z"]);
    }

    // Added by the review of tasks 1.1b to 1.9 (note 0010): a rotation or a restore discards the
    // vault folder and the folders of a swap whole, with any backup in them, so none is written
    // there. A link does not hide where a destination leads, and a `..` after a folder that does
    // not exist yet, which `create_dir_all` would follow back up, is refused as it is.
    #[test]
    fn no_backup_is_written_inside_the_vault() {
        let (tmp, s) = marked_vault();
        let paths = s.paths().clone();
        let mut refused = vec![
            (paths.root().to_path_buf(), "inside_vault"),
            (paths.root().join("Backups"), "inside_vault"),
            (paths.documents().join("Backups"), "inside_vault"),
            (paths.sibling(".rotating").join("Backups"), "inside_vault"),
            (paths.sibling(".old"), "inside_vault"),
            (paths.sibling(".trash").join("Backups"), "inside_vault"),
            (
                tmp.path()
                    .join("missing")
                    .join("..")
                    .join("vault")
                    .join("Backups"),
                "path",
            ),
        ];
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(paths.root(), tmp.path().join("link")).unwrap();
            refused.push((tmp.path().join("link").join("Backups"), "inside_vault"));
        }
        let before = contents_under(paths.root());
        let beside = names_in(tmp.path());
        for (destination, reason) in &refused {
            let result = create(&s, destination, t0());
            assert!(
                matches!(result, Err(Error::BackupInvalid { reason: r }) if r == *reason),
                "{}: {result:?}",
                destination.display()
            );
        }
        assert_eq!(contents_under(paths.root()), before);
        assert_eq!(
            names_in(paths.root()),
            ["croesus.db", "vault", "vault.json", "vault.lock"]
        );
        assert_eq!(names_in(tmp.path()), beside);
        assert_eq!(settings::last_backup_at(s.conn()).unwrap(), None);

        // Beside the vault, and in its folder of safety copies, a backup is written.
        create(&s, &tmp.path().join("Backups"), t0()).unwrap();
        create(&s, &paths.snapshots(), t0()).unwrap();
    }

    // Task 1.8b: restore, delete, and the backup before an upgrade.

    /// Two invented documents.
    const ONE: &[u8] = b"CANARY-R6N1YD4H invented receipt one";
    const TWO: &[u8] = b"CANARY-B9F2XJ7C invented receipt two";

    /// `paths` of the test conventions: a root that does not exist yet, inside a new temporary
    /// folder that holds nothing else.
    fn fresh() -> (tempfile::TempDir, VaultPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = VaultPaths::new(tmp.path().join("vault"));
        (tmp, paths)
    }

    /// The settings row `key` of the session's vault.
    fn setting(s: &VaultSession, key: &str) -> Option<String> {
        settings::get(s.conn(), key).unwrap()
    }

    /// Every file under `dir`, at any depth, with its bytes.
    fn contents_under(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        files_under(dir)
            .into_iter()
            .map(|file| {
                let bytes = std::fs::read(&file).unwrap();
                (file, bytes)
            })
            .collect()
    }

    /// The folders beside the root, in the folder that holds it.
    fn folders_beside(paths: &VaultPaths) -> Vec<String> {
        let parent = paths.root().parent().unwrap();
        names_in(parent)
            .into_iter()
            .filter(|name| parent.join(name).is_dir() && parent.join(name) != paths.root())
            .collect()
    }

    #[test]
    fn restore_into_an_empty_folder_reproduces_the_vault() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        settings::set(s.conn(), "note", "CANARY-7QX2M9KA").unwrap();
        let ids = [ONE, TWO].map(|content| s.documents().put(content, t0()).unwrap());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let (_other_tmp, other) = fresh();
        let report = restore(
            &backup,
            &other,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0(),
        )
        .unwrap();
        assert_eq!(report.previous, Previous::None);
        assert_eq!(
            (
                report.vault_id,
                report.key_generation,
                report.backup_created_at
            ),
            (s.vault_id(), 1, t0())
        );
        assert!(!report.needs_recover);
        assert_private(other.root());
        let r = unlock_at(&other, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(r.vault_id(), s.vault_id());
        assert_eq!(setting(&r, "note").as_deref(), Some("CANARY-7QX2M9KA"));
        for (id, content) in ids.into_iter().zip([ONE, TWO]) {
            assert_eq!(r.documents().get(id).unwrap().as_slice(), content);
        }
        r.verify().unwrap();
    }

    #[test]
    fn restore_refuses_damaged_backup_and_changes_nothing() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        s.documents().put(ONE, t0()).unwrap();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        flip_a_byte(&backup.join("croesus.db"));
        let before = contents_under(paths.root());
        let result = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        );
        assert!(
            matches!(result, Err(Error::BackupInvalid { reason: "hash" })),
            "{result:?}"
        );
        assert_eq!(contents_under(paths.root()), before);
        assert_eq!(folders_beside(&paths), Vec::<String>::new());
    }

    // Added by the stage 1 security review (finding F31): a backup whose database a newer build
    // has upgraded replaced the working vault, and the restored one then answered
    // `vault.database_too_new` at every unlock.
    #[test]
    fn restore_refuses_a_backup_this_build_cannot_open() {
        let (_tmp, paths) = fresh();
        let (s, rk) = new_vault(paths.root());
        s.conn().execute_batch("PRAGMA user_version = 99").unwrap();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.conn()
            .execute_batch(&format!("PRAGMA user_version = {}", db::MIGRATIONS.len()))
            .unwrap();
        s.lock();
        let before = contents_under(paths.root());
        let passphrase = Passphrase::new(P1);
        for credential in [
            Credential::Passphrase(&passphrase),
            Credential::RecoveryKey(&rk),
        ] {
            let result = restore(&backup, &paths, credential, t0() + SignedDuration::hours(1));
            assert!(matches!(result, Err(Error::DatabaseTooNew)), "{result:?}");
            assert_eq!(contents_under(paths.root()), before);
            assert_eq!(folders_beside(&paths), Vec::<String>::new());
        }
        unlock_at(&paths, &passphrase, t0()).unwrap();
    }

    #[test]
    fn restore_with_wrong_passphrase_changes_nothing() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        let before = contents_under(paths.root());
        let result = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P2)),
            t0() + SignedDuration::hours(1),
        );
        assert!(matches!(result, Err(Error::WrongPassphrase)), "{result:?}");
        assert_eq!(contents_under(paths.root()), before);
        assert_eq!(folders_beside(&paths), Vec::<String>::new());
    }

    #[test]
    fn restore_is_refused_while_a_session_is_open() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let result = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        );
        assert!(matches!(result, Err(Error::InUse)), "{result:?}");
        assert_eq!(folders_beside(&paths), Vec::<String>::new());
    }

    #[test]
    fn restore_over_same_passphrase_vault_backs_it_up_first() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        settings::set(s.conn(), "after", "1").unwrap();
        s.lock();
        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        )
        .unwrap();
        let Previous::BackedUp(snap) = report.previous else {
            panic!("{:?}", report.previous)
        };
        assert!(snap.starts_with(paths.snapshots()));
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(setting(&s, "after"), None);
        s.lock();
        restore(
            &snap,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(2),
        )
        .unwrap();
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(setting(&s, "after").as_deref(), Some("1"));
    }

    #[test]
    fn restore_over_other_passphrase_vault_sets_it_aside() {
        let (_tmp, paths) = fresh();
        let (present, _rk) = create_at(
            &paths,
            &Passphrase::new(P2),
            VaultKind::Invented,
            KdfParams::FLOOR,
            t0(),
        )
        .unwrap();
        present.lock();
        let (_other_tmp, other) = fresh();
        let (s, _rk) = new_vault(other.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0(),
        )
        .unwrap();
        assert_eq!(report.vault_id, s.vault_id());
        let Previous::SetAside(kept) = report.previous else {
            panic!("{:?}", report.previous)
        };
        unlock_at(&VaultPaths::new(&kept), &Passphrase::new(P2), t0()).unwrap();
        unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
    }

    // Added by the stage 1 security review (finding F32): a debug build cannot read the kind of
    // a vault whose header does not load, so it may be real; restore set it aside, and unlock
    // and the repair changed files inside it before the load failed.
    #[cfg(debug_assertions)]
    #[test]
    fn a_debug_build_touches_no_vault_whose_header_does_not_load() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        let bytes = std::fs::read(paths.header()).unwrap();
        std::fs::write(paths.header(), &bytes[..50]).unwrap();
        // What a header write cut short leaves, which unlock's repair removes.
        std::fs::write(paths.header_new(), b"left by a header write").unwrap();
        let before = contents_under(paths.root());
        let p1 = Passphrase::new(P1);
        let result = restore(
            &backup,
            &paths,
            Credential::Passphrase(&p1),
            t0() + SignedDuration::hours(1),
        );
        assert!(
            matches!(result, Err(Error::HeaderCorrupt { .. })),
            "{result:?}"
        );
        let unlocked = unlock_at(&paths, &p1, t0()).map(drop);
        assert!(
            matches!(unlocked, Err(Error::HeaderCorrupt { .. })),
            "{unlocked:?}"
        );
        let repaired = crate::vault::repair_interrupted(&paths);
        assert!(
            matches!(repaired, Err(Error::HeaderCorrupt { .. })),
            "{repaired:?}"
        );
        assert_eq!(contents_under(paths.root()), before);
        assert!(!paths.snapshots().exists());
        assert!(!paths.sibling(".rotating").exists());

        // The same vault left in <root>.old by a swap cut short, beside an absent root.
        let old = paths.sibling(".old");
        std::fs::rename(paths.root(), &old).unwrap();
        let before = contents_under(&old);
        let unlocked = unlock_at(&paths, &p1, t0()).map(drop);
        assert!(
            matches!(unlocked, Err(Error::HeaderCorrupt { .. })),
            "{unlocked:?}"
        );
        assert_eq!(contents_under(&old), before);
        assert!(!paths.root().exists());
    }

    // Added by the stage 1 security review (finding F18): a backup of the present vault holds
    // only its database, header and documents, and the folder itself was then deleted whole,
    // with any other file the owner had put in it.
    #[test]
    fn restore_keeps_a_file_that_is_not_the_vaults_own() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        let notes = b"CANARY-N8F3QW2T invented notes";
        std::fs::write(paths.root().join("notes.txt"), notes).unwrap();
        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        )
        .unwrap();
        let Previous::SetAside(kept) = report.previous else {
            panic!("{:?}", report.previous)
        };
        assert_eq!(
            names_in(&paths.snapshots()),
            ["Croesus-replaced-20261201T010000Z"]
        );
        assert_eq!(std::fs::read(kept.join("notes.txt")).unwrap(), notes);
        unlock_at(&VaultPaths::new(&kept), &Passphrase::new(P1), t0()).unwrap();
        unlock_at(&paths, &Passphrase::new(P1), t0())
            .unwrap()
            .verify()
            .unwrap();
        assert!(!paths.root().join("notes.txt").exists());
    }

    #[test]
    fn restore_over_a_damaged_vault_sets_it_aside() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        let bytes = std::fs::read(paths.database()).unwrap();
        std::fs::write(paths.database(), &bytes[..100]).unwrap();
        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        )
        .unwrap();
        let Previous::SetAside(kept) = report.previous else {
            panic!("{:?}", report.previous)
        };
        assert_eq!(
            kept,
            paths.snapshots().join("Croesus-replaced-20261201T010000Z")
        );
        assert_eq!(
            std::fs::metadata(kept.join("croesus.db")).unwrap().len(),
            100
        );
        unlock_at(&paths, &Passphrase::new(P1), t0())
            .unwrap()
            .verify()
            .unwrap();

        // A second case: the database is whole and one document file is missing, so the
        // backup of the present state fails after it has begun its folder.
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        for content in [ONE, TWO] {
            s.documents().put(content, t0()).unwrap();
        }
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        let first = names_in(&paths.documents()).remove(0);
        std::fs::remove_file(paths.documents().join(first)).unwrap();
        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        )
        .unwrap();
        let Previous::SetAside(kept) = report.previous else {
            panic!("{:?}", report.previous)
        };
        assert_eq!(
            kept,
            paths.snapshots().join("Croesus-replaced-20261201T010000Z")
        );
        assert_eq!(
            names_in(&paths.snapshots()),
            ["Croesus-replaced-20261201T010000Z"]
        );
        unlock_at(&paths, &Passphrase::new(P1), t0())
            .unwrap()
            .verify()
            .unwrap();
    }

    /// A vault at `paths` (passphrase P1) holding a 20,000-byte blob with no zero byte, a
    /// backup of it in a new folder made at `t0()`, and the vault locked with one bit flipped in
    /// its last page, which the blob uses. SQLCipher reads a page whose check fails as zeros, with
    /// no error, and refuses writes on that connection afterwards.
    fn vault_with_a_damaged_page(paths: &VaultPaths) -> (tempfile::TempDir, PathBuf) {
        let (s, _rk) = new_vault(paths.root());
        let blob: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8 + 1).collect();
        s.conn()
            .execute_batch("CREATE TABLE filler(b BLOB)")
            .unwrap();
        s.conn()
            .execute("INSERT INTO filler (b) VALUES (?1)", [&blob])
            .unwrap();
        let free: i64 = s
            .conn()
            .query_row("PRAGMA freelist_count", [], |r| r.get(0))
            .unwrap();
        assert_eq!(free, 0, "every page is in use");
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        let mut bytes = std::fs::read(paths.database()).unwrap();
        let at = bytes.len() - 4096 + 100;
        bytes[at] ^= 0x01;
        std::fs::write(paths.database(), &bytes).unwrap();
        (dest, backup)
    }

    // Added by the stage 1 security review (finding F14): the copy was checked, the source never,
    // so a damaged page became zeros in a backup that verified, and a restore over the damaged
    // vault backed that copy up and deleted the original.
    #[test]
    fn a_damaged_database_page_is_never_copied_into_a_backup() {
        let (_tmp, paths) = fresh();
        let (_dest, backup) = vault_with_a_damaged_page(&paths);
        let damaged = std::fs::read(paths.database()).unwrap();

        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        let later = tempfile::tempdir().unwrap();
        let to = later.path().join("backups");
        let result = create(&s, &to, t0() + SignedDuration::hours(1));
        assert!(
            matches!(result, Err(Error::BackupInvalid { reason: "database" })),
            "{result:?}"
        );
        assert!(!to.exists(), "nothing is written for a damaged vault");
        assert!(!paths.snapshots().exists());
        s.lock();

        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        )
        .unwrap();
        let Previous::SetAside(kept) = report.previous else {
            panic!("{:?}", report.previous)
        };
        assert_eq!(std::fs::read(kept.join("croesus.db")).unwrap(), damaged);
        unlock_at(&paths, &Passphrase::new(P1), t0())
            .unwrap()
            .verify()
            .unwrap();
    }

    #[test]
    fn restore_with_a_recovery_key_then_recover() {
        let (_tmp, paths) = fresh();
        let (s, rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        let report = restore(
            &backup,
            &paths,
            Credential::RecoveryKey(&rk),
            t0() + SignedDuration::hours(1),
        )
        .unwrap();
        // The recovery key opens the present vault too, so its state was backed up.
        let Previous::BackedUp(snapshot) = report.previous else {
            panic!("{:?}", report.previous)
        };
        // Added by the review of tasks 1.1b to 1.9 (note 0010): the report says the recovery key
        // was used, so that the caller goes on to `recover`, which makes the owner choose a new
        // passphrase and take a new recovery key (design 9.2); the key typed then opens nothing
        // in the vault folder.
        assert!(report.needs_recover);
        let (s, rk2) = recover_at(
            &paths,
            &rk,
            &Passphrase::new(P2),
            t0() + SignedDuration::hours(1),
        )
        .unwrap();
        s.lock();
        assert!(matches!(
            test_recovery_key(&paths, &rk),
            Err(Error::WrongRecoveryKey)
        ));
        test_recovery_key(&paths, &rk2).unwrap();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::WrongPassphrase)
        ));
        // Changed by the stage 1 security review (findings F1 and F35): the snapshot of the state
        // before, and the backup restored, still open with the key typed, which
        // `RECOVERY_WARNING` tells the owner.
        for copy in [&snapshot, &backup] {
            test_recovery_key(&VaultPaths::new(copy), &rk).unwrap();
        }
        assert!(
            crate::vault::RECOVERY_WARNING.contains("the recovery key you just used"),
            "{}",
            crate::vault::RECOVERY_WARNING
        );
    }

    // Added by the review of tasks 1.1b to 1.9 (note 0010): a backup put inside the vault folder
    // by hand would go with the old folder once the present state was backed up, and one inside
    // a folder of a swap would be moved or deleted by the repair, so restore refuses it before
    // anything is touched.
    #[test]
    fn restore_refuses_a_backup_inside_the_vault() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        for folder in [paths.root().join("Backups"), paths.sibling(".rotating")] {
            let inside = folder.join(backup.file_name().unwrap());
            std::fs::create_dir_all(&folder).unwrap();
            copy_tree(&backup, &inside);
            let before = contents_under(paths.root());
            let result = restore(
                &inside,
                &paths,
                Credential::Passphrase(&Passphrase::new(P1)),
                t0() + SignedDuration::hours(1),
            );
            assert!(
                matches!(
                    result,
                    Err(Error::BackupInvalid {
                        reason: "inside_vault"
                    })
                ),
                "{}: {result:?}",
                folder.display()
            );
            assert_eq!(contents_under(paths.root()), before);
            assert!(inside.join("manifest.json").is_file());
            assert!(!paths.snapshots().exists());
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn restore_interrupted_at_each_point_leaves_old_or_new() {
        use crate::vault::fault;
        for (point, state) in [
            ("restore.staged_built", "old"),
            ("swap.marker_written", "old"),
            ("swap.old_renamed", "old"),
            ("swap.new_renamed", "old"),
            ("swap.committed", "new"),
        ] {
            let (_tmp, paths) = fresh();
            let (s, _rk) = new_vault(paths.root());
            settings::set(s.conn(), "state", "new").unwrap();
            let dest = tempfile::tempdir().unwrap();
            let backup = create(&s, dest.path(), t0()).unwrap().path;
            settings::set(s.conn(), "state", "old").unwrap();
            s.lock();
            fault::arm(point);
            let result = restore(
                &backup,
                &paths,
                Credential::Passphrase(&Passphrase::new(P1)),
                t0() + SignedDuration::hours(1),
            );
            assert!(
                matches!(result, Err(Error::InjectedFault { point: p }) if p == point),
                "{point}: {result:?}"
            );
            let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
            assert_eq!(setting(&s, "state").as_deref(), Some(state), "{point}");
            s.verify().unwrap();
            for gone in [".rotating", ".old", ".trash"] {
                assert!(!paths.sibling(gone).exists(), "{point}: {gone}");
            }
        }
    }

    #[test]
    fn delete_needs_reauth_and_a_backup_of_this_vault() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let (_other_tmp, other_paths) = fresh();
        let (other, _rk) = new_vault(other_paths.root());
        let other_vaults_backup = create(&other, dest.path(), t0() + SignedDuration::hours(1))
            .unwrap()
            .path;
        let plain_folder_named_photos = dest.path().join("photos");
        std::fs::create_dir(&plain_folder_named_photos).unwrap();
        assert!(matches!(
            delete(&s, &r, &other_vaults_backup, t0()),
            Err(Error::BackupOtherVault)
        ));
        assert!(matches!(
            delete(&s, &r, &plain_folder_named_photos, t0()),
            Err(Error::BackupInvalid { reason: "name" })
        ));
        assert!(matches!(
            delete(&s, &r, &backup, t0() + SignedDuration::seconds(121)),
            Err(Error::ReauthExpired)
        ));
        delete(&s, &r, &backup, t0()).unwrap();
        assert!(!backup.exists());
        // The refusals deleted nothing.
        assert!(other_vaults_backup.is_dir() && plain_folder_named_photos.is_dir());
    }

    #[test]
    fn upgrade_takes_a_backup_first() {
        let (more, n) = (one_more(), db::MIGRATIONS.len() as i64);
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        s.lock();
        unlock_with(&paths, &Passphrase::new(P1), t0(), &more)
            .unwrap()
            .lock();
        let snaps = list(&paths.snapshots()).unwrap();
        assert_eq!(snaps.len(), 1);
        let (_other_tmp, other) = fresh();
        restore(
            &snaps[0].path,
            &other,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0(),
        )
        .unwrap();
        let restored = unlock_at(&other, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(user_version(restored.conn()), n);
        assert!(!table_exists(restored.conn(), "test_upgrade"));
        // Nothing is pending: no second snapshot.
        let s = unlock_with(
            &paths,
            &Passphrase::new(P1),
            t0() + SignedDuration::hours(1),
            &more,
        )
        .unwrap();
        assert_eq!(list(&paths.snapshots()).unwrap().len(), 1);
        assert_eq!(user_version(s.conn()), n + 1);
        assert_eq!(
            s.conn()
                .query_row(
                    "SELECT count(*) FROM log WHERE code = 'database.upgraded'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
    }

    #[test]
    fn upgrade_without_a_backup_is_refused() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        s.lock();
        std::fs::write(paths.snapshots(), b"a plain file").unwrap();
        assert!(matches!(
            unlock_with(&paths, &Passphrase::new(P1), t0(), &one_more()),
            Err(Error::UpgradeNeedsBackup)
        ));
        std::fs::remove_file(paths.snapshots()).unwrap();
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(user_version(s.conn()), db::MIGRATIONS.len() as i64);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn interrupted_upgrade_opens_in_the_old_state() {
        use crate::vault::fault;
        let (more, n) = (one_more(), db::MIGRATIONS.len() as i64);
        for (retry_at, snapshots) in [(t0(), 1), (t0() + SignedDuration::hours(1), 2)] {
            let (_tmp, paths) = fresh();
            let (s, _rk) = new_vault(paths.root());
            settings::set(s.conn(), "state", "old").unwrap();
            s.lock();
            fault::arm("migrate.applied_uncommitted");
            assert!(matches!(
                unlock_with(&paths, &Passphrase::new(P1), t0(), &more),
                Err(Error::InjectedFault { .. })
            ));
            let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
            assert_eq!(user_version(s.conn()), n);
            assert!(!table_exists(s.conn(), "test_upgrade"));
            assert_eq!(setting(&s, "state").as_deref(), Some("old"));
            s.verify().unwrap();
            s.lock();
            assert_eq!(list(&paths.snapshots()).unwrap().len(), 1);
            // In the same second the snapshot already there counts as taken.
            let s = unlock_with(&paths, &Passphrase::new(P1), retry_at, &more).unwrap();
            assert_eq!(user_version(s.conn()), n + 1);
            assert_eq!(list(&paths.snapshots()).unwrap().len(), snapshots);
        }
    }

    // Not in the plan's list: pins step 1 of `restore` (nothing is touched before the swap lock:
    // no lock file is made beside the root) and the refusal of step 2 for a folder that holds
    // something other than a vault.
    #[test]
    fn restore_refusals_before_the_key_touch_nothing() {
        let (_tmp, s) = marked_vault();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let copies = tempfile::tempdir().unwrap();
        let (_other_tmp, other) = fresh();
        let untouched =
            |other: &VaultPaths| !other.root().exists() && !other.sibling(".swap.lock").exists();

        let year_minus_one = time::Date::from_calendar_date(-1, time::Month::January, 1)
            .unwrap()
            .midnight()
            .assume_utc();
        let result = restore(
            &backup,
            &other,
            Credential::Passphrase(&Passphrase::new(P1)),
            year_minus_one,
        );
        assert!(
            matches!(result, Err(Error::Io { op: "time", .. })),
            "{result:?}"
        );
        assert!(untouched(&other));

        let copy = copies.path().join("no-header");
        copy_tree(&backup, &copy);
        std::fs::remove_file(copy.join("vault.json")).unwrap();
        let result = restore(
            &copy,
            &other,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0(),
        );
        assert!(
            matches!(
                result,
                Err(Error::BackupInvalid {
                    reason: "missing_file"
                })
            ),
            "{result:?}"
        );
        assert!(untouched(&other));

        #[cfg(debug_assertions)]
        {
            let copy = copies.path().join("real");
            copy_tree(&backup, &copy);
            let path = copy.join("vault.json");
            let mut j: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            j["kind"] = "real".into();
            std::fs::write(&path, serde_json::to_vec_pretty(&j).unwrap()).unwrap();
            let result = restore(
                &copy,
                &other,
                Credential::Passphrase(&Passphrase::new(P1)),
                t0(),
            );
            assert!(
                matches!(result, Err(Error::RealVaultInDevBuild)),
                "{result:?}"
            );
            assert!(untouched(&other));
        }

        std::fs::create_dir(other.root()).unwrap();
        std::fs::write(other.root().join("notes.txt"), b"invented notes").unwrap();
        let result = restore(
            &backup,
            &other,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0(),
        );
        assert!(matches!(result, Err(Error::FolderNotEmpty)), "{result:?}");
        assert_eq!(names_in(other.root()), ["notes.txt"]);
    }

    // Not in the plan's list: pins step 4 of `restore` where the plan leaves it open, and the
    // header check of step 3. A present vault whose database is missing is set aside as it is
    // (no empty database is made in it), and so is one whose header does not pass its check; a
    // set-aside folder of the same name already there is `BackupExists`, with nothing changed. A
    // backup whose header does not pass its check is refused before its files are read.
    #[test]
    fn restore_keeps_what_it_cannot_back_up_as_it_is() {
        let tmp = tempfile::tempdir().unwrap();
        let (s, _rk) = new_vault(&tmp.path().join("source"));
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let later = t0() + SignedDuration::hours(1);
        let kept_name = "Croesus-replaced-20261201T010000Z";
        // `created_at` is bound into neither wrap, so only the header check finds the change.
        let tamper = |header: &Path| {
            let mut j: serde_json::Value =
                serde_json::from_slice(&std::fs::read(header).unwrap()).unwrap();
            j["created_at"] = "2026-12-01T00:00:01Z".into();
            std::fs::write(header, serde_json::to_vec_pretty(&j).unwrap()).unwrap();
        };

        let copy = tmp.path().join("tampered-backup");
        copy_tree(&backup, &copy);
        tamper(&copy.join("vault.json"));
        let (_other_tmp, other) = fresh();
        let result = restore(
            &copy,
            &other,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0(),
        );
        assert!(matches!(result, Err(Error::HeaderTampered)), "{result:?}");
        assert!(!other.root().exists());

        let (_tmp1, paths) = fresh();
        new_vault(paths.root()).0.lock();
        std::fs::remove_file(paths.database()).unwrap();
        std::fs::create_dir_all(paths.snapshots().join(kept_name)).unwrap();
        let before = contents_under(paths.root());
        let result = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            later,
        );
        assert!(matches!(result, Err(Error::BackupExists)), "{result:?}");
        assert_eq!(contents_under(paths.root()), before);
        assert_eq!(folders_beside(&paths), ["vault.snapshots"]);
        std::fs::remove_dir(paths.snapshots().join(kept_name)).unwrap();
        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            later,
        )
        .unwrap();
        assert_eq!(
            report.previous,
            Previous::SetAside(paths.snapshots().join(kept_name))
        );
        assert!(
            !paths
                .snapshots()
                .join(kept_name)
                .join("croesus.db")
                .exists()
        );

        let (_tmp2, paths) = fresh();
        new_vault(paths.root()).0.lock();
        tamper(&paths.header());
        let report = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            later,
        )
        .unwrap();
        assert_eq!(
            report.previous,
            Previous::SetAside(paths.snapshots().join(kept_name))
        );
        unlock_at(&paths, &Passphrase::new(P1), later)
            .unwrap()
            .verify()
            .unwrap();
    }

    // Not in the plan's list: pins the exception in step 4 of `restore`. An injected fault in the
    // backup of the present state stands for the program stopping there: it is returned, and the
    // vault is not set aside.
    #[cfg(debug_assertions)]
    #[test]
    fn a_fault_while_the_present_state_is_backed_up_is_returned() {
        use crate::vault::fault;
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        s.lock();
        fault::arm("backup.database_copied");
        let result = restore(
            &backup,
            &paths,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0() + SignedDuration::hours(1),
        );
        assert!(
            matches!(
                result,
                Err(Error::InjectedFault {
                    point: "backup.database_copied"
                })
            ),
            "{result:?}"
        );
        assert_eq!(
            names_in(&paths.snapshots()),
            ["Croesus-backup-20261201T010000Z.partial"]
        );
        unlock_at(&paths, &Passphrase::new(P1), t0())
            .unwrap()
            .verify()
            .unwrap();
    }

    // Not in the plan's list: pins the last two checks of `delete` (a folder whose manifest does
    // not read, or that holds a file the manifest does not list, is left whole) and that a
    // backup missing some of its files, as an interrupted deletion leaves it, can be deleted.
    #[test]
    fn delete_removes_only_a_backup_it_recognises() {
        let (_tmp, s) = marked_vault();
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;

        let no_manifest = dest.path().join("Croesus-backup-20261202T000000Z");
        std::fs::create_dir(&no_manifest).unwrap();
        std::fs::write(no_manifest.join("croesus.db"), b"invented bytes").unwrap();
        assert!(matches!(
            delete(&s, &r, &no_manifest, t0()),
            Err(Error::BackupInvalid { reason: "manifest" })
        ));
        assert_eq!(names_in(&no_manifest), ["croesus.db"]);

        let before = contents_under(&backup);
        for extra in [
            backup.join("notes.txt"),
            backup.join("vault").join("extra.age"),
        ] {
            std::fs::write(&extra, b"invented extra file").unwrap();
            assert!(matches!(
                delete(&s, &r, &backup, t0()),
                Err(Error::BackupInvalid {
                    reason: "extra_file"
                })
            ));
            std::fs::remove_file(&extra).unwrap();
            assert_eq!(contents_under(&backup), before);
        }

        // A link to a backup is not followed.
        #[cfg(unix)]
        {
            let link = dest.path().join("Croesus-backup-20261203T000000Z");
            std::os::unix::fs::symlink(&backup, &link).unwrap();
            assert!(matches!(
                delete(&s, &r, &link, t0()),
                Err(Error::BackupInvalid { reason: "manifest" })
            ));
            assert_eq!(contents_under(&backup), before);
            std::fs::remove_file(&link).unwrap();
        }

        let first = names_in(&backup.join("vault")).remove(0);
        std::fs::remove_file(backup.join("vault").join(first)).unwrap();
        std::fs::remove_file(backup.join("croesus.db")).unwrap();
        delete(&s, &r, &backup, t0()).unwrap();
        assert_eq!(names_in(dest.path()), ["Croesus-backup-20261202T000000Z"]);
    }

    // Added by the stage 1 security review (finding F27): the Mac's Finder leaves `.DS_Store` in
    // a folder it has shown, so a backup the owner looked at on an external drive could be
    // neither restored nor deleted (`extra_file`).
    #[test]
    fn a_backup_the_finder_has_shown_restores_and_deletes() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        s.documents().put(ONE, t0()).unwrap();
        let dest = tempfile::tempdir().unwrap();
        let backup = create(&s, dest.path(), t0()).unwrap().path;
        let backup_vault = backup.join("vault");
        for folder in [&backup, &backup_vault] {
            std::fs::write(folder.join(".DS_Store"), b"invented finder file").unwrap();
        }
        verify(&s, &backup).unwrap();
        s.lock();

        let (_other_tmp, other) = fresh();
        restore(
            &backup,
            &other,
            Credential::Passphrase(&Passphrase::new(P1)),
            t0(),
        )
        .unwrap();
        assert!(!other.root().join(".DS_Store").exists());
        assert!(!other.documents().join(".DS_Store").exists());
        let r = unlock_at(&other, &Passphrase::new(P1), t0()).unwrap();
        r.verify().unwrap();

        let reauth = r.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        delete(&r, &reauth, &backup, t0()).unwrap();
        assert!(!backup.exists());
    }

    // Not in the plan's list: pins the rule for `BackupExists` in the hook before an upgrade. A
    // folder of the snapshot's name that is not a snapshot of this vault does not count as
    // taken, and nothing is upgraded.
    #[test]
    fn only_a_verified_snapshot_of_this_vault_counts_as_taken() {
        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        s.lock();
        let (_other_tmp, other_paths) = fresh();
        let (other, _rk) = new_vault(other_paths.root());
        let others = create(&other, &paths.snapshots(), t0()).unwrap().path;
        assert_eq!(others, paths.snapshots().join(folder_name(t0())));
        assert!(matches!(
            unlock_with(&paths, &Passphrase::new(P1), t0(), &one_more()),
            Err(Error::UpgradeNeedsBackup)
        ));
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(user_version(s.conn()), db::MIGRATIONS.len() as i64);
        assert!(!table_exists(s.conn(), "test_upgrade"));
        verify(&other, &others).unwrap();
    }

    // Added by the review of tasks 1.1b to 1.9 (note 0010, decision 25): a vault whose own content
    // stops a signed snapshot (a document file missing or altered) is copied whole into
    // `<root>.snapshots` before the upgrade, so that one damaged document does not lock the owner
    // out after an update that adds a migration. A copy of the same name already there is not
    // taken for one.
    #[test]
    fn upgrade_of_a_damaged_vault_copies_it_whole_first() {
        let (more, n) = (one_more(), db::MIGRATIONS.len() as i64);
        let copy_name = "Croesus-copy-20261201T000000Z";
        for damage in ["delete a document", "flip a byte in a document"] {
            let (_tmp, paths) = fresh();
            let (s, _rk) = new_vault(paths.root());
            for content in [ONE, TWO] {
                s.documents().put(content, t0()).unwrap();
            }
            s.lock();
            let first = paths
                .documents()
                .join(names_in(&paths.documents()).remove(0));
            match damage {
                "delete a document" => std::fs::remove_file(&first).unwrap(),
                "flip a byte in a document" => flip_a_byte(&first),
                _ => unreachable!(),
            }
            let before = contents_under(paths.root());

            let s = unlock_with(&paths, &Passphrase::new(P1), t0(), &more).unwrap();
            assert_eq!(user_version(s.conn()), n + 1, "{damage}");
            s.lock();
            assert_eq!(names_in(&paths.snapshots()), [copy_name], "{damage}");
            assert!(list(&paths.snapshots()).unwrap().is_empty());
            let copy = paths.snapshots().join(copy_name);
            assert_private(&copy);
            // Every file of the vault as it was before the upgrade, but its lock file.
            let relative = |files: BTreeMap<PathBuf, Vec<u8>>, base: &Path| {
                files
                    .into_iter()
                    .map(|(path, bytes)| (path.strip_prefix(base).unwrap().to_path_buf(), bytes))
                    .collect::<BTreeMap<_, _>>()
            };
            let mut expected = relative(before, paths.root());
            assert!(expected.remove(Path::new("vault.lock")).is_some());
            assert_eq!(relative(contents_under(&copy), &copy), expected, "{damage}");
            let old = unlock_at(&VaultPaths::new(&copy), &Passphrase::new(P1), t0()).unwrap();
            assert_eq!(user_version(old.conn()), n);
            assert!(!table_exists(old.conn(), "test_upgrade"));
        }

        let (_tmp, paths) = fresh();
        let (s, _rk) = new_vault(paths.root());
        s.documents().put(ONE, t0()).unwrap();
        s.lock();
        std::fs::remove_file(
            paths
                .documents()
                .join(names_in(&paths.documents()).remove(0)),
        )
        .unwrap();
        std::fs::create_dir_all(paths.snapshots().join(copy_name)).unwrap();
        assert!(matches!(
            unlock_with(&paths, &Passphrase::new(P1), t0(), &more),
            Err(Error::UpgradeNeedsBackup)
        ));
        assert!(names_in(&paths.snapshots().join(copy_name)).is_empty());
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(user_version(s.conn()), n);
        s.lock();
        let s = unlock_with(
            &paths,
            &Passphrase::new(P1),
            t0() + SignedDuration::seconds(1),
            &more,
        )
        .unwrap();
        assert_eq!(user_version(s.conn()), n + 1);
        assert_eq!(
            names_in(&paths.snapshots()),
            [copy_name, "Croesus-copy-20261201T000001Z"]
        );
    }
}
