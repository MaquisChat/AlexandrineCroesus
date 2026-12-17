//! Key rotation (docs/design.md section 9.2): a new data key, document key and recovery key,
//! and everything re-encrypted under them.
//!
//! The rotated vault is built whole in `<root>.rotating` and put in place with the staged
//! folder swap (task 1.6a), so an interruption leaves the old vault or the new one, and the next
//! unlock repairs what was left. The passphrase stays the same; `rotate` asks for it itself,
//! because it needs it to wrap the new data key. Backups made before the rotation no longer
//! verify with the new keys but still open with the old passphrase or recovery key, so the
//! report lists them for the owner to delete.

use std::fmt;
use std::path::PathBuf;

use time::OffsetDateTime;

use super::documents::{self, DOCUMENT_KEY_NAME, DocumentId};
use super::fsutil::{create_private_dir, remove_tree_marker_last, sync_dir, write_private_file};
use super::header::{Header, HeaderSource};
use super::lockfile::{SwapLock, VaultLock};
use super::passphrase::Passphrase;
use super::recovery::RecoveryKey;
use super::secret::{SecretBytes, random_array};
use super::session::VaultSession;
use super::swap::{self, OldFolder};
use super::wrap::{self, Purpose};
use super::{VaultId, VaultPaths, backup, db, fault, kdf};
use crate::error::{Error, Result};
use crate::log::{LogCode, record_at};
use crate::settings::{self, time_text};

/// A copy of this vault made before the rotation (a backup, an unfinished backup, a vault folder
/// a restore set aside or a whole copy taken before an upgrade: `kind`), under keys that no
/// longer open the vault but still open the copy (`backup::copies_in` found it; nothing in it
/// is proven). `backup_created_at` is the time in the folder's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleBackup {
    pub path: PathBuf,
    pub kind: backup::CopyKind,
    pub key_generation: u64,
    pub backup_created_at: OffsetDateTime,
}

/// What `rotate` did: the key generation before and after, how many documents it
/// re-encrypted, and the older backups the owner should delete, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RotationReport {
    pub old_generation: u64,
    pub new_generation: u64,
    pub documents: u32,
    pub stale_backups: Vec<StaleBackup>,
}

/// A rotated vault: the session over it, its new recovery key (the old one no longer opens
/// the vault) and the report.
#[derive(Debug)]
pub struct Rotated {
    pub session: VaultSession,
    pub recovery_key: RecoveryKey,
    pub report: RotationReport,
}

/// Why `rotate` failed, and the session when nothing had changed yet (a wrong passphrase, a
/// busy swap lock); `None` once the rotation had started, and the vault is then locked.
/// `rotate` returns it boxed, because the session in it is large (clippy's
/// `result_large_err`).
pub struct RotateFailed {
    pub error: Error,
    pub session: Option<VaultSession>,
}

/// Prints `RotateFailed(<code>)` and nothing of the session.
impl fmt::Debug for RotateFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RotateFailed({})", self.error.code())
    }
}

/// Replaces every key of the vault of `session`, which `passphrase` must open. In order (R the
/// root, N `<root>.rotating`):
/// 1. `now` must have an RFC 3339 form; R must hold nothing but a vault folder's own files
///    (`swap::holds_only_vault_files`), else `FolderHoldsOtherFiles`, before the passphrase is
///    hashed: step 8 discards the old folder whole, and a file of the owner's in it would go
///    with it (security review, finding F18); the passphrase is hashed with the header's
///    settings and must unwrap the data key (`WrongPassphrase`), as `VaultSession::reauth_at`
///    checks it. This is the passphrase asked for again, so no `Reauth` is taken;
/// 2. the swap lock (busy: `InUse`). A failure in steps 1 and 2 has changed nothing and hands
///    the session back, so a mistyped passphrase or a file to move does not lock the vault.
///    From step 3 on a failure returns no session: the vault is locked, and the next unlock
///    repairs what was left and opens the old state or the new one;
/// 3. N deleted if it exists (marker last, as the repair deletes it); one that holds anything
///    a swap does not put there (`swap::holds_only_vault_files`) is kept and is
///    `RepairUnclear { folder: "rotating" }` (security review, finding F29);
/// 4. a new data key, hashing salt, recovery key, recovery salt and document key. The vault
///    id, kind, format, hashing settings, `created_at` and `passphrase_set_at` stay;
///    `key_generation` goes up by 1;
/// 5. N and `N/vault`, private; `db::export_rekeyed` from the session's database into
///    `N/croesus.db` under the new database sub-key (point `rotate.database_exported`);
/// 6. `N/croesus.db` opened, and in one transaction: the identity at the new key generation;
///    the `document-key` row replaced (a missing row is `database.failed code=-3`); each
///    document read with `DocumentStore::get` from the session (every check of `get`), sealed
///    with the new key and its id, written into `N/vault` under a new random name, its row's
///    `vault_file` and `cipher_sha256` updated; the log row `vault.keys_rotated`. Committed,
///    `cipher_version` read, closed (point `rotate.documents_reencrypted`). One document at a
///    time is in memory;
/// 7. the new header, with both wraps under the new keys and that `cipher_version`, sealed
///    with the new data key, read back and checked before it is written to `N/vault.json`;
///    `N/vault` and N flushed (point `rotate.header_written`);
/// 8. the session's database closed and its keys wiped, its `vault.lock` still held;
///    `swap::install`, discarding the old folder, which step 1 found to hold only the vault's
///    own files (a file put there while the rotation runs is not seen, as with create and
///    restore);
/// 9. the vault's own lock on the new R, then the old one and the swap lock freed; the new
///    database opened; the session (`HeaderSource::Current`);
/// 10. the report: the number of documents, and as `stale_backups` every folder
///     `backup::copies_in` finds in `settings::backup_destination` (when set) and in
///     `<root>.snapshots` with this vault id and a lower key generation, oldest first: backups,
///     unfinished backups, vault folders a restore set aside and whole copies taken before an
///     upgrade, which all still open with the old keys (security review, findings F15 and F28).
///     An error here is not returned: the rotation is done, and a folder that cannot be listed
///     adds nothing.
///
/// A failure after the commit inside `swap::install` (or in step 9) leaves a vault that opens
/// with the passphrase at the new key generation, although its new recovery key never reached
/// the caller (docs/plans/stage-1-vault.md, problem 16).
pub fn rotate(
    session: VaultSession,
    passphrase: &Passphrase,
    now: OffsetDateTime,
) -> std::result::Result<Rotated, Box<RotateFailed>> {
    let swap_lock = match check(&session, passphrase, now) {
        Ok(lock) => lock,
        Err(error) => {
            return Err(Box::new(RotateFailed {
                error,
                session: Some(session),
            }));
        }
    };
    rebuild(session, swap_lock, passphrase, now).map_err(|error| {
        Box::new(RotateFailed {
            error,
            session: None,
        })
    })
}

