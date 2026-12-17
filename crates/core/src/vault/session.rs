//! An unlocked vault, the proof that the passphrase was just typed again, and the settings
//! that need it (docs/plan.md section 5.4; docs/design.md section 9.2).
//!
//! A `VaultSession` holds the open database, the header it was opened with, the data key and
//! `<root>/vault.lock`. Locking drops all of them: the database is closed first, the keys are
//! wiped, and the lock file is freed last, so another holder can open the vault at once.
//!
//! Changing the passphrase, replacing the recovery key and recovery (`super::recover_at`)
//! replace the header in one pattern (`replace_header`): the log row is written first, then the
//! new header atomically; it is read back and opened with the new secret before the previous
//! copy, which still holds the old wraps, is overwritten. Such a change reports an error only
//! while the old secrets still open the vault.

use std::fmt;
use std::fs;

use time::{OffsetDateTime, SignedDuration};

use super::db;
use super::documents::DocumentStore;
use super::header::{self, Header, HeaderSource};
use super::kdf::derive_key_a;
use super::lockfile::VaultLock;
use super::passphrase::Passphrase;
use super::recovery::RecoveryKey;
use super::secret::{SecretBytes, random_array};
use super::wrap::{aad_passphrase, aad_recovery, derive_key_b, unwrap, wrap};
use super::{VaultId, VaultKind, VaultPaths};
use crate::error::{Error, Result};
use crate::log::{LogCode, record_at};
use crate::settings::{
    self, IDLE_LOCK_MAX_SECONDS, IDLE_LOCK_MIN_SECONDS, IDLE_LOCK_SECONDS_KEY, time_text,
};

/// How long a `Reauth` stays fresh: two minutes.
pub const REAUTH_FRESH_SECONDS: i64 = 120;

/// What the app shows after a passphrase change (docs/design.md section 9.2). The change keeps
/// the data key, so a header from an earlier copy, with the old passphrase, also opens copies
/// of the database made later (said since the stage 1 security review, finding F3).
pub const EARLIER_COPIES_WARNING: &str = "Changing the passphrase does not protect copies of your data made earlier, such as backups or a copy someone has already taken: those still open with the old passphrase. Anyone who has such a copy and the old passphrase can also open copies of your data made later, until the keys are rotated. To protect against that, use Rotate keys and then delete the older backups.";

/// What the app shows after a recovery (`recover`, and a restore with the recovery key that
/// goes on to it), with the new recovery key. Recovery keeps the data key: backups, the copies
/// in `<root>.snapshots` (a restore or an upgrade takes them) and a folder set aside still open
/// with the old passphrase and with the recovery key just used, and so do copies made later
/// with such a header (added by the stage 1 security review, findings F1 and F35).
pub const RECOVERY_WARNING: &str = "Using the recovery key does not protect copies of your data made earlier, such as backups, the copies kept beside the vault folder or a copy someone has already taken: those still open with the old passphrase and with the recovery key you just used. Anyone who has such a copy and either of them can also open copies of your data made later, until the keys are rotated. To protect against that, use Rotate keys and then delete the older backups.";

/// A changed passphrase, and the warning the app must show with it.
#[must_use]
#[derive(Debug)]
pub struct PassphraseChanged {
    pub warning: &'static str,
}

/// What `VaultSession::verify` found: how many documents it checked, and the key generation and
/// header file of the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifyReport {
    pub documents: u32,
    pub key_generation: u64,
    pub header_source: HeaderSource,
}

/// The new secrets a replaced header must open with before the old one is given up: key A of
/// a new passphrase, key B of a new recovery key, or both.
pub(super) struct NewKeys<'a> {
    pub passphrase: Option<&'a SecretBytes<32>>,
    pub recovery: Option<&'a SecretBytes<32>>,
}

/// Steps 2 to 5 of the pattern shared by `change_passphrase`, `replace_recovery_key` and
/// `recover_at` (step 1, the sealed header `next`, is the caller's):
/// 2. the log row `code`, before any file changes, so that a database that cannot be written
///    (a full disk) stops the change with the old header in place. A change that then fails
///    leaves a row for an attempt, which is harmless;
/// 3. `header::write_atomic`, whose rename is the commit;
/// 4. `vault.json` is read again (the file itself, not `header::load`'s fallback) and must open
///    with every key in `keys`, as an unlock would: the wrap opens and the header check fits
///    (`HeaderTampered` if not). This proves the new header before the old one is given up;
/// 5. `header::retire_previous`.
///
/// An error is returned only while `vault.json` holds no header that opens with the new
/// secrets, so that the old ones still open the vault: once the rename has happened, the change
/// is done and its new secret must reach the caller. When `write_atomic` fails, step 4 decides:
/// if the new header opens, only the folder flush after the rename failed and the change goes
/// on; otherwise `write_atomic`'s error is returned. A failure in step 5 is not returned: the
/// next unlock retires the kept copy (`super::header_upkeep`), as after an interruption there.
/// An injected fault stands for the program stopping at its point and is returned as it is.
///
/// Returns the header as the file holds it (times to the whole second).
pub(super) fn replace_header(
    paths: &VaultPaths,
    conn: &rusqlite::Connection,
    next: &Header,
    keys: NewKeys<'_>,
    code: LogCode,
    now: OffsetDateTime,
) -> Result<Header> {
    record_at(conn, code, &[], now)?;
    let written = match header::write_atomic(paths, next) {
        Ok(()) => prove(paths, &keys)?,
        Err(e @ Error::InjectedFault { .. }) => return Err(e),
        Err(e) => prove(paths, &keys).map_err(|_| e)?,
    };
    // Not returned (see above): the change has happened and been proven.
    let _ = header::retire_previous(paths);
    Ok(written)
}

/// Step 4 of `replace_header`: `vault.json` as the file holds it, provided it opens with every
/// key in `keys` and its header check fits.
fn prove(paths: &VaultPaths, keys: &NewKeys<'_>) -> Result<Header> {
    let bytes = fs::read(paths.header()).map_err(|e| Error::Io {
        op: "read_header",
        kind: e.kind(),
    })?;
    let written = Header::from_json(&bytes)?;
    if let Some(key_a) = keys.passphrase {
        let aad = aad_passphrase(
            written.format,
            &written.vault_id,
            written.kind,
            &written.kdf,
            &written.kdf_salt,
        );
        let data_key =
            unwrap(key_a, &written.wrap_passphrase, &aad).ok_or(Error::HeaderTampered)?;
        written.verify_check(&data_key)?;
    }
    if let Some(key_b) = keys.recovery {
        let aad = aad_recovery(
            written.format,
            &written.vault_id,
            written.kind,
            &written.recovery_salt,
        );
        let data_key = unwrap(key_b, &written.wrap_recovery, &aad).ok_or(Error::HeaderTampered)?;
        written.verify_check(&data_key)?;
    }
    Ok(written)
}

