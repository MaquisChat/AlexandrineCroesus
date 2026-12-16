//! An unlocked vault, the proof that the passphrase was just typed again, and the settings
//! that need it (docs/plan.md section 5.4; docs/design.md section 9.2).
//!
//! A `VaultSession` holds the open database, the header it was opened with, the data key and
//! `<root>/vault.lock`. Locking drops all of them: the database is closed first, the keys are
//! wiped, and the lock file is freed last, so another holder can open the vault at once.

use std::fmt;

use time::{OffsetDateTime, SignedDuration};

use super::header::{Header, HeaderSource};
use super::kdf::derive_key_a;
use super::lockfile::VaultLock;
use super::passphrase::Passphrase;
use super::secret::SecretBytes;
use super::wrap::{aad_passphrase, unwrap};
use super::{VaultId, VaultKind, VaultPaths};
use crate::error::{Error, Result};
use crate::settings::{self, IDLE_LOCK_MAX_SECONDS, IDLE_LOCK_MIN_SECONDS, IDLE_LOCK_SECONDS_KEY};

/// How long a `Reauth` stays fresh: two minutes.
pub const REAUTH_FRESH_SECONDS: i64 = 120;

/// An unlocked vault. Made only by `create`, `unlock` and (task 1.6c) `recover`.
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
        drop(lock);
    }

    pub fn paths(&self) -> &VaultPaths {
        &self.paths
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
}