/// Steps 1 and 2 of `rotate`: the swap lock, held, once `now`, the vault folder and the
/// passphrase pass.
fn check(session: &VaultSession, passphrase: &Passphrase, now: OffsetDateTime) -> Result<SwapLock> {
    time_text(now)?;
    // Refused, not kept aside: the rest of the old folder holds the old keys, which must not
    // survive the rotation (security review, finding F18).
    if !swap::holds_only_vault_files(session.paths().root())? {
        return Err(Error::FolderHoldsOtherFiles);
    }
    // The same hash and unwrap as step 1 asks for; the proof it returns is not needed.
    session.reauth_at(passphrase, now)?;
    SwapLock::acquire(session.paths())
}

/// Steps 3 to 10 of `rotate`. Any error drops `session`, which locks the vault.
fn rebuild(
    session: VaultSession,
    swap_lock: SwapLock,
    passphrase: &Passphrase,
    now: OffsetDateTime,
) -> Result<Rotated> {
    let paths = session.paths().clone();
    let staged = VaultPaths::new(paths.sibling(swap::NEW));
    if swap::exists(staged.root())? {
        // A folder of that name the swap did not make is not deleted (security review,
        // finding F29).
        if !swap::holds_only_vault_files(staged.root())? {
            return Err(Error::RepairUnclear { folder: "rotating" });
        }
        remove_tree_marker_last(staged.root(), swap::MARKER)?;
    }

    let mut next = session.header().clone();
    let old_generation = next.key_generation;
    next.key_generation = old_generation.checked_add(1).ok_or(Error::HeaderCorrupt {
        field: "key_generation",
    })?;
    let data_key = SecretBytes::<32>::random()?;
    next.kdf_salt = random_array()?;
    next.recovery_salt = random_array()?;
    let recovery_key = RecoveryKey::generate()?;
    let document_key = documents::new_document_key()?;

    create_private_dir(staged.root())?;
    create_private_dir(&staged.documents())?;
    let db_key = wrap::subkey(&data_key, &next.vault_id, Purpose::Database);
    db::export_rekeyed(session.conn(), &staged.database(), &db_key)?;
    fault::point("rotate.database_exported")?;

    let (documents, cipher_version) =
        reencrypt(&session, &staged, &db_key, &document_key, &next, now)?;
    drop(document_key);
    fault::point("rotate.documents_reencrypted")?;

    next.cipher_version = cipher_version;
    {
        let key_a = kdf::derive_key_a(passphrase, &next.kdf_salt, &next.kdf)?;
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
    }
    next.seal(&data_key);
    let bytes = next.to_json();
    // The session keeps the header as the file holds it, and a header that would not load or
    // verify is never written.
    let written = Header::from_json(&bytes)?;
    written.verify_check(&data_key)?;
    write_private_file(&staged.header(), &bytes)?;
    sync_dir(&staged.documents())?;
    sync_dir(staged.root())?;
    fault::point("rotate.header_written")?;

    let old_lock = session.close_keeping_lock();
    swap::install(&paths, &swap_lock, OldFolder::Discard)?;

    let vault_lock = VaultLock::acquire(&paths)?;
    drop(old_lock);
    drop(swap_lock);
    let conn = db::open(&paths.database(), &db_key)?;
    let new_generation = written.key_generation;
    let session = VaultSession::new(
        conn,
        data_key,
        written,
        HeaderSource::Current,
        paths,
        vault_lock,
    );

    let stale_backups = stale_backups(&session, &next.vault_id, new_generation);
    Ok(Rotated {
        session,
        recovery_key,
        report: RotationReport {
            old_generation,
            new_generation,
            documents,
            stale_backups,
        },
    })
}