/// An unlocked vault. Made only by `create`, `unlock` and `recover`.
pub struct VaultSession {
    // Fields are dropped in this order: the database is closed before the keys are wiped, and
    // the lock is freed last.
    conn: rusqlite::Connection,
    data_key: SecretBytes<32>,
    header: Header,
    header_source: HeaderSource,
    paths: VaultPaths,
    _lock: VaultLock,
}

impl VaultSession {
    /// The session over an open, checked database. The caller holds `lock`.
    pub(super) fn new(
        conn: rusqlite::Connection,
        data_key: SecretBytes<32>,
        header: Header,
        header_source: HeaderSource,
        paths: VaultPaths,
        lock: VaultLock,
    ) -> Self {
        Self {
            conn,
            data_key,
            header,
            header_source,
            paths,
            _lock: lock,
        }
    }

    pub fn conn(&self) -> &rusqlite::Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut rusqlite::Connection {
        &mut self.conn
    }

    pub fn kind(&self) -> VaultKind {
        self.header.kind
    }

    /// `reauth_at` at the present time (docs/plan.md section 5.4 names it without a time).
    pub fn reauth(&self, passphrase: &Passphrase) -> Result<Reauth> {
        self.reauth_at(passphrase, OffsetDateTime::now_utc())
    }

    /// Hashes `passphrase` again with this vault's settings and unwraps the data key with it:
    /// `WrongPassphrase` if it does not open. The proof is fresh for `REAUTH_FRESH_SECONDS`
    /// from `now`.
    pub fn reauth_at(&self, passphrase: &Passphrase, now: OffsetDateTime) -> Result<Reauth> {
        let h = &self.header;
        let key_a = derive_key_a(passphrase, &h.kdf_salt, &h.kdf)?;
        let aad = aad_passphrase(h.format, &h.vault_id, h.kind, &h.kdf, &h.kdf_salt);
        // The unwrapped key is wiped as soon as it is dropped here.
        unwrap(&key_a, &h.wrap_passphrase, &aad).ok_or(Error::WrongPassphrase)?;
        Ok(Reauth {
            vault_id: h.vault_id,
            issued_at: now,
        })
    }

    /// Ends the session: closes the database (an error from closing is ignored, and dropping
    /// the connection closes it again), wipes the data key, then frees `vault.lock`.
    pub fn lock(self) {
        drop(self.close_keeping_lock());
    }

    /// `lock` without the last step: the database is closed and the data key wiped, and the
    /// vault's lock is handed to the caller, so the vault stays held. Rotation closes the old
    /// database this way before it swaps the new folder in (`super::rotate`).
    pub(super) fn close_keeping_lock(self) -> VaultLock {
        let VaultSession {
            conn,
            data_key,
            header,
            header_source: _,
            paths: _,
            _lock: lock,
        } = self;
        drop(conn.close());
        drop(data_key);
        drop(header);
        lock
    }

    pub fn paths(&self) -> &VaultPaths {
        &self.paths
    }

    /// The header this session was opened with, as the file holds it.
    pub(super) fn header(&self) -> &Header {
        &self.header
    }

    /// The data key. Backups sign their manifest and open their database copy with its
    /// sub-keys.
    pub(super) fn data_key(&self) -> &SecretBytes<32> {
        &self.data_key
    }

    pub fn vault_id(&self) -> VaultId {
        self.header.vault_id
    }

    pub fn key_generation(&self) -> u64 {
        self.header.key_generation
    }

    /// Which header file this session was opened with.
    pub fn header_source(&self) -> HeaderSource {
        self.header_source
    }

