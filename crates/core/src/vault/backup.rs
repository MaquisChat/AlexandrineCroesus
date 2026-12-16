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

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, SignedDuration, UtcOffset};

use super::documents::is_document_file_name;
use super::fsutil::{copy_private_file, create_private_dir, sync_dir, write_private_file};
use super::header::Header;
use super::secret::{SecretBytes, from_hex, to_hex};
use super::session::VaultSession;
use super::wrap::{Purpose, lp, subkey};
use super::{VaultId, VaultKind, VaultPaths, db, fault, swap};
use crate::error::{Error, Result};
use crate::log::{LogCode, record_at};
use crate::settings::{self, time_text};

/// The start of every backup folder's name.
const FOLDER_PREFIX: &str = "Croesus-backup-";
/// The end of the name of a backup folder still being written.
const PARTIAL_SUFFIX: &str = ".partial";
/// The files and the folder of a backup, as the manifest names them.
const MANIFEST_FILE: &str = "manifest.json";
const DATABASE_FILE: &str = "croesus.db";
const HEADER_FILE: &str = "vault.json";
const DOCUMENTS_FOLDER: &str = "vault";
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
    let utc = now.checked_to_offset(UtcOffset::UTC).unwrap_or(now);
    format!(
        "{FOLDER_PREFIX}{:04}{:02}{:02}T{:02}{:02}{:02}Z",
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

/// Whether a backup is due: none yet, or 24 hours or more since `last`.
pub fn backup_due(now: OffsetDateTime, last: Option<OffsetDateTime>) -> bool {
    last.is_none_or(|last| now - last >= SignedDuration::seconds(BACKUP_INTERVAL_SECONDS))
}

/// Writes a backup of the vault at `root`, whose open database is `conn`, header `header` and
/// data key `data_key`, into `destination`. `now` must have an RFC 3339 form
/// (`settings::time_text`) before anything is touched. Then, in order (P is
/// `<destination>/<folder_name(now)>.partial`):
/// 1. a missing destination is created private; every `Croesus-backup-*.partial` folder in it
///    is deleted;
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

    if !swap::exists(destination)? {
        create_private_dir(destination)?;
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
///    `manifest.json` and the folder `vault` (`"extra_file"`);
/// 5. `croesus.db` opens with `db::open` under the database sub-key, and
///    `cipher_integrity_check` and `integrity_check` find nothing (`"database"`);
/// 6. `db::check_identity` passes and every `documents` row has a manifest entry
///    `vault/<vault_file>` with the row's hash (`"identity"`).
///
/// Links are not followed. A file that is there but cannot be read is `io.failed`.
pub(crate) fn verify_with_key(backup: &Path, data_key: &SecretBytes<32>) -> Result<Header> {
    let (manifest, header) = read_manifest_and_header(backup)?;
    manifest
        .mac(data_key, &header.vault_id)
        .verify_slice(&manifest.hmac)
        .map_err(|_| invalid("hmac"))?;
    check_files(backup, &manifest)?;
    let conn = open_database_copy(backup, &header, data_key).map_err(|_| invalid("database"))?;
    check_rows(&conn, &header, &manifest).map_err(|_| invalid("identity"))?;
    drop(conn.close());
    Ok(header)
}

/// Steps 1 and 2 of `verify_with_key`.
fn read_manifest_and_header(backup: &Path) -> Result<(Manifest, Header)> {
    let manifest_path = backup.join(MANIFEST_FILE);
    if !is_regular_file(&manifest_path).unwrap_or(false) {
        return Err(invalid("manifest"));
    }
    let bytes = fs::read(&manifest_path).map_err(|_| invalid("manifest"))?;
    let manifest = Manifest::from_json(&bytes)?;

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
    for entry in fs::read_dir(backup).map_err(io_error("read_dir"))? {
        let entry = entry.map_err(io_error("read_dir"))?;
        let name = entry.file_name();
        match name.to_str() {
            Some(MANIFEST_FILE) => {}
            Some(DOCUMENTS_FOLDER)
                if entry.file_type().map_err(io_error("file_type"))?.is_dir() =>
            {
                for inner in fs::read_dir(entry.path()).map_err(io_error("read_dir"))? {
                    let inner = inner.map_err(io_error("read_dir"))?;
                    let listed = inner.file_name().to_str().is_some_and(|inner_name| {
                        manifest
                            .entry(&format!("{DOCUMENTS_FOLDER}/{inner_name}"))
                            .is_some()
                    });
                    if !listed {
                        return Err(invalid("extra_file"));
                    }
                }
            }
            Some(other) if manifest.entry(other).is_some() => {}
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

/// Deletes every folder in `destination` named `Croesus-backup-*.partial` (a link of that name
/// is left alone), then flushes `destination` if it deleted any.
fn remove_partial_folders(destination: &Path) -> Result<()> {
    let mut removed = false;
    for entry in fs::read_dir(destination).map_err(io_error("read_dir"))? {
        let entry = entry.map_err(io_error("read_dir"))?;
        let name = entry.file_name();
        let partial = name
            .to_str()
            .is_some_and(|name| name.starts_with(FOLDER_PREFIX) && name.ends_with(PARTIAL_SUFFIX));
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
    use crate::vault::{VaultId, VaultKind, VaultSession};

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
}