/// Step 6 of `rotate`: the database at `staged`, opened under `db_key`, given the identity of
/// `next`, the new `document_key` and every document re-sealed with it into `staged/vault`;
/// returns how many documents there are and the database's `cipher_version`.
fn reencrypt(
    session: &VaultSession,
    staged: &VaultPaths,
    db_key: &SecretBytes<32>,
    document_key: &str,
    next: &Header,
    now: OffsetDateTime,
) -> Result<(u32, String)> {
    let mut conn = db::open(&staged.database(), db_key)?;
    let tx = conn.transaction().map_err(db::map_sqlite)?;
    db::write_identity(&tx, &next.vault_id, next.key_generation)?;
    let replaced = tx
        .execute(
            "UPDATE secrets SET value = ?1, updated_at = ?2 WHERE name = ?3",
            (document_key.as_bytes(), time_text(now)?, DOCUMENT_KEY_NAME),
        )
        .map_err(db::map_sqlite)?;
    if replaced != 1 {
        return Err(Error::Database {
            code: db::INTEGRITY,
        });
    }
    let ids: Vec<i64> = {
        let mut statement = tx
            .prepare("SELECT id FROM documents ORDER BY id")
            .map_err(db::map_sqlite)?;
        statement
            .query_map([], |r| r.get(0))
            .map_err(db::map_sqlite)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db::map_sqlite)?
    };
    for &id in &ids {
        // The content is wiped as soon as it is sealed.
        let sealed = {
            let content = session.documents().get(DocumentId(id))?;
            documents::seal_document(document_key, id, &content)?
        };
        let name = documents::new_file_name()?;
        write_private_file(&staged.documents().join(&name), &sealed)?;
        tx.execute(
            "UPDATE documents SET vault_file = ?1, cipher_sha256 = ?2 WHERE id = ?3",
            (&name, documents::sha256_hex(&sealed), id),
        )
        .map_err(db::map_sqlite)?;
    }
    record_at(&tx, LogCode::KeysRotated, &[], now)?;
    tx.commit().map_err(db::map_sqlite)?;
    let cipher_version: String = conn
        .query_row("PRAGMA cipher_version", [], |r| r.get(0))
        .map_err(db::map_sqlite)?;
    conn.close().map_err(|(_, e)| db::map_sqlite(e))?;
    Ok((u32::try_from(ids.len()).unwrap_or(u32::MAX), cipher_version))
}