    /// The vault's documents (docs/plan.md section 5.4).
    pub fn documents(&self) -> DocumentStore<'_> {
        DocumentStore::new(self)
    }

    /// Checks the whole vault, in order: `PRAGMA cipher_integrity_check` and
    /// `PRAGMA foreign_key_check` return no row and `PRAGMA integrity_check` the one row `ok`,
    /// else `Error::Database { code: db::INTEGRITY }`; every setting reads back as `db::open`
    /// set it (`db::verify_settings`); the database holds this vault's identifier and key
    /// generation (`db::check_identity`); every document opens (`DocumentStore::verify_all`).
    /// The page check comes first: it names a page whose check fails in a row, where
    /// `integrity_check` stops at that page with SQLite's own code 11 (seen with SQLCipher
    /// 4.20.0).
    pub fn verify(&self) -> Result<VerifyReport> {
        if !db::pragma_rows(&self.conn, "cipher_integrity_check")?.is_empty()
            || !db::pragma_rows(&self.conn, "foreign_key_check")?.is_empty()
            || db::pragma_rows(&self.conn, "integrity_check")?
                != [rusqlite::types::Value::Text("ok".to_string())]
        {
            return Err(Error::Database {
                code: db::INTEGRITY,
            });
        }
        db::verify_settings(&self.conn)?;
        db::check_identity(
            &self.conn,
            &self.header.vault_id,
            self.header.key_generation,
        )?;
        let documents = self.documents().verify_all()?;
        Ok(VerifyReport {
            documents,
            key_generation: self.header.key_generation,
            header_source: self.header_source,
        })
    }

    /// Sets the idle lock. A value outside `IDLE_LOCK_MIN_SECONDS` to `IDLE_LOCK_MAX_SECONDS`
    /// is `SettingOutOfRange`. A value above the present one needs a `reauth` that passes
    /// `Reauth::check` (`ReauthRequired` without one); a value at or below it needs neither.
    /// A present value that cannot be read (`SettingOutOfRange`) is treated as shorter than any
    /// new value, so replacing it needs a `reauth` too.
    pub fn set_idle_lock_seconds(
        &self,
        seconds: u32,
        reauth: Option<&Reauth>,
        now: OffsetDateTime,
    ) -> Result<()> {
        if !(IDLE_LOCK_MIN_SECONDS..=IDLE_LOCK_MAX_SECONDS).contains(&seconds) {
            return Err(Error::SettingOutOfRange {
                key: IDLE_LOCK_SECONDS_KEY,
            });
        }
        let lengthens = match settings::idle_lock_seconds(&self.conn) {
            Ok(present) => seconds > present,
            Err(Error::SettingOutOfRange { .. }) => true,
            Err(e) => return Err(e),
        };
        if lengthens {
            reauth.ok_or(Error::ReauthRequired)?.check(self, now)?;
        }
        settings::set(&self.conn, IDLE_LOCK_SECONDS_KEY, &seconds.to_string())
    }

    /// Wraps the same data key under `new`, with a new hashing salt and the same hashing
    /// settings, and sets `passphrase_set_at` to `now`. In order: `reauth` must pass
    /// `Reauth::check`; `new` must reach the strength floor; `now` must have an RFC 3339 form;
    /// then `replace_header`, logged as `vault.passphrase_changed`. The key generation and the
    /// recovery key do not change. Copies made earlier still open with the old passphrase,
    /// which the returned warning says.
    pub fn change_passphrase(
        &mut self,
        reauth: &Reauth,
        new: &Passphrase,
        now: OffsetDateTime,
    ) -> Result<PassphraseChanged> {
        reauth.check(self, now)?;
        new.check_strength()?;
        time_text(now)?;

        let mut next = self.header.clone();
        next.kdf_salt = random_array()?;
        let key_a = derive_key_a(new, &next.kdf_salt, &next.kdf)?;
        next.wrap_passphrase = wrap(
            &key_a,
            &self.data_key,
            &aad_passphrase(
                next.format,
                &next.vault_id,
                next.kind,
                &next.kdf,
                &next.kdf_salt,
            ),
        )?;
        next.passphrase_set_at = now;
        next.seal(&self.data_key);

        self.replace_header(
            &next,
            NewKeys {
                passphrase: Some(&key_a),
                recovery: None,
            },
            LogCode::PassphraseChanged,
            now,
        )?;
        Ok(PassphraseChanged {
            warning: EARLIER_COPIES_WARNING,
        })
    }

    /// Issues a new recovery key: a new recovery salt and the same data key wrapped under the
    /// new key B. In order: `reauth` must pass `Reauth::check`; `now` must have an RFC 3339
    /// form; then `replace_header`, logged as `vault.recovery_key_replaced`. The old recovery
    /// key no longer opens the vault; the passphrase and the key generation do not change.
    pub fn replace_recovery_key(
        &mut self,
        reauth: &Reauth,
        now: OffsetDateTime,
    ) -> Result<RecoveryKey> {
        reauth.check(self, now)?;
        time_text(now)?;

        let recovery_key = RecoveryKey::generate()?;
        let mut next = self.header.clone();
        next.recovery_salt = random_array()?;
        let key_b = derive_key_b(recovery_key.expose(), &next.recovery_salt);
        next.wrap_recovery = wrap(
            &key_b,
            &self.data_key,
            &aad_recovery(next.format, &next.vault_id, next.kind, &next.recovery_salt),
        )?;
        next.seal(&self.data_key);

        self.replace_header(
            &next,
            NewKeys {
                passphrase: None,
                recovery: Some(&key_b),
            },
            LogCode::RecoveryKeyReplaced,
            now,
        )?;
        Ok(recovery_key)
    }

    /// `replace_header` for this session. On success the session holds the new header. On
    /// failure the file holds the old header, unless the new one failed its proof or an
    /// injected fault stood for an interruption after the rename; so the session takes the
    /// header the next unlock would load, provided it fits this session's data key, and
    /// `reauth` then asks for the passphrase the file holds.
    fn replace_header(
        &mut self,
        next: &Header,
        keys: NewKeys<'_>,
        code: LogCode,
        now: OffsetDateTime,
    ) -> Result<()> {
        match replace_header(&self.paths, &self.conn, next, keys, code, now) {
            Ok(written) => {
                self.header = written;
                Ok(())
            }
            Err(e) => {
                if let Ok((found, _)) = header::load(&self.paths)
                    && found.vault_id == self.header.vault_id
                    && found.verify_check(&self.data_key).is_ok()
                {
                    self.header = found;
                }
                Err(e)
            }
        }
    }
}

/// Prints the vault's identifier, kind, key generation and header source; never a key.
impl fmt::Debug for VaultSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultSession")
            .field("vault_id", &self.header.vault_id)
            .field("kind", &self.header.kind)
            .field("key_generation", &self.header.key_generation)
            .field("header_source", &self.header_source)
            .finish_non_exhaustive()
    }
}

/// A short-lived proof that the passphrase of one vault was just typed again. Not `Clone`;
/// only `VaultSession::reauth_at` makes one.
#[derive(Debug)]
pub struct Reauth {
    vault_id: VaultId,
    issued_at: OffsetDateTime,
}

impl Reauth {
    /// `ReauthExpired` unless this proof was made for the vault of `session` and
    /// `0 <= now - issued_at <= REAUTH_FRESH_SECONDS` seconds.
    pub(crate) fn check(&self, session: &VaultSession, now: OffsetDateTime) -> Result<()> {
        let age = now - self.issued_at;
        if self.vault_id == session.vault_id()
            && age >= SignedDuration::ZERO
            && age <= SignedDuration::seconds(REAUTH_FRESH_SECONDS)
        {
            Ok(())
        } else {
            Err(Error::ReauthExpired)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use crate::error::Error;
    use crate::settings;
    use crate::vault::testkit::*;
    use crate::vault::*;

    /// `root` of the test conventions (a path inside a new temporary folder that does not
    /// exist yet) and its `paths`.
    fn fresh() -> (tempfile::TempDir, PathBuf, VaultPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let paths = VaultPaths::new(&root);
        (tmp, root, paths)
    }

    /// `create_at` with `passphrase`, an invented vault at the floor, at `t0()`.
    fn create_with(
        paths: &VaultPaths,
        passphrase: &str,
    ) -> crate::error::Result<(VaultSession, RecoveryKey)> {
        create_at(
            paths,
            &Passphrase::new(passphrase),
            VaultKind::Invented,
            KdfParams::FLOOR,
            t0(),
        )
    }

    /// Sets the JSON leaf at `pointer` of `vault.json` to `value`.
    fn edit_header(paths: &VaultPaths, pointer: &str, value: serde_json::Value) {
        let mut j: serde_json::Value =
            serde_json::from_slice(&std::fs::read(paths.header()).unwrap()).unwrap();
        *j.pointer_mut(pointer).unwrap() = value;
        std::fs::write(paths.header(), serde_json::to_vec_pretty(&j).unwrap()).unwrap();
    }

    /// Lower-case hex digits only, at least one.
    fn is_hex(s: &str) -> bool {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    /// The one change of `code_after_edit`: hex text, the first digit becomes '0', or '1' if
    /// it was '0'; a number, +1; a time, `…00:00:00Z` becomes `…00:00:01Z`; other text gains
    /// an "x".
    fn changed(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Number(n) => (n.as_u64().unwrap() + 1).into(),
            serde_json::Value::String(s) if s.ends_with("T00:00:00Z") => {
                format!("{}01Z", &s[..s.len() - 3]).into()
            }
            serde_json::Value::String(s) if is_hex(s) => {
                let first = if s.starts_with('0') { '1' } else { '0' };
                format!("{first}{}", &s[1..]).into()
            }
            serde_json::Value::String(s) => format!("{s}x").into(),
            other => panic!("not a leaf: {other}"),
        }
    }

    /// The JSON pointers of every leaf under `value`.
    fn every_leaf_pointer(value: &serde_json::Value) -> Vec<String> {
        let Some(map) = value.as_object() else {
            return vec![String::new()];
        };
        map.iter()
            .flat_map(|(key, child)| {
                every_leaf_pointer(child)
                    .into_iter()
                    .map(move |below| format!("/{key}{below}"))
            })
            .collect()
    }

    /// `Debug` prints the vault id, kind, key generation and header source, and no key (plan
    /// task 1.6b; stage 1 security review, finding F11).
    #[test]
    fn debug_prints_no_key() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let text = format!("{s:?}");
        assert_eq!(
            text,
            format!(
                "VaultSession {{ vault_id: {:?}, kind: Invented, key_generation: 1, \
                 header_source: Current, .. }}",
                s.vault_id()
            )
        );
        let database_key = crate::vault::wrap::subkey(
            s.data_key(),
            &s.vault_id(),
            crate::vault::wrap::Purpose::Database,
        );
        for key in [s.data_key().expose(), database_key.expose()] {
            assert!(!text.contains(&crate::vault::secret::to_hex(key)));
            assert!(!text.contains(&format!("{key:?}")));
        }
    }

    #[test]
    fn create_then_unlock_round_trip() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        assert_eq!(
            (s.kind(), s.key_generation(), s.header_source()),
            (VaultKind::Invented, 1, HeaderSource::Current)
        );
        s.lock();
        assert_private(&root);
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(
            s.conn()
                .query_row(
                    "SELECT value FROM vault_meta WHERE key = 'key_generation'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "1"
        );
        assert_eq!(
            s.conn()
                .query_row(
                    "SELECT count(*) FROM secrets WHERE name = 'document-key' AND typeof(value) = 'blob'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        assert!(paths.documents().is_dir());
        assert_eq!(peek(&paths).unwrap().vault_id, s.vault_id());
        assert_private(&root);
    }

    #[test]
    fn wrong_passphrase_fails() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.lock();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P2), t0()),
            Err(Error::WrongPassphrase)
        ));
    }

    #[test]
    fn unlock_accepts_the_other_keyboard_form() {
        let (_tmp, _root, paths) = fresh();
        let (s, _rk) =
            create_with(&paths, "cr\u{e8}me br\u{fb}l\u{e9}e fa\u{e7}ade na\u{ef}ve").unwrap();
        s.lock();
        unlock_at(
            &paths,
            &Passphrase::new("cre\u{300}me bru\u{302}le\u{301}e fac\u{327}ade nai\u{308}ve"),
            t0(),
        )
        .unwrap();
    }

    #[test]
    fn second_holder_is_refused() {
        let (_tmp, root, paths) = fresh();
        let (s, _) = new_vault(&root);
        std::fs::write(paths.header_new(), b"left by a header write in progress").unwrap();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::InUse)
        ));
        // The refused program changed nothing.
        assert_eq!(
            std::fs::read(paths.header_new()).unwrap(),
            b"left by a header write in progress"
        );
        s.lock();
        unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert!(!paths.header_new().exists());
    }

    #[test]
    fn unlock_of_a_missing_or_empty_folder_creates_nothing() {
        let (_tmp, root, paths) = fresh();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::NotFound)
        ));
        assert!(!paths.sibling(".swap.lock").exists());
        std::fs::create_dir(&root).unwrap();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::NotFound)
        ));
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        // Added by the review of tasks 1.5a to 1.6c: nothing beside an empty folder either.
        assert!(!paths.sibling(".swap.lock").exists());
    }

    #[test]
    fn create_after_a_failed_unlock_of_an_empty_folder() {
        let (_tmp, root, paths) = fresh();
        std::fs::create_dir(&root).unwrap();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::NotFound)
        ));
        std::fs::write(root.join("vault.lock"), b"").unwrap();
        std::fs::write(root.join(".DS_Store"), b"").unwrap();
        let (s, _rk) = create_with(&paths, P1).unwrap();
        s.lock();
        unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_build_refuses_real_vaults() {
        let (_tmp, root, paths) = fresh();
        assert!(matches!(
            create_at(
                &paths,
                &Passphrase::new(P1),
                VaultKind::Real,
                KdfParams::FLOOR,
                t0()
            ),
            Err(Error::RealVaultInDevBuild)
        ));
        assert!(!paths.root().exists());
        let (s, _rk) = new_vault(&root);
        s.lock();
        edit_header(&paths, "/kind", "real".into());
        let staged = paths.sibling(".rotating");
        std::fs::create_dir(&staged).unwrap();
        std::fs::write(staged.join("g"), b"new").unwrap();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::RealVaultInDevBuild)
        ));
        assert!(staged.join("g").exists());

        // Added by the review of tasks 1.5a to 1.6c: create reads the kind before its repair
        // too. A real vault in <root>.old beside an absent root, then beside an invented vault
        // staged in its place and not committed: nothing is moved and no swap lock is made.
        let real = Header {
            kind: VaultKind::Real,
            ..k_header()
        }
        .to_json();
        for staged_in_place in [false, true] {
            let (_tmp, root, paths) = fresh();
            let old = paths.sibling(".old");
            std::fs::create_dir(&old).unwrap();
            std::fs::write(old.join("vault.json"), &real).unwrap();
            if staged_in_place {
                std::fs::create_dir(&root).unwrap();
                std::fs::write(paths.header(), k_header().to_json()).unwrap();
                std::fs::write(root.join("COMPLETE"), b"").unwrap();
            }
            assert!(
                matches!(create_with(&paths, P1), Err(Error::RealVaultInDevBuild)),
                "{staged_in_place}"
            );
            assert_eq!(std::fs::read(old.join("vault.json")).unwrap(), real);
            assert_eq!(std::fs::read_dir(&old).unwrap().count(), 1);
            if staged_in_place {
                assert_eq!(std::fs::read(paths.header()).unwrap(), k_header().to_json());
                assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
            } else {
                assert!(!root.exists());
            }
            assert!(!paths.sibling(".swap.lock").exists(), "{staged_in_place}");
        }
    }

    #[test]
    fn create_refuses_weak_passphrase_existing_vault_and_non_empty_folder() {
        let (_tmp, root, paths) = fresh();
        assert!(matches!(
            create_with(&paths, "olive kettle dragon"),
            Err(Error::PassphraseTooWeak)
        ));
        assert!(!root.exists());
        let (_s, _rk) = new_vault(&root);
        assert!(matches!(create_with(&paths, P1), Err(Error::AlreadyExists)));

        let (_tmp, root, paths) = fresh();
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("g"), b"stray").unwrap();
        assert!(matches!(
            create_with(&paths, P1),
            Err(Error::FolderNotEmpty)
        ));
        assert_eq!(std::fs::read(root.join("g")).unwrap(), b"stray");
    }

    #[test]
    fn any_changed_header_field_makes_unlock_fail() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.lock();
        let original = std::fs::read(paths.header()).unwrap();
        let code_after_edit = |pointer: &str| -> &'static str {
            std::fs::write(paths.header(), &original).unwrap();
            let mut j: serde_json::Value = serde_json::from_slice(&original).unwrap();
            let leaf = j.pointer_mut(pointer).unwrap();
            *leaf = changed(leaf);
            std::fs::write(paths.header(), serde_json::to_vec_pretty(&j).unwrap()).unwrap();
            match unlock_at(&paths, &Passphrase::new(P1), t0()) {
                Ok(_) => panic!("{pointer}: unlock succeeded"),
                Err(e) => e.code(),
            }
        };
        for p in [
            "/vault_id",
            "/kdf/salt",
            "/kdf/passes",
            "/wraps/passphrase/nonce",
            "/wraps/passphrase/ciphertext",
        ] {
            assert_eq!(code_after_edit(p), "vault.wrong_passphrase", "{p}");
        }
        for p in [
            "/key_generation",
            "/created_at",
            "/passphrase_set_at",
            "/recovery/salt",
            "/wraps/recovery/nonce",
            "/wraps/recovery/ciphertext",
            "/database/cipher_version",
            "/header_check",
        ] {
            assert_eq!(code_after_edit(p), "vault.header_tampered", "{p}");
        }
        // Every single edit of any of the 30 leaves makes unlock fail.
        let leaves = every_leaf_pointer(&serde_json::from_slice(&original).unwrap());
        assert_eq!(leaves.len(), 30);
        for p in leaves {
            code_after_edit(&p);
        }
    }

    #[test]
    fn hashing_settings_below_the_floor_are_refused_before_hashing() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.lock();
        edit_header(&paths, "/kdf/memory_kib", 1024.into());
        let started = Instant::now();
        let result = unlock_at(&paths, &Passphrase::new(P1), t0());
        let took = started.elapsed();
        assert_eq!(result.err().unwrap().code(), "vault.kdf_out_of_range");
        assert!(took < Duration::from_millis(50), "{took:?}");
    }

    #[test]
    fn header_from_another_vault_is_refused() {
        let (_tmp, root, paths) = fresh();
        let (_tmp_other, _other_root, other) = fresh();
        let (a, _) = new_vault(&root);
        a.lock();
        let (b, _) = create_with(&other, P2).unwrap();
        b.lock();
        std::fs::copy(other.header(), paths.header()).unwrap();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P2), t0()),
            Err(Error::HeaderDatabaseMismatch)
        ));
    }

    #[test]
    fn unlock_from_the_previous_copy_rewrites_the_header() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.lock();
        std::fs::copy(paths.header(), paths.header_prev()).unwrap();
        let bytes = std::fs::read(paths.header()).unwrap();
        std::fs::write(paths.header(), &bytes[..10]).unwrap();
        let s = unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(s.header_source(), HeaderSource::Previous);
        s.lock();
        assert_eq!(
            std::fs::read(paths.header()).unwrap(),
            std::fs::read(paths.header_prev()).unwrap()
        );
        assert_eq!(
            unlock_at(&paths, &Passphrase::new(P1), t0())
                .unwrap()
                .header_source(),
            HeaderSource::Current
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn interrupted_create_leaves_no_vault_or_a_whole_one() {
        for point in [
            "create.staged_built",
            "swap.marker_written",
            "swap.old_renamed",
        ] {
            let (_tmp, _root, paths) = fresh();
            fault::arm(point);
            assert!(
                matches!(create_with(&paths, P1), Err(Error::InjectedFault { point: p }) if p == point),
                "{point}"
            );
            assert!(
                matches!(
                    unlock_at(&paths, &Passphrase::new(P1), t0()),
                    Err(Error::NotFound)
                ),
                "{point}"
            );
            create_with(&paths, P1).unwrap();
        }
        for point in ["swap.new_renamed", "swap.committed"] {
            let (_tmp, _root, paths) = fresh();
            fault::arm(point);
            assert!(
                matches!(create_with(&paths, P1), Err(Error::InjectedFault { point: p }) if p == point),
                "{point}"
            );
            // The vault is whole.
            unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
        }
    }

    #[test]
    fn reauth_is_fresh_for_120_seconds() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        r.check(&s, t0() + time::SignedDuration::seconds(120))
            .unwrap();
        assert!(matches!(
            r.check(&s, t0() + time::SignedDuration::seconds(121)),
            Err(Error::ReauthExpired)
        ));
        assert!(matches!(
            r.check(&s, t0() - time::SignedDuration::seconds(1)),
            Err(Error::ReauthExpired)
        ));
        assert!(matches!(
            s.reauth_at(&Passphrase::new(P2), t0()),
            Err(Error::WrongPassphrase)
        ));
    }

    #[test]
    fn idle_lock_is_shortened_freely_and_lengthened_only_with_reauth() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        s.set_idle_lock_seconds(120, None, t0()).unwrap();
        assert!(matches!(
            s.set_idle_lock_seconds(600, None, t0()),
            Err(Error::ReauthRequired)
        ));
        s.set_idle_lock_seconds(600, Some(&r), t0()).unwrap();
        assert_eq!(settings::idle_lock_seconds(s.conn()).unwrap(), 600);
        for bad in [59, 1801] {
            assert!(matches!(
                s.set_idle_lock_seconds(bad, Some(&r), t0()),
                Err(Error::SettingOutOfRange {
                    key: "idle_lock_seconds"
                })
            ));
        }
    }

    // Not in the plan's list: a choice the plan left open (note 0010). A stored value that
    // cannot be read is replaced only with a fresh reauthentication, as if the new value
    // were longer.
    #[test]
    fn an_unreadable_idle_lock_is_replaced_only_with_reauth() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        settings::set(s.conn(), "idle_lock_seconds", "9999").unwrap();
        assert!(matches!(
            s.set_idle_lock_seconds(120, None, t0()),
            Err(Error::ReauthRequired)
        ));
        s.set_idle_lock_seconds(120, Some(&r), t0()).unwrap();
        assert_eq!(settings::idle_lock_seconds(s.conn()).unwrap(), 120);
    }

    // Not in the plan's list: a choice the plan left open (note 0010). A header without its
    // database does not open, and unlock does not make an empty database in its place.
    #[test]
    fn unlock_with_a_missing_database_creates_nothing() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.lock();
        std::fs::remove_file(paths.database()).unwrap();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::HeaderDatabaseMismatch)
        ));
        assert!(!paths.database().exists());
    }

    // Not in the plan's list: pins "same vault" in `Reauth::check`.
    #[test]
    fn reauth_from_another_vault_is_refused() {
        let (_tmp, root, _paths) = fresh();
        let (_tmp_other, other_root, _other) = fresh();
        let (a, _) = new_vault(&root);
        let (b, _) = new_vault(&other_root);
        let r = a.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        r.check(&a, t0()).unwrap();
        assert!(matches!(r.check(&b, t0()), Err(Error::ReauthExpired)));
        assert!(matches!(
            b.set_idle_lock_seconds(600, Some(&r), t0()),
            Err(Error::ReauthExpired)
        ));
    }

    #[test]
    fn recovery_forces_a_new_passphrase_and_a_new_recovery_key() {
        let (_tmp, root, paths) = fresh();
        let (s, rk) = new_vault(&root);
        s.lock();
        let t1 = t0() + time::SignedDuration::hours(1);
        let (s, rk2) = recover_at(&paths, &rk, &Passphrase::new(P2), t1).unwrap();
        assert_eq!(s.key_generation(), 1);
        s.lock();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t1),
            Err(Error::WrongPassphrase)
        ));
        unlock_at(&paths, &Passphrase::new(P2), t1).unwrap().lock();
        assert!(matches!(
            test_recovery_key(&paths, &rk),
            Err(Error::WrongRecoveryKey)
        ));
        test_recovery_key(&paths, &rk2).unwrap();
        assert_eq!(peek(&paths).unwrap().passphrase_set_at, t1);
        // The header that still held the old wraps is gone.
        assert_eq!(
            std::fs::read(paths.header()).unwrap(),
            std::fs::read(paths.header_prev()).unwrap()
        );
    }

    /// Everything under `dir`, at any depth, links not followed: each entry's path, its kind and
    /// mode, the SHA-256 of a file's bytes, and with `times` its modification and change times.
    /// A folder's times change when an entry is made or removed in it, and a file's change time
    /// when its mode is set, even to the same value (as taking a lock does).
    fn everything_under(
        dir: &std::path::Path,
        times: bool,
    ) -> std::collections::BTreeMap<PathBuf, String> {
        use sha2::Digest;
        use std::os::unix::fs::MetadataExt;
        let mut found = std::collections::BTreeMap::new();
        let mut folders = vec![dir.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let meta = std::fs::symlink_metadata(&folder).unwrap();
            let stamp = |meta: &std::fs::Metadata| {
                let kind = format!("{:?} {:o}", meta.file_type(), meta.mode());
                if !times {
                    return kind;
                }
                format!(
                    "{kind} {}.{} {}.{}",
                    meta.mtime(),
                    meta.mtime_nsec(),
                    meta.ctime(),
                    meta.ctime_nsec()
                )
            };
            found.insert(folder.clone(), stamp(&meta));
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                let meta = std::fs::symlink_metadata(&path).unwrap();
                if meta.is_dir() {
                    folders.push(path);
                } else {
                    let hash = if meta.is_file() {
                        crate::vault::secret::to_hex(&sha2::Sha256::digest(
                            std::fs::read(&path).unwrap(),
                        ))
                    } else {
                        String::new()
                    };
                    found.insert(path, format!("{} {hash}", stamp(&meta)));
                }
            }
        }
        found
    }

    // Changed by the stage 1 security review (finding F24): it compared only `vault.json`, so a
    // lock file made beside the vault, or another file rewritten, went unnoticed. It now compares
    // every entry in the folder that holds the vault, its siblings included, for a right and a
    // well-formed wrong key, with a session open and without.
    #[test]
    fn test_recovery_key_changes_nothing() {
        let (tmp, root, paths) = fresh();
        // Works while a session is open.
        let (s, rk) = new_vault(&root);
        let wrong = RecoveryKey::generate().unwrap();
        // Left by `create`; removed so that a program that took the swap lock would make it.
        std::fs::remove_file(paths.sibling(".swap.lock")).unwrap();
        let before = everything_under(tmp.path(), true);
        test_recovery_key(&paths, &rk).unwrap();
        assert!(matches!(
            test_recovery_key(&paths, &wrong),
            Err(Error::WrongRecoveryKey)
        ));
        assert_eq!(everything_under(tmp.path(), true), before);
        s.lock();
        let before = everything_under(tmp.path(), true);
        test_recovery_key(&paths, &rk).unwrap();
        assert!(matches!(
            test_recovery_key(&paths, &wrong),
            Err(Error::WrongRecoveryKey)
        ));
        assert_eq!(everything_under(tmp.path(), true), before);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn test_recovery_key_refuses_a_real_vault_in_a_debug_build() {
        let (_tmp, root, paths) = fresh();
        let (s, rk) = new_vault(&root);
        s.lock();
        edit_header(&paths, "/kind", "real".into());
        assert!(matches!(
            test_recovery_key(&paths, &rk),
            Err(Error::RealVaultInDevBuild)
        ));
    }

    // Added by the stage 1 security review (finding F2): only unlock and a restore with the
    // passphrase were tested against an edited header, so the header check on the recovery
    // paths could be removed without a test failing. `created_at` and `kdf.passes` are fields
    // the recovery wrap does not bind: only the header check finds them changed.
    #[test]
    fn recovery_paths_refuse_a_tampered_header() {
        let (tmp, root, paths) = fresh();
        let (s, rk) = new_vault(&root);
        let dest = tmp.path().join("backups");
        let backup = backup::create(&s, &dest, t0()).unwrap().path;
        s.lock();
        let backup_paths = VaultPaths::new(&backup);
        let other = VaultPaths::new(tmp.path().join("other"));
        let edits: [(&str, serde_json::Value); 2] = [
            ("/created_at", "2026-12-01T00:00:01Z".into()),
            ("/kdf/passes", 4.into()),
        ];
        for (pointer, value) in edits {
            let header = std::fs::read(paths.header()).unwrap();
            edit_header(&paths, pointer, value.clone());
            assert!(
                matches!(test_recovery_key(&paths, &rk), Err(Error::HeaderTampered)),
                "{pointer}"
            );
            assert!(
                matches!(
                    recover_at(&paths, &rk, &Passphrase::new(P2), t0()),
                    Err(Error::HeaderTampered)
                ),
                "{pointer}"
            );
            std::fs::write(paths.header(), header).unwrap();

            let header = std::fs::read(backup_paths.header()).unwrap();
            edit_header(&backup_paths, pointer, value);
            let restored =
                backup::restore(&backup, &other, backup::Credential::RecoveryKey(&rk), t0());
            assert!(
                matches!(restored, Err(Error::HeaderTampered)),
                "{pointer}: {restored:?}"
            );
            assert!(!other.root().exists());
            std::fs::write(backup_paths.header(), header).unwrap();
        }
        test_recovery_key(&paths, &rk).unwrap();
    }

    #[test]
    fn a_well_formed_but_wrong_recovery_key_fails_at_unwrap() {
        let (tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.lock();
        // Added by the stage 1 security review (finding F24): no file changes, but for the
        // operating-system locks `recover_at` takes on the lock files that are already there.
        let before = everything_under(tmp.path(), false);
        assert!(matches!(
            recover_at(
                &paths,
                &RecoveryKey::generate().unwrap(),
                &Passphrase::new(P2),
                t0()
            ),
            Err(Error::WrongRecoveryKey)
        ));
        assert_eq!(everything_under(tmp.path(), false), before);
    }

    #[test]
    fn change_passphrase_rewraps_the_same_data_key() {
        let (_tmp, root, paths) = fresh();
        let (mut s, rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let done = s.change_passphrase(&r, &Passphrase::new(P2), t0()).unwrap();
        assert_eq!(done.warning, EARLIER_COPIES_WARNING);
        assert_eq!(s.key_generation(), 1);
        s.lock();
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::WrongPassphrase)
        ));
        unlock_at(&paths, &Passphrase::new(P2), t0()).unwrap();
        assert_eq!(
            std::fs::read(paths.header()).unwrap(),
            std::fs::read(paths.header_prev()).unwrap()
        );
        test_recovery_key(&paths, &rk).unwrap();
    }

    // Added by the stage 1 security review (finding F3): a passphrase change keeps the data key,
    // so a header copied before it opens, with the old passphrase, a database copied after it;
    // the warning spoke only of copies made earlier.
    #[test]
    fn an_earlier_header_opens_copies_made_later_and_the_warning_says_so() {
        let (tmp, root, paths) = fresh();
        let (mut s, _rk) = new_vault(&root);
        let earlier = VaultPaths::new(tmp.path().join("earlier"));
        std::fs::create_dir(earlier.root()).unwrap();
        std::fs::copy(paths.header(), earlier.header()).unwrap();
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let _done = s.change_passphrase(&r, &Passphrase::new(P2), t0()).unwrap();
        settings::set(s.conn(), "after", "1").unwrap();
        s.lock();
        std::fs::copy(paths.database(), earlier.database()).unwrap();
        let old = unlock_at(&earlier, &Passphrase::new(P1), t0()).unwrap();
        assert_eq!(
            settings::get(old.conn(), "after").unwrap().as_deref(),
            Some("1")
        );
        old.lock();
        assert!(
            EARLIER_COPIES_WARNING.contains("copies of your data made later"),
            "{EARLIER_COPIES_WARNING}"
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn change_passphrase_interrupted_leaves_old_or_new() {
        for (point, works) in [
            ("header.new_written", P1),
            ("header.prev_copied", P1),
            ("header.renamed", P2),
        ] {
            let other = if works == P1 { P2 } else { P1 };
            let (_tmp, root, paths) = fresh();
            let (mut s, _rk) = new_vault(&root);
            let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
            fault::arm(point);
            assert!(
                matches!(
                    s.change_passphrase(&r, &Passphrase::new(P2), t0()),
                    Err(Error::InjectedFault { point: p }) if p == point
                ),
                "{point}"
            );
            s.lock();
            assert!(
                matches!(
                    unlock_at(&paths, &Passphrase::new(other), t0()),
                    Err(Error::WrongPassphrase)
                ),
                "{point}"
            );
            unlock_at(&paths, &Passphrase::new(works), t0()).unwrap();
            if paths.header_prev().exists() {
                assert_eq!(
                    std::fs::read(paths.header_prev()).unwrap(),
                    std::fs::read(paths.header()).unwrap(),
                    "{point}"
                );
            }
        }
    }

    #[test]
    fn replace_recovery_key_invalidates_the_old_one() {
        let (_tmp, root, paths) = fresh();
        let (mut s, rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let rk2 = s.replace_recovery_key(&r, t0()).unwrap();
        test_recovery_key(&paths, &rk2).unwrap();
        assert!(matches!(
            test_recovery_key(&paths, &rk),
            Err(Error::WrongRecoveryKey)
        ));
    }

    #[test]
    fn sensitive_changes_need_a_fresh_reauth() {
        let (_tmp, root, _paths) = fresh();
        let (mut s, _rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let late = t0() + time::SignedDuration::seconds(121);
        assert!(matches!(
            s.change_passphrase(&r, &Passphrase::new(P2), late),
            Err(Error::ReauthExpired)
        ));
        assert!(matches!(
            s.replace_recovery_key(&r, late),
            Err(Error::ReauthExpired)
        ));
    }

    #[test]
    fn weak_new_passphrase_is_refused() {
        let (_tmp, root, paths) = fresh();
        let (mut s, rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        assert!(matches!(
            s.change_passphrase(&r, &Passphrase::new("olive kettle dragon"), t0()),
            Err(Error::PassphraseTooWeak)
        ));
        s.lock();
        assert!(matches!(
            recover_at(&paths, &rk, &Passphrase::new("olive kettle dragon"), t0()),
            Err(Error::PassphraseTooWeak)
        ));
        unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
    }

    #[test]
    fn error_text_never_contains_a_marker() {
        let (tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.lock();
        let mut errors = vec![
            unlock_at(
                &paths,
                &Passphrase::new("CANARY-7QX2M9KA is not the passphrase"),
                t0(),
            )
            .unwrap_err(),
        ];
        errors.push(RecoveryKey::parse("CANARY-K3W8ZP5T").unwrap_err());
        errors.push(
            unlock_at(
                &VaultPaths::new(tmp.path().join("CANARY-R6N1YD4H")),
                &Passphrase::new(P1),
                t0(),
            )
            .unwrap_err(),
        );
        let mut k: serde_json::Value =
            serde_json::from_slice(include_bytes!("testdata/header-k.json")).unwrap();
        k["kind"] = "CANARY-B9F2XJ7C".into();
        errors.push(Header::from_json(&serde_json::to_vec_pretty(&k).unwrap()).unwrap_err());
        let (_tmp_other, other_root, other) = fresh();
        std::fs::create_dir(&other_root).unwrap();
        std::fs::write(other_root.join("CANARY-7QX2M9KA.txt"), b"invented").unwrap();
        errors.push(create_with(&other, P1).unwrap_err());
        for e in errors {
            assert!(!e.to_string().contains("CANARY"), "{}", e.code());
            assert!(!format!("{e:?}").contains("CANARY"), "{}", e.code());
        }
    }

    /// Cuts `vault.json` down to its first 10 bytes, so that `header::load` falls back to
    /// `vault.json.prev`.
    fn damage_header(paths: &VaultPaths) {
        let bytes = std::fs::read(paths.header()).unwrap();
        std::fs::write(paths.header(), &bytes[..10]).unwrap();
    }

    // Not in the plan's list: decision 11 holds as soon as each change returns, not only once
    // the next unlock has retired the kept copy. Also pins a choice the plan left open
    // (note 0010): a recovery reports the file its header was first loaded from.
    #[test]
    fn a_damaged_header_does_not_bring_back_the_old_secrets() {
        let (_tmp, root, paths) = fresh();
        let (mut s, rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let done = s.change_passphrase(&r, &Passphrase::new(P2), t0()).unwrap();
        assert_eq!(done.warning, EARLIER_COPIES_WARNING);
        let rk2 = s.replace_recovery_key(&r, t0()).unwrap();
        s.lock();
        damage_header(&paths);
        assert!(matches!(
            test_recovery_key(&paths, &rk),
            Err(Error::WrongRecoveryKey)
        ));
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P1), t0()),
            Err(Error::WrongPassphrase)
        ));
        let (s, rk3) = recover_at(&paths, &rk2, &Passphrase::new(P3), t0()).unwrap();
        assert_eq!(s.header_source(), HeaderSource::Previous);
        s.lock();
        damage_header(&paths);
        assert!(matches!(
            test_recovery_key(&paths, &rk2),
            Err(Error::WrongRecoveryKey)
        ));
        assert!(matches!(
            unlock_at(&paths, &Passphrase::new(P2), t0()),
            Err(Error::WrongPassphrase)
        ));
        test_recovery_key(&paths, &rk3).unwrap();
        assert_eq!(
            unlock_at(&paths, &Passphrase::new(P3), t0())
                .unwrap()
                .header_source(),
            HeaderSource::Previous
        );
        assert_private(&root);
    }

    // Not in the plan's list: a choice the plan left open (note 0010). After a failed change
    // the session follows the header on disk, old or new, so that a reauthentication asks for
    // the passphrase the next unlock will ask for.
    #[cfg(debug_assertions)]
    #[test]
    fn after_a_failed_change_the_session_follows_the_header_on_disk() {
        for (point, works, refused) in [("header.new_written", P1, P2), ("header.renamed", P2, P1)]
        {
            let (_tmp, root, _paths) = fresh();
            let (mut s, _rk) = new_vault(&root);
            let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
            fault::arm(point);
            assert!(
                matches!(
                    s.change_passphrase(&r, &Passphrase::new(P2), t0()),
                    Err(Error::InjectedFault { point: p }) if p == point
                ),
                "{point}"
            );
            s.reauth_at(&Passphrase::new(works), t0()).unwrap();
            assert!(
                matches!(
                    s.reauth_at(&Passphrase::new(refused), t0()),
                    Err(Error::WrongPassphrase)
                ),
                "{point}"
            );
        }
    }

    // Not in the plan's list: a choice the plan left open (note 0010). A time with no RFC 3339
    // form is refused before anything is written, as in `create_at`, never the panic in the
    // header's own time formatting.
    #[test]
    fn a_time_with_no_rfc_3339_form_changes_nothing() {
        let (_tmp, root, paths) = fresh();
        let (mut s, rk) = new_vault(&root);
        let before = std::fs::read(paths.header()).unwrap();
        let year_minus_one = time::Date::from_calendar_date(-1, time::Month::January, 1)
            .unwrap()
            .midnight()
            .assume_utc();
        let r = s.reauth_at(&Passphrase::new(P1), year_minus_one).unwrap();
        let refused =
            |result: crate::error::Result<()>| matches!(result, Err(Error::Io { op: "time", .. }));
        assert!(refused(
            s.change_passphrase(&r, &Passphrase::new(P2), year_minus_one)
                .map(drop)
        ));
        assert!(refused(
            s.replace_recovery_key(&r, year_minus_one).map(drop)
        ));
        s.lock();
        assert!(refused(
            recover_at(&paths, &rk, &Passphrase::new(P2), year_minus_one).map(drop)
        ));
        assert_eq!(std::fs::read(paths.header()).unwrap(), before);
        assert!(!paths.header_prev().exists());
        unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
    }

    // Added by the review of tasks 1.5a to 1.6c. A change reports an error only while the old
    // secrets still open the vault. A log row that cannot be written (a full disk, here a
    // read-only connection) stops the change before any file changes.
    #[test]
    fn a_log_row_that_cannot_be_written_stops_the_change_before_the_header() {
        let (_tmp, root, paths) = fresh();
        let (mut s, rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        let before = std::fs::read(paths.header()).unwrap();
        s.conn().execute_batch("PRAGMA query_only = ON").unwrap();
        assert!(matches!(
            s.replace_recovery_key(&r, t0()),
            Err(Error::Database { .. })
        ));
        assert!(matches!(
            s.change_passphrase(&r, &Passphrase::new(P2), t0()),
            Err(Error::Database { .. })
        ));
        assert_eq!(std::fs::read(paths.header()).unwrap(), before);
        assert!(!paths.header_prev().exists());
        test_recovery_key(&paths, &rk).unwrap();
        s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        s.lock();
        unlock_at(&paths, &Passphrase::new(P1), t0()).unwrap();
    }

    // Added by the review of tasks 1.5a to 1.6c. A header write that fails before its rename
    // is returned as its own error, not taken for a change that happened.
    #[test]
    fn a_header_write_that_fails_before_its_rename_keeps_the_old_secrets() {
        let (_tmp, root, paths) = fresh();
        let (mut s, rk) = new_vault(&root);
        let r = s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
        // A folder where `vault.json.new` would be written: the write cannot open it.
        std::fs::create_dir(paths.header_new()).unwrap();
        assert!(matches!(
            s.replace_recovery_key(&r, t0()),
            Err(Error::Io { op: "open", .. })
        ));
        test_recovery_key(&paths, &rk).unwrap();
        s.reauth_at(&Passphrase::new(P1), t0()).unwrap();
    }
}