/// Step 10 of `rotate`: the copies of vault `id` with a key generation below `generation` in
/// the backup destination (when one is set) and in `<root>.snapshots`, each folder once,
/// oldest first (by the time in their names, then by path). A setting or folder that cannot be
/// read adds nothing.
fn stale_backups(session: &VaultSession, id: &VaultId, generation: u64) -> Vec<StaleBackup> {
    let mut folders = Vec::with_capacity(2);
    if let Ok(Some(destination)) = settings::backup_destination(session.conn()) {
        folders.push(destination);
    }
    let snapshots = session.paths().snapshots();
    if !folders.contains(&snapshots) {
        folders.push(snapshots);
    }
    let mut stale: Vec<StaleBackup> = folders
        .iter()
        .filter_map(|folder| backup::copies_in(folder).ok())
        .flatten()
        .filter(|found| found.vault_id == *id && found.key_generation < generation)
        .map(|found| StaleBackup {
            path: found.path,
            kind: found.kind,
            key_generation: found.key_generation,
            backup_created_at: found.created_at,
        })
        .collect();
    stale.sort_by(|a, b| (a.backup_created_at, &a.path).cmp(&(b.backup_created_at, &b.path)));
    stale
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use crate::error::Error;
    use crate::settings;
    #[cfg(debug_assertions)]
    use crate::vault::fault;
    use crate::vault::lockfile::SwapLock;
    use crate::vault::testkit::*;
    use crate::vault::{
        DocumentId, Passphrase, RecoveryKey, VaultPaths, VaultSession, backup, db,
        documents::{DOCUMENT_KEY_NAME, open_document},
        test_recovery_key, unlock_at,
    };

    /// The contents of the two documents of `vault_with_two_documents` (invented).
    const FIRST: &[u8] = b"first invented document";
    const SECOND: &[u8] = b"second invented document, a little longer";

    /// `paths` of a root that does not exist yet, inside a new temporary folder.
    fn fresh() -> (tempfile::TempDir, VaultPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = VaultPaths::new(tmp.path().join("vault"));
        (tmp, paths)
    }

    /// `(s, rk)` of the test conventions with `FIRST` and `SECOND` stored, as ids 1 and 2.
    fn vault_with_two_documents() -> (tempfile::TempDir, VaultPaths, VaultSession, RecoveryKey) {
        let (tmp, paths) = fresh();
        let (s, rk) = new_vault(paths.root());
        assert_eq!(s.documents().put(FIRST, t0()).unwrap(), DocumentId(1));
        assert_eq!(s.documents().put(SECOND, t0()).unwrap(), DocumentId(2));
        (tmp, paths, s, rk)
    }

    /// The names in `dir`, sorted.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn json(bytes: &[u8]) -> serde_json::Value {
        serde_json::from_slice(bytes).unwrap()
    }

    /// The document key's text, as the `secrets` row holds it.
    fn document_key(s: &VaultSession) -> String {
        let bytes: Vec<u8> = s
            .conn()
            .query_row(
                "SELECT value FROM secrets WHERE name = ?1",
                [DOCUMENT_KEY_NAME],
                |r| r.get(0),
            )
            .unwrap();
        String::from_utf8(bytes).unwrap()
    }

    /// Every `documents` row's id and file name, by id.
    fn document_files(s: &VaultSession) -> Vec<(i64, String)> {
        let mut statement = s
            .conn()
            .prepare("SELECT id, vault_file FROM documents ORDER BY id")
            .unwrap();
        statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|row| row.unwrap())
            .collect()
    }

    #[test]
    fn rotation_replaces_every_key() {
        let (_tmp, paths, s, rk) = vault_with_two_documents();
        settings::set(s.conn(), "note", "CANARY-7QX2M9KA").unwrap();
        let old_id = s.vault_id();
        let old_header = std::fs::read(paths.header()).unwrap();
        let old_names = names_in(&paths.documents());
        assert_eq!(old_names.len(), 2);

        let Rotated {
            session: s,
            recovery_key: rk2,
            report,
        } = rotate(s, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(
            (
                report.old_generation,
                report.new_generation,
                report.documents,
                s.key_generation()
            ),
            (1, 2, 2, 2)
        );
        assert_eq!(s.vault_id(), old_id);
        assert_eq!(s.documents().get(DocumentId(1)).unwrap().as_slice(), FIRST);
        s.verify().unwrap();

        assert_eq!(
            settings::get(s.conn(), "note").unwrap().as_deref(),
            Some("CANARY-7QX2M9KA")
        );
        let new_names = names_in(&paths.documents());
        assert_eq!(new_names.len(), 2);
        for name in &old_names {
            assert!(!new_names.contains(name), "old file name left: {name}");
        }
        let new_header = std::fs::read(paths.header()).unwrap();
        assert_ne!(
            json(&old_header)["kdf"]["salt"],
            json(&new_header)["kdf"]["salt"]
        );
        assert!(!paths.header_prev().exists());
        s.lock();
        assert_private(paths.root());

        unlock_at(&paths, &Passphrase::new(P1), t0())
            .unwrap()
            .lock();
        test_recovery_key(&paths, &rk2).unwrap();
        assert!(matches!(
            test_recovery_key(&paths, &rk),
            Err(Error::WrongRecoveryKey)
        ));
    }

    #[test]
    fn old_keys_open_nothing_afterwards() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let old_header = std::fs::read(paths.header()).unwrap();
        let old_key = document_key(&s);

        let Rotated { session: s, .. } = rotate(s, &Passphrase::new(P1), t0()).unwrap();
        let files = document_files(&s);
        assert_eq!(files.len(), 2);
        s.lock();

        // A scratch root holding the OLD vault.json beside the NEW croesus.db.
        let scratch_tmp = tempfile::tempdir().unwrap();
        let scratch = VaultPaths::new(scratch_tmp.path().join("scratch"));
        std::fs::create_dir(scratch.root()).unwrap();
        std::fs::write(scratch.header(), &old_header).unwrap();
        std::fs::copy(paths.database(), scratch.database()).unwrap();
        assert!(matches!(
            unlock_at(&scratch, &Passphrase::new(P1), t0()),
            Err(Error::HeaderDatabaseMismatch)
        ));

        // The old document key with open_document on every new file.
        for (id, file) in files {
            let ciphertext = std::fs::read(paths.documents().join(file)).unwrap();
            let opened = open_document(&old_key, id, &ciphertext);
            assert!(matches!(opened, Err(Error::DocumentCorrupt)));
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn rotation_interrupted_at_each_point_leaves_one_working_vault() {
        for (point, generation) in [
            ("rotate.database_exported", 1),
            ("rotate.documents_reencrypted", 1),
            ("rotate.header_written", 1),
            ("swap.marker_written", 1),
            ("swap.old_renamed", 1),
            ("swap.new_renamed", 1),
            ("swap.committed", 2),
        ] {
            let (_tmp, paths, s, rk) = vault_with_two_documents();
            fault::arm(point);
            let failed = rotate(s, &Passphrase::new(P1), t0()).err().unwrap();
            fault::disarm();
            assert!(
                matches!(failed.error, Error::InjectedFault { .. }),
                "{point}: {:?}",
                failed.error
            );
            assert!(failed.session.is_none(), "{point}");

            let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
            assert_eq!(s.key_generation(), generation, "{point}");
            assert_eq!(s.verify().unwrap().documents, 2, "{point}");
            assert_eq!(
                test_recovery_key(&paths, &rk).is_ok(),
                generation == 1,
                "{point}"
            );
            for gone in [
                paths.sibling(".rotating"),
                paths.sibling(".old"),
                paths.sibling(".trash"),
                paths.root().join("COMPLETE"),
            ] {
                assert!(!gone.exists(), "{point}: {}", gone.display());
            }
        }
    }

    #[test]
    fn rotation_lists_older_backups() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let dest_tmp = tempfile::tempdir().unwrap();
        let dest = dest_tmp.path().to_path_buf();
        backup::create(&s, &dest, t0()).unwrap();
        settings::set_backup_destination(s.conn(), &dest).unwrap();

        let Rotated {
            session: s, report, ..
        } = rotate(s, &Passphrase::new(P1), t0()).unwrap();
        backup::create(&s, &dest, t0() + time::SignedDuration::hours(1)).unwrap();

        assert_eq!(report.stale_backups.len(), 1);
        assert_eq!(
            (
                report.stale_backups[0].key_generation,
                &report.stale_backups[0].path
            ),
            (1, &dest.join("Croesus-backup-20261201T000000Z"))
        );
        assert!(!paths.snapshots().exists());
    }

    /// `Debug` of a rotation's result prints the session and the report as their own `Debug`
    /// does, and the new recovery key as `RecoveryKey(..)`: no key (stage 1 security review,
    /// finding F11).
    #[test]
    fn debug_of_a_rotation_prints_no_key() {
        let (_tmp, _paths, s, _rk) = vault_with_two_documents();
        let rotated = rotate(s, &Passphrase::new(P1), t0()).unwrap();
        let text = format!("{rotated:?}");
        assert_eq!(
            text,
            format!(
                "Rotated {{ session: {:?}, recovery_key: RecoveryKey(..), report: {:?} }}",
                rotated.session, rotated.report
            )
        );
        assert!(!text.contains(rotated.recovery_key.to_display().as_str()));
        let data_key = rotated.session.data_key().expose();
        assert!(!text.contains(&crate::vault::secret::to_hex(data_key)));
        assert!(!text.contains(&format!("{data_key:?}")));
    }

    #[test]
    fn rotation_with_the_wrong_passphrase_changes_nothing() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let before = std::fs::read(paths.header()).unwrap();
        let failed = rotate(s, &Passphrase::new(P2), t0()).err().unwrap();
        assert!(matches!(failed.error, Error::WrongPassphrase));
        assert_eq!(
            format!("{failed:?}"),
            "RotateFailed(vault.wrong_passphrase)"
        );
        // The session came back: a typing mistake does not lock the vault.
        let s = failed.session.unwrap();
        assert_eq!(s.key_generation(), 1);
        s.verify().unwrap();
        assert_eq!(std::fs::read(paths.header()).unwrap(), before);
        assert!(!paths.sibling(".rotating").exists());
    }

    #[test]
    fn rotation_is_refused_while_another_holder_swaps() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let _held = SwapLock::acquire(&paths).unwrap();
        let failed = rotate(s, &Passphrase::new(P1), t0()).err().unwrap();
        assert!(matches!(failed.error, Error::InUse));
        assert!(failed.session.is_some());
        assert!(!paths.sibling(".rotating").exists());
    }

    // Not in the plan's list (task 1.9, note 0010): `now` is checked before anything else, and
    // the session comes back.
    #[test]
    fn a_time_with_no_rfc_3339_form_hands_the_session_back() {
        let (_tmp, paths, s, rk) = vault_with_two_documents();
        let before = std::fs::read(paths.header()).unwrap();
        let year_minus_one = time::Date::from_calendar_date(-1, time::Month::January, 1)
            .unwrap()
            .midnight()
            .assume_utc();
        let failed = rotate(s, &Passphrase::new(P1), year_minus_one)
            .err()
            .unwrap();
        assert!(matches!(failed.error, Error::Io { op: "time", .. }));
        let s = failed.session.unwrap();
        assert_eq!(s.key_generation(), 1);
        assert_eq!(std::fs::read(paths.header()).unwrap(), before);
        assert!(!paths.sibling(".rotating").exists());
        test_recovery_key(&paths, &rk).unwrap();
    }

    // Added by the stage 1 security review (finding F29): a folder named `<root>.rotating` that
    // holds a file of the owner's is not deleted by step 3; rotation stops, and so does the
    // repair at the next unlock, naming the folder, until it is moved away.
    #[test]
    fn rotation_deletes_no_staged_folder_it_did_not_make() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let stray = paths.sibling(".rotating");
        std::fs::create_dir(&stray).unwrap();
        std::fs::write(stray.join("notes.txt"), b"invented notes").unwrap();
        let failed = rotate(s, &Passphrase::new(P1), t0()).unwrap_err();
        assert!(
            matches!(failed.error, Error::RepairUnclear { folder: "rotating" }),
            "{:?}",
            failed.error
        );
        drop(failed);
        assert_eq!(
            std::fs::read(stray.join("notes.txt")).unwrap(),
            b"invented notes"
        );
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::RepairUnclear { folder: "rotating" })
        ));
        std::fs::remove_dir_all(&stray).unwrap();
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(s.key_generation(), 1);
    }

    /// Every file under `dir`, at any depth, with its bytes (these tests make no links).
    fn files_under(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(files_under(&path));
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
        found
    }

    /// The invented contents of a file of the owner's put in the vault folder.
    const NOTES: &[u8] = b"CANARY-R5T8KQ2W invented notes";

    // Added by the stage 1 security review (finding F18, reopened): rotation discarded the old
    // vault folder whole, with any file the owner had put in it, although the old keys are not
    // in such a file. It now refuses the folder before it hashes, unwraps or writes anything
    // (a wrong passphrase is not even tried), and hands the session back. The Finder's file is
    // not the owner's and does not stop it.
    #[test]
    fn rotation_refuses_a_vault_folder_holding_other_files() {
        // The owner's file, and what is moved out of the vault folder afterwards.
        let cases = [
            ("notes.txt", "notes.txt"),
            ("vault/notes.txt", "vault/notes.txt"),
            ("Receipts/notes.txt", "Receipts"),
        ];
        for (extra, moved) in cases {
            let (tmp, paths, s, rk) = vault_with_two_documents();
            let path = paths.root().join(extra);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, NOTES).unwrap();
            std::fs::write(paths.root().join(".DS_Store"), b"").unwrap();
            std::fs::write(paths.documents().join(".DS_Store"), b"").unwrap();
            let before = files_under(tmp.path());

            let mut s = s;
            for passphrase in [P1, P2] {
                let failed = rotate(s, &Passphrase::new(passphrase), t0()).unwrap_err();
                assert!(
                    matches!(failed.error, Error::FolderHoldsOtherFiles),
                    "{extra}: {:?}",
                    failed.error
                );
                assert_eq!(files_under(tmp.path()), before, "{extra}");
                s = failed.session.expect("the session comes back");
            }
            assert_eq!(s.key_generation(), 1, "{extra}");
            s.verify().unwrap();
            s.lock();
            test_recovery_key(&paths, &rk).unwrap();

            // Moved out of the vault folder, the owner's file no longer stops the rotation.
            let outside = tmp.path().join("moved");
            std::fs::rename(paths.root().join(moved), &outside).unwrap();
            let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
            let Rotated { session: s, .. } = rotate(s, &Passphrase::new(P1), t0()).unwrap();
            assert_eq!(s.key_generation(), 2, "{extra}");
            let kept = if outside.is_dir() {
                outside.join("notes.txt")
            } else {
                outside
            };
            assert_eq!(std::fs::read(kept).unwrap(), NOTES, "{extra}");
        }
    }

    // Added by the stage 1 security review (finding F18, reopened): a rotation of a vault folder
    // holding a file of the owner's, cut short after its first rename or after its commit, left
    // that file in `<root>.old` or `<root>.trash`, which the repair refuses to touch (finding
    // F29), so every later unlock was `vault.repair_unclear` until the file was moved by hand;
    // after the commit the new recovery key had never been shown. Rotation now refuses such a
    // folder before it reaches any of its failure points, so none of these states can arise
    // from it.
    #[cfg(debug_assertions)]
    #[test]
    fn a_folder_holding_other_files_is_never_left_half_rotated() {
        let points = [
            "rotate.database_exported",
            "rotate.documents_reencrypted",
            "rotate.header_written",
            "swap.marker_written",
            "swap.old_renamed",
            "swap.new_renamed",
            "swap.committed",
        ];
        let mut seen = Vec::new();
        for point in points {
            let (_tmp, paths, s, rk) = vault_with_two_documents();
            std::fs::write(paths.root().join("notes.txt"), NOTES).unwrap();
            fault::arm(point);
            let failed = rotate(s, &Passphrase::new(P1), t0()).unwrap_err();
            fault::disarm();
            let refused = (failed.error.to_string(), failed.session.is_some());
            drop(failed);
            let unlocked = match unlock_at(&paths, &Passphrase::new(P1), t0()) {
                Ok(s) => format!("key generation {}", s.key_generation()),
                Err(e) => e.to_string(),
            };
            let kept = std::fs::read(paths.root().join("notes.txt")).ok() == Some(NOTES.to_vec());
            let left: Vec<&str> = [
                (".rotating", paths.sibling(".rotating")),
                (".old", paths.sibling(".old")),
                (".trash", paths.sibling(".trash")),
                ("COMPLETE", paths.root().join("COMPLETE")),
            ]
            .into_iter()
            .filter(|(_, path)| path.exists())
            .map(|(name, _)| name)
            .collect();
            let old_key_opens = test_recovery_key(&paths, &rk).is_ok();
            seen.push((point, refused, unlocked, kept, left, old_key_opens));
        }
        let expected: Vec<_> = points
            .into_iter()
            .map(|point| {
                (
                    point,
                    ("vault.folder_holds_other_files".to_owned(), true),
                    "key generation 1".to_owned(),
                    true,
                    Vec::<&str>::new(),
                    true,
                )
            })
            .collect();
        assert_eq!(seen, expected);
    }

    // Not in the plan's list (task 1.9, note 0010): what rotation keeps, what it replaces and
    // logs, the leftover staged folder of step 3, and the new session holding the vault.
    #[test]
    fn rotation_keeps_the_rest_and_logs_it() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let old_header = json(&std::fs::read(paths.header()).unwrap());
        let old_key = document_key(&s);
        // What a rotation cut short leaves in N: a database and a document file. (Before the
        // security review, finding F29, N held a file of any name; such a folder is now kept,
        // `rotation_deletes_no_staged_folder_it_did_not_make`.)
        let stale = paths.sibling(".rotating");
        let left = format!("{}.age", "0".repeat(32));
        std::fs::create_dir_all(stale.join("vault")).unwrap();
        std::fs::write(stale.join("croesus.db"), b"left by an earlier rotation").unwrap();
        std::fs::write(
            stale.join("vault").join(&left),
            b"left by an earlier rotation",
        )
        .unwrap();
        // A third document whose row is then deleted: its id is not handed out again, and its
        // file, which no row names, is not carried over.
        assert_eq!(s.documents().put(b"third", t0()).unwrap(), DocumentId(3));
        s.conn()
            .execute("DELETE FROM documents WHERE id = 3", [])
            .unwrap();
        assert_eq!(names_in(&paths.documents()).len(), 3);

        // An hour later, so that a time that should stay would show a change.
        let later = t0() + time::SignedDuration::hours(1);
        let Rotated { session: s, .. } = rotate(s, &Passphrase::new(P1), later).unwrap();
        assert!(!paths.documents().join(&left).exists());
        assert!(!stale.exists());
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::InUse)
        ));

        let new_header = json(&std::fs::read(paths.header()).unwrap());
        for kept in [
            "/format",
            "/vault_id",
            "/kind",
            "/created_at",
            "/passphrase_set_at",
            "/kdf/memory_kib",
            "/kdf/passes",
            "/kdf/lanes",
            "/database",
        ] {
            assert_eq!(old_header.pointer(kept), new_header.pointer(kept), "{kept}");
        }
        for replaced in [
            "/kdf/salt",
            "/recovery/salt",
            "/wraps/passphrase/ciphertext",
            "/wraps/recovery/ciphertext",
            "/header_check",
        ] {
            assert_ne!(
                old_header.pointer(replaced),
                new_header.pointer(replaced),
                "{replaced}"
            );
        }
        assert_eq!(new_header["key_generation"], 2);

        assert_ne!(document_key(&s), old_key);
        let count = |sql: &str| -> i64 { s.conn().query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM secrets"), 1);
        assert_eq!(
            count("SELECT count(*) FROM log WHERE code = 'vault.keys_rotated'"),
            1
        );
        assert_eq!(
            count("SELECT count(*) FROM log WHERE code = 'vault.created'"),
            1
        );
        assert_eq!(count("PRAGMA user_version"), db::MIGRATIONS.len() as i64);
        assert_eq!(s.documents().get(DocumentId(2)).unwrap().as_slice(), SECOND);
        assert_eq!(names_in(&paths.documents()).len(), 2);
        assert_eq!(s.documents().put(FIRST, t0()).unwrap(), DocumentId(4));
    }

    // Not in the plan's list (task 1.9, note 0010): a vault whose `document-key` row is gone is
    // damaged, and is not rotated.
    #[test]
    fn a_vault_without_its_document_key_is_not_rotated() {
        let (_tmp, paths) = fresh();
        let (s, rk) = new_vault(paths.root());
        s.conn()
            .execute("DELETE FROM secrets WHERE name = ?1", [DOCUMENT_KEY_NAME])
            .unwrap();
        let failed = rotate(s, &Passphrase::new(P1), t0()).err().unwrap();
        assert!(matches!(
            failed.error,
            Error::Database {
                code: db::INTEGRITY
            }
        ));
        assert!(failed.session.is_none());
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(s.key_generation(), 1);
        test_recovery_key(&paths, &rk).unwrap();
        assert!(!paths.sibling(".rotating").exists());
    }

    // Not in the plan's list (task 1.9, note 0010): the backups listed are this vault's, from
    // the chosen destination and from `<root>.snapshots`, with a lower key generation only.
    #[test]
    fn stale_backups_are_this_vaults_older_ones() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let dest_tmp = tempfile::tempdir().unwrap();
        let dest = dest_tmp.path().join("backups");
        settings::set_backup_destination(s.conn(), &dest).unwrap();
        let in_dest = backup::create(&s, &dest, t0()).unwrap().path;
        let in_snapshots = backup::create(&s, &paths.snapshots(), t0()).unwrap().path;

        // Another vault's backup in the same destination.
        let (_other_tmp, other) = fresh();
        let (o, _) = new_vault(other.root());
        backup::create(&o, &dest, t0() + time::SignedDuration::seconds(1)).unwrap();
        o.lock();

        // A copy of this vault's backup that claims key generation 5 (describing it checks no
        // signature).
        let claims_5 = dest.join("Croesus-backup-20261201T000002Z");
        std::fs::create_dir(&claims_5).unwrap();
        for name in ["manifest.json", "vault.json"] {
            let mut j = json(&std::fs::read(in_dest.join(name)).unwrap());
            j["key_generation"] = 5.into();
            std::fs::write(claims_5.join(name), serde_json::to_vec_pretty(&j).unwrap()).unwrap();
        }
        assert_eq!(
            backup::describe_backup(&claims_5).unwrap().key_generation,
            5
        );

        let Rotated { report, .. } = rotate(s, &Passphrase::new(P1), t0()).unwrap();
        let mut listed: Vec<(PathBuf, u64)> = report
            .stale_backups
            .iter()
            .map(|b| (b.path.clone(), b.key_generation))
            .collect();
        listed.sort();
        let mut expected = vec![(in_dest, 1), (in_snapshots, 1)];
        expected.sort();
        assert_eq!(listed, expected);
        assert!(
            report
                .stale_backups
                .iter()
                .all(|b| b.backup_created_at == t0())
        );
    }

    /// A copy of the folder `from` and every file in it (one level of folders), at `to`.
    fn copy_folder(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                copy_folder(&entry.path(), &to.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }

    // Added by the stage 1 security review (findings F15 and F28): a vault folder a restore set
    // aside, a whole copy taken before an upgrade and a backup stopped before its final rename
    // all open with the old keys, and rotation listed none of them.
    #[test]
    fn every_older_copy_of_this_vault_is_listed() {
        let (_tmp, paths, s, _rk) = vault_with_two_documents();
        let dest_tmp = tempfile::tempdir().unwrap();
        let dest = dest_tmp.path().join("backups");
        settings::set_backup_destination(s.conn(), &dest).unwrap();
        let in_dest = backup::create(&s, &dest, t0()).unwrap().path;
        let set_aside = paths.snapshots().join("Croesus-replaced-20261201T000001Z");
        copy_folder(paths.root(), &set_aside);
        std::fs::remove_file(set_aside.join("vault.lock")).unwrap();
        // What an interrupted `put` leaves until the next unlock sweeps it, and what the Mac's
        // Finder leaves in a folder it has shown: neither stops the deletion.
        let unswept = format!("{}.age.partial", "0".repeat(32));
        std::fs::write(set_aside.join("vault").join(unswept), b"invented").unwrap();
        std::fs::write(set_aside.join(".DS_Store"), b"").unwrap();
        std::fs::write(set_aside.join("vault").join(".DS_Store"), b"").unwrap();
        let whole = backup::copy_whole(&paths, t0() + time::SignedDuration::seconds(2)).unwrap();
        let finished = backup::create(&s, &dest, t0() + time::SignedDuration::seconds(3))
            .unwrap()
            .path;
        let unfinished = dest.join("Croesus-backup-20261201T000003Z.partial");
        std::fs::rename(&finished, &unfinished).unwrap();

        // A second set-aside folder that holds a file of the owner's: listed, never deleted.
        let with_notes = paths.snapshots().join("Croesus-replaced-20261201T000004Z");
        copy_folder(&set_aside, &with_notes);
        std::fs::write(with_notes.join("notes.txt"), b"invented notes").unwrap();

        let Rotated {
            session, report, ..
        } = rotate(s, &Passphrase::new(P1), t0()).unwrap();
        let listed: Vec<PathBuf> = report
            .stale_backups
            .iter()
            .map(|b| b.path.clone())
            .collect();
        assert_eq!(
            listed,
            [
                in_dest.clone(),
                set_aside.clone(),
                whole.clone(),
                unfinished.clone(),
                with_notes.clone()
            ]
        );
        let kinds: Vec<backup::CopyKind> = report.stale_backups.iter().map(|b| b.kind).collect();
        use backup::CopyKind::*;
        assert_eq!(kinds, [Backup, SetAside, WholeCopy, Unfinished, SetAside]);
        assert!(report.stale_backups.iter().all(|b| b.key_generation == 1));

        let r = session.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        assert!(matches!(
            backup::delete(&session, &r, &with_notes, t0()),
            Err(Error::BackupInvalid {
                reason: "extra_file"
            })
        ));
        assert!(with_notes.join("notes.txt").exists());
        for folder in [&in_dest, &set_aside, &whole, &unfinished] {
            backup::delete(&session, &r, folder, t0()).unwrap();
            assert!(!folder.exists(), "{}", folder.display());
        }
    }
}
