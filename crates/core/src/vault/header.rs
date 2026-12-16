//! `vault.json`: the plain header beside the encrypted database. It holds the vault's
//! identifier and kind, the hashing settings and salts, the two wrapped copies of the data key
//! and the database settings, and no financial data (docs/design.md sections 9.2 and 9.3).
//!
//! `header_check` is an HMAC-SHA256 of the header's canonical bytes under the header-check
//! sub-key, so a header changed by anyone without the data key is detected after unwrapping.
//! The header is written atomically, and the version before is kept as `vault.json.prev`;
//! `load` falls back to that copy only when `vault.json` is missing, unreadable or damaged.
// The vault functions (tasks 1.6a to 1.6c) are the first users outside tests; once every item
// here is used, this expectation is unfulfilled and must be removed.
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "first used outside tests by tasks 1.6a to 1.6c")
)]

use std::fs;
use std::io;
use std::path::Path;

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use super::fault;
use super::fsutil::{copy_private_file, sync_dir, write_private_file};
use super::kdf::KdfParams;
use super::secret::{SecretBytes, from_hex, to_hex};
use super::wrap::{
    ARGON2_VERSION, KDF_ALGORITHM, Purpose, RECOVERY_ALGORITHM, Wrapped, lp, subkey,
};
use super::{FORMAT, VaultId, VaultKind, VaultPaths};
use crate::error::{Error, Result};

/// The first field of the canonical bytes.
const HEADER_LABEL: &[u8] = b"croesus/v1/header";

// The database settings of every vault, recorded in the header. Any other value is refused.
// Only `cipher_version` is free: it is what the database library reports, 1 to
// `MAX_CIPHER_VERSION_LEN` printable ASCII characters (space to `~`).
const MAX_CIPHER_VERSION_LEN: usize = 64;
const CIPHER_PAGE_SIZE: u32 = 4096;
const CIPHER_HMAC_ALGORITHM: &str = "HMAC_SHA512";
const CIPHER_KDF_ALGORITHM: &str = "PBKDF2_HMAC_SHA512";
const CIPHER_PLAINTEXT_HEADER_SIZE: u32 = 0;
const CIPHER_MEMORY_SECURITY: &str = "ON";
const TEMP_STORE: &str = "MEMORY";
const SECURE_DELETE: &str = "ON";
const FOREIGN_KEYS: &str = "ON";
const JOURNAL_MODE: &str = "DELETE";
const SYNCHRONOUS: &str = "FULL";

/// Which file a header was loaded from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderSource {
    /// `vault.json`.
    Current,
    /// `vault.json.prev`, because `vault.json` was missing, unreadable or damaged.
    Previous,
}

/// The header's values. The fixed texts (algorithm names, database settings other than
/// `cipher_version`) are not stored: `to_json` writes them and `from_json` refuses others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Header {
    pub format: u32,
    pub vault_id: VaultId,
    pub kind: VaultKind,
    pub key_generation: u64,
    pub created_at: OffsetDateTime,
    pub passphrase_set_at: OffsetDateTime,
    pub kdf: KdfParams,
    pub kdf_salt: [u8; 16],
    pub recovery_salt: [u8; 16],
    pub wrap_passphrase: Wrapped,
    pub wrap_recovery: Wrapped,
    pub cipher_version: String,
    pub header_check: [u8; 32],
}

impl Header {
    /// The file's bytes: pretty-printed JSON with the fields in a fixed order, then a newline.
    pub(crate) fn to_json(&self) -> Vec<u8> {
        let mut out = serde_json::to_vec_pretty(&self.to_file())
            .expect("the header holds only text and numbers");
        out.push(b'\n');
        out
    }

    /// Reads a header, strictly. The format is read first, so a later format is reported as
    /// `UnsupportedFormat` whatever else the file holds; any other fault is `HeaderCorrupt`
    /// naming the field, or `KdfOutOfRange` for hashing settings outside the floor and ceiling.
    pub(crate) fn from_json(bytes: &[u8]) -> Result<Header> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| corrupt("json"))?;
        let Some(object) = value.as_object() else {
            return Err(corrupt("json"));
        };
        match object.get("format").and_then(serde_json::Value::as_u64) {
            None => return Err(corrupt("format")),
            Some(format) if format != u64::from(FORMAT) => return Err(Error::UnsupportedFormat),
            Some(_) => {}
        }
        // Parsed again from the bytes, so that a field named twice is refused too.
        let file: HeaderFile = serde_json::from_slice(bytes).map_err(|_| corrupt("json"))?;
        file.into_header()
    }

    /// `lp("croesus/v1/header")`, then `lp(value)` for every value of the file except
    /// `header_check`, in the file's order: numbers as 4 big-endian bytes (`key_generation`
    /// as 8), the kind as its byte, hex fields decoded, other text as UTF-8.
    pub(crate) fn canonical_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(512);
        lp(&mut out, HEADER_LABEL);
        lp(&mut out, &self.format.to_be_bytes());
        lp(&mut out, &self.vault_id.0);
        lp(&mut out, &[self.kind.byte()]);
        lp(&mut out, &self.key_generation.to_be_bytes());
        lp(&mut out, time_text(self.created_at).as_bytes());
        lp(&mut out, time_text(self.passphrase_set_at).as_bytes());
        lp(&mut out, KDF_ALGORITHM.as_bytes());
        lp(&mut out, &ARGON2_VERSION.to_be_bytes());
        lp(&mut out, &self.kdf.memory_kib.to_be_bytes());
        lp(&mut out, &self.kdf.passes.to_be_bytes());
        lp(&mut out, &self.kdf.lanes.to_be_bytes());
        lp(&mut out, &self.kdf_salt);
        lp(&mut out, RECOVERY_ALGORITHM.as_bytes());
        lp(&mut out, &self.recovery_salt);
        for wrapped in [&self.wrap_passphrase, &self.wrap_recovery] {
            lp(&mut out, &wrapped.nonce);
            lp(&mut out, &wrapped.ciphertext);
        }
        lp(&mut out, self.cipher_version.as_bytes());
        lp(&mut out, &CIPHER_PAGE_SIZE.to_be_bytes());
        lp(&mut out, CIPHER_HMAC_ALGORITHM.as_bytes());
        lp(&mut out, CIPHER_KDF_ALGORITHM.as_bytes());
        lp(&mut out, &CIPHER_PLAINTEXT_HEADER_SIZE.to_be_bytes());
        for text in [
            CIPHER_MEMORY_SECURITY,
            TEMP_STORE,
            SECURE_DELETE,
            FOREIGN_KEYS,
            JOURNAL_MODE,
            SYNCHRONOUS,
        ] {
            lp(&mut out, text.as_bytes());
        }
        out
    }

    /// Sets `header_check` for the present values.
    pub(crate) fn seal(&mut self, data_key: &SecretBytes<32>) {
        self.header_check = self.mac(data_key).finalize().into_bytes().into();
    }

    /// `HeaderTampered` unless `header_check` fits the present values under this data key.
    /// The comparison takes the same time wherever the first difference is.
    pub(crate) fn verify_check(&self, data_key: &SecretBytes<32>) -> Result<()> {
        self.mac(data_key)
            .verify_slice(&self.header_check)
            .map_err(|_| Error::HeaderTampered)
    }

    /// HMAC-SHA256 of the canonical bytes under the header-check sub-key.
    fn mac(&self, data_key: &SecretBytes<32>) -> Hmac<Sha256> {
        let key = subkey(data_key, &self.vault_id, Purpose::HeaderCheck);
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key.expose())
            .expect("HMAC takes a key of any length");
        mac.update(&self.canonical_bytes());
        mac
    }

    fn to_file(&self) -> HeaderFile {
        HeaderFile {
            format: self.format,
            vault_id: self.vault_id.to_string(),
            kind: self.kind.text().to_owned(),
            key_generation: self.key_generation,
            created_at: time_text(self.created_at),
            passphrase_set_at: time_text(self.passphrase_set_at),
            kdf: KdfFile {
                algorithm: KDF_ALGORITHM.to_owned(),
                version: ARGON2_VERSION,
                memory_kib: self.kdf.memory_kib,
                passes: self.kdf.passes,
                lanes: self.kdf.lanes,
                salt: to_hex(&self.kdf_salt),
            },
            recovery: RecoveryFile {
                algorithm: RECOVERY_ALGORITHM.to_owned(),
                salt: to_hex(&self.recovery_salt),
            },
            wraps: WrapsFile {
                passphrase: WrapFile::from_wrapped(&self.wrap_passphrase),
                recovery: WrapFile::from_wrapped(&self.wrap_recovery),
            },
            database: DatabaseFile {
                cipher_version: self.cipher_version.clone(),
                cipher_page_size: CIPHER_PAGE_SIZE,
                cipher_hmac_algorithm: CIPHER_HMAC_ALGORITHM.to_owned(),
                cipher_kdf_algorithm: CIPHER_KDF_ALGORITHM.to_owned(),
                cipher_plaintext_header_size: CIPHER_PLAINTEXT_HEADER_SIZE,
                cipher_memory_security: CIPHER_MEMORY_SECURITY.to_owned(),
                temp_store: TEMP_STORE.to_owned(),
                secure_delete: SECURE_DELETE.to_owned(),
                foreign_keys: FOREIGN_KEYS.to_owned(),
                journal_mode: JOURNAL_MODE.to_owned(),
                synchronous: SYNCHRONOUS.to_owned(),
            },
            header_check: to_hex(&self.header_check),
        }
    }
}

/// The file as JSON holds it. Fields are written in this order; an unknown, missing or
/// wrongly typed field is refused.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeaderFile {
    format: u32,
    vault_id: String,
    kind: String,
    key_generation: u64,
    created_at: String,
    passphrase_set_at: String,
    kdf: KdfFile,
    recovery: RecoveryFile,
    wraps: WrapsFile,
    database: DatabaseFile,
    header_check: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KdfFile {
    algorithm: String,
    version: u32,
    memory_kib: u32,
    passes: u32,
    lanes: u32,
    salt: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecoveryFile {
    algorithm: String,
    salt: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrapsFile {
    passphrase: WrapFile,
    recovery: WrapFile,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrapFile {
    nonce: String,
    ciphertext: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DatabaseFile {
    cipher_version: String,
    cipher_page_size: u32,
    cipher_hmac_algorithm: String,
    cipher_kdf_algorithm: String,
    cipher_plaintext_header_size: u32,
    cipher_memory_security: String,
    temp_store: String,
    secure_delete: String,
    foreign_keys: String,
    journal_mode: String,
    synchronous: String,
}

impl HeaderFile {
    /// Checks every field in the file's order; the first fault is named by its dotted name.
    /// `database.cipher_version` must be short printable text, so that the canonical bytes can
    /// always be built. The hashing settings are checked against the floor and the ceiling last.
    fn into_header(self) -> Result<Header> {
        let vault_id = VaultId(hex_field(&self.vault_id, "vault_id")?);
        let kind = VaultKind::from_text(&self.kind).ok_or(corrupt("kind"))?;
        if self.key_generation < 1 {
            return Err(corrupt("key_generation"));
        }
        let created_at = time_field(&self.created_at, "created_at")?;
        let passphrase_set_at = time_field(&self.passphrase_set_at, "passphrase_set_at")?;
        if self.kdf.algorithm != KDF_ALGORITHM {
            return Err(corrupt("kdf.algorithm"));
        }
        if self.kdf.version != ARGON2_VERSION {
            return Err(corrupt("kdf.version"));
        }
        let kdf_salt = hex_field(&self.kdf.salt, "kdf.salt")?;
        if self.recovery.algorithm != RECOVERY_ALGORITHM {
            return Err(corrupt("recovery.algorithm"));
        }
        let recovery_salt = hex_field(&self.recovery.salt, "recovery.salt")?;
        let wrap_passphrase = (self.wraps.passphrase)
            .to_wrapped("wraps.passphrase.nonce", "wraps.passphrase.ciphertext")?;
        let wrap_recovery = (self.wraps.recovery)
            .to_wrapped("wraps.recovery.nonce", "wraps.recovery.ciphertext")?;
        let d = &self.database;
        for (field, as_written) in [
            (
                "database.cipher_version",
                (1..=MAX_CIPHER_VERSION_LEN).contains(&d.cipher_version.len())
                    && d.cipher_version.bytes().all(|b| (b' '..=b'~').contains(&b)),
            ),
            (
                "database.cipher_page_size",
                d.cipher_page_size == CIPHER_PAGE_SIZE,
            ),
            (
                "database.cipher_hmac_algorithm",
                d.cipher_hmac_algorithm == CIPHER_HMAC_ALGORITHM,
            ),
            (
                "database.cipher_kdf_algorithm",
                d.cipher_kdf_algorithm == CIPHER_KDF_ALGORITHM,
            ),
            (
                "database.cipher_plaintext_header_size",
                d.cipher_plaintext_header_size == CIPHER_PLAINTEXT_HEADER_SIZE,
            ),
            (
                "database.cipher_memory_security",
                d.cipher_memory_security == CIPHER_MEMORY_SECURITY,
            ),
            ("database.temp_store", d.temp_store == TEMP_STORE),
            ("database.secure_delete", d.secure_delete == SECURE_DELETE),
            ("database.foreign_keys", d.foreign_keys == FOREIGN_KEYS),
            ("database.journal_mode", d.journal_mode == JOURNAL_MODE),
            ("database.synchronous", d.synchronous == SYNCHRONOUS),
        ] {
            if !as_written {
                return Err(corrupt(field));
            }
        }
        let header_check = hex_field(&self.header_check, "header_check")?;
        let kdf = KdfParams {
            memory_kib: self.kdf.memory_kib,
            passes: self.kdf.passes,
            lanes: self.kdf.lanes,
        };
        kdf.check()?;
        Ok(Header {
            format: self.format,
            vault_id,
            kind,
            key_generation: self.key_generation,
            created_at,
            passphrase_set_at,
            kdf,
            kdf_salt,
            recovery_salt,
            wrap_passphrase,
            wrap_recovery,
            cipher_version: self.database.cipher_version,
            header_check,
        })
    }
}

impl WrapFile {
    fn from_wrapped(wrapped: &Wrapped) -> WrapFile {
        WrapFile {
            nonce: to_hex(&wrapped.nonce),
            ciphertext: to_hex(&wrapped.ciphertext),
        }
    }

    fn to_wrapped(
        &self,
        nonce_field: &'static str,
        ciphertext_field: &'static str,
    ) -> Result<Wrapped> {
        Ok(Wrapped {
            nonce: hex_field(&self.nonce, nonce_field)?,
            ciphertext: hex_field(&self.ciphertext, ciphertext_field)?,
        })
    }
}

fn corrupt(field: &'static str) -> Error {
    Error::HeaderCorrupt { field }
}

/// Exactly `N` bytes written as lower-case hex.
fn hex_field<const N: usize>(text: &str, field: &'static str) -> Result<[u8; N]> {
    from_hex(text)
        .and_then(|bytes| <[u8; N]>::try_from(bytes).ok())
        .ok_or(corrupt(field))
}

/// A time in exactly the form this program writes, `YYYY-MM-DDTHH:MM:SSZ`.
fn time_field(text: &str, field: &'static str) -> Result<OffsetDateTime> {
    let time = OffsetDateTime::parse(text, &Rfc3339).map_err(|_| corrupt(field))?;
    if utc_seconds_text(time).as_deref() != Some(text) {
        return Err(corrupt(field));
    }
    Ok(time)
}

/// The time in UTC to the whole second, as RFC 3339: `YYYY-MM-DDTHH:MM:SSZ`.
fn time_text(time: OffsetDateTime) -> String {
    utc_seconds_text(time).expect("a time between the years 0 and 9999 has an RFC 3339 form")
}

fn utc_seconds_text(time: OffsetDateTime) -> Option<String> {
    time.checked_to_offset(UtcOffset::UTC)?
        .replace_nanosecond(0)
        .ok()?
        .format(&Rfc3339)
        .ok()
}

/// The header to use: `vault.json` if it reads and passes `from_json`. A later format or
/// hashing settings out of range is returned as that error, with no fallback. Otherwise
/// (`vault.json` missing, unreadable or damaged) `vault.json.prev` if it reads and passes.
/// Neither file present is `NotFound`; `vault.json` missing and the previous copy bad is the
/// previous copy's error; otherwise the error from `vault.json`. No key is used.
pub(crate) fn load(paths: &VaultPaths) -> Result<(Header, HeaderSource)> {
    let current = match read(&paths.header()) {
        Some(Ok(header)) => return Ok((header, HeaderSource::Current)),
        Some(Err(e @ (Error::UnsupportedFormat | Error::KdfOutOfRange { .. }))) => return Err(e),
        Some(Err(e)) => Some(e),
        None => None,
    };
    match (current, read(&paths.header_prev())) {
        (_, Some(Ok(header))) => Ok((header, HeaderSource::Previous)),
        (Some(e), _) | (None, Some(Err(e))) => Err(e),
        (None, None) => Err(Error::NotFound),
    }
}

/// `None` if there is no file at `path`; otherwise the header it holds or why it cannot be used.
fn read(path: &Path) -> Option<Result<Header>> {
    match fs::read(path) {
        Ok(bytes) => Some(Header::from_json(&bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => Some(Err(Error::Io {
            op: "read_header",
            kind: e.kind(),
        })),
    }
}

/// Replaces `vault.json` so that an interruption at any point leaves a header that loads:
/// (1) `vault.json.new` is written and flushed; (2) if the present `vault.json` passes
/// `from_json`, it is copied to `vault.json.prev`, flushed; (3) `vault.json.new` is renamed
/// over `vault.json`; (4) the folder is flushed.
pub(crate) fn write_atomic(paths: &VaultPaths, header: &Header) -> Result<()> {
    write_private_file(&paths.header_new(), &header.to_json())?;
    fault::point("header.new_written")?;
    if let Ok(present) = fs::read(paths.header())
        && Header::from_json(&present).is_ok()
    {
        write_private_file(&paths.header_prev(), &present)?;
        fault::point("header.prev_copied")?;
    }
    fs::rename(paths.header_new(), paths.header()).map_err(|e| Error::Io {
        op: "rename_header",
        kind: e.kind(),
    })?;
    fault::point("header.renamed")?;
    sync_dir(paths.root())
}

/// Overwrites `vault.json.prev` with the bytes of `vault.json`, flushed, so that a passphrase
/// or recovery key replaced by the last write no longer opens the vault through the kept copy.
pub(crate) fn retire_previous(paths: &VaultPaths) -> Result<()> {
    copy_private_file(&paths.header(), &paths.header_prev())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    use crate::error::Error;
    use crate::vault::fsutil::{create_private_dir, parent_of, sync_dir};
    use crate::vault::secret::{SecretBytes, to_hex};
    use crate::vault::testkit::{assert_private, k_header, seq};
    use crate::vault::{HeaderSource, VaultPaths};

    fn json(b: &[u8]) -> serde_json::Value {
        serde_json::from_slice(b).unwrap()
    }
    const K: &[u8] = include_bytes!("testdata/header-k.json");

    fn dk() -> SecretBytes<32> {
        SecretBytes::from_array(seq(0x40))
    }

    /// K's header at key generation `n`, sealed under K's data key.
    fn generation(n: u64) -> Header {
        let mut h = k_header();
        h.key_generation = n;
        h.seal(&dk());
        h
    }

    /// An empty vault folder inside a new temporary folder.
    fn fresh() -> (tempfile::TempDir, VaultPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = VaultPaths::new(tmp.path().join("vault"));
        create_private_dir(paths.root()).unwrap();
        (tmp, paths)
    }

    /// Generation 1, then 2, then `vault.json` cut to its first 10 bytes.
    fn with_damaged_current() -> (tempfile::TempDir, VaultPaths) {
        let (tmp, paths) = fresh();
        write_atomic(&paths, &generation(1)).unwrap();
        write_atomic(&paths, &generation(2)).unwrap();
        let bytes = std::fs::read(paths.header()).unwrap();
        std::fs::write(paths.header(), &bytes[..10]).unwrap();
        (tmp, paths)
    }

    #[test]
    fn known_header_round_trips() {
        let h = Header::from_json(K).unwrap();
        assert_eq!(json(&h.to_json()), json(K));
        assert!(h.to_json().ends_with(b"}\n"));
    }

    #[test]
    fn known_header_check() {
        let mut h = Header::from_json(K).unwrap();
        let dk = SecretBytes::from_array(seq(0x40));
        assert_eq!(h.canonical_bytes().len(), 492);
        h.verify_check(&dk).unwrap();
        h.header_check = [0; 32];
        h.seal(&dk);
        assert_eq!(
            to_hex(&h.header_check),
            "edd1be66bca61a12b289e2323c19adf9487d4a5c37d51ed785facb542ca18b25"
        );
        assert!(matches!(
            h.verify_check(&SecretBytes::from_array(seq(0x41))),
            Err(Error::HeaderTampered)
        ));
        h.key_generation = 2;
        assert!(matches!(h.verify_check(&dk), Err(Error::HeaderTampered)));
    }

    #[test]
    fn bad_headers_are_refused_with_the_field_name() {
        let text = |j: &serde_json::Value| {
            Header::from_json(&serde_json::to_vec(j).unwrap())
                .err()
                .unwrap()
                .to_string()
        };
        let edit = |pointer: &str, v: serde_json::Value| {
            let mut j = json(K);
            *j.pointer_mut(pointer).unwrap() = v;
            text(&j)
        };
        assert_eq!(edit("/format", 2.into()), "vault.unsupported_format");
        assert_eq!(
            edit("/format", "1".into()),
            "vault.header_corrupt field=format"
        );
        assert_eq!(
            edit("/kdf/memory_kib", 1024.into()),
            "vault.kdf_out_of_range field=memory_kib"
        );
        for (pointer, v, field) in [
            ("/kind", "demo".into(), "kind"),
            ("/kdf/algorithm", "scrypt".into(), "kdf.algorithm"),
            ("/kdf/version", 16.into(), "kdf.version"),
            ("/kdf/salt", "00".into(), "kdf.salt"),
            ("/recovery/algorithm", "x".into(), "recovery.algorithm"),
            (
                "/wraps/passphrase/nonce",
                "8081".into(),
                "wraps.passphrase.nonce",
            ),
            (
                "/database/cipher_page_size",
                1024.into(),
                "database.cipher_page_size",
            ),
            (
                "/database/journal_mode",
                "WAL".into(),
                "database.journal_mode",
            ),
            ("/created_at", "2026-12-01 00:00:00".into(), "created_at"),
            ("/key_generation", 0.into(), "key_generation"),
        ] as [(&str, serde_json::Value, &str); 10]
        {
            assert_eq!(
                edit(pointer, v),
                format!("vault.header_corrupt field={field}")
            );
        }
        let mut extra = json(K);
        extra["note"] = "CANARY-7QX2M9KA".into();
        assert_eq!(text(&extra), "vault.header_corrupt field=json");
        // A later format with a field this program does not know.
        extra["format"] = 2.into();
        assert_eq!(text(&extra), "vault.unsupported_format");
        assert_eq!(
            Header::from_json(&K[..100]).err().unwrap().to_string(),
            "vault.header_corrupt field=json"
        );
    }

    // The one free text of the header is bounded, so the canonical bytes can always be built.
    #[test]
    fn cipher_version_is_short_printable_text() {
        let with = |v: &str| {
            let mut j = json(K);
            j["database"]["cipher_version"] = v.into();
            Header::from_json(&serde_json::to_vec(&j).unwrap())
        };
        for good in ["4.20.0 community", "x", " !~", &"v".repeat(64)] {
            assert_eq!(with(good).unwrap().cipher_version, good);
        }
        for bad in [
            "",
            &"v".repeat(65),
            "4.20.0\ncommunity",
            "4.20.0 communaut\u{e9}",
            "4.20.0\u{7f}",
        ] {
            assert_eq!(
                with(bad).err().unwrap().to_string(),
                "vault.header_corrupt field=database.cipher_version"
            );
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn interrupted_write_leaves_a_loadable_header() {
        for (point, expect_generation) in [
            ("header.new_written", 1),
            ("header.prev_copied", 1),
            ("header.renamed", 2),
        ] {
            let (_tmp, paths) = fresh();
            write_atomic(&paths, &generation(1)).unwrap();
            crate::vault::fault::arm(point);
            assert!(matches!(
                write_atomic(&paths, &generation(2)),
                Err(Error::InjectedFault { point: p }) if p == point
            ));
            let (h, source) = load(&paths).unwrap();
            assert_eq!(
                (h.key_generation, source),
                (expect_generation, HeaderSource::Current)
            );
            // The point fired once and is disarmed now.
            write_atomic(&paths, &generation(3)).unwrap();
            assert_eq!(load(&paths).unwrap().0.key_generation, 3);
        }
    }

    #[test]
    fn damaged_current_falls_back_to_previous() {
        let (_tmp, paths) = with_damaged_current();
        let (h, source) = load(&paths).unwrap();
        assert_eq!((h.key_generation, source), (1, HeaderSource::Previous));
    }

    #[test]
    fn writing_over_a_damaged_current_keeps_the_good_previous() {
        let (_tmp, paths) = with_damaged_current();
        write_atomic(&paths, &generation(3)).unwrap();
        let previous = Header::from_json(&std::fs::read(paths.header_prev()).unwrap()).unwrap();
        assert_eq!(previous.key_generation, 1);
        let (h, source) = load(&paths).unwrap();
        assert_eq!((h.key_generation, source), (3, HeaderSource::Current));
    }

    #[test]
    fn a_later_format_is_never_replaced_by_the_previous_copy() {
        let (_tmp, paths) = fresh();
        write_atomic(&paths, &generation(1)).unwrap();
        write_atomic(&paths, &generation(2)).unwrap();
        let mut later = json(K);
        later["format"] = 2.into();
        later["new_field"] = 1.into();
        std::fs::write(paths.header(), serde_json::to_vec(&later).unwrap()).unwrap();
        assert!(matches!(load(&paths), Err(Error::UnsupportedFormat)));
    }

    #[test]
    fn missing_header_is_not_found() {
        let (_tmp, paths) = fresh();
        assert!(matches!(load(&paths), Err(Error::NotFound)));
    }

    #[test]
    fn missing_current_with_a_bad_previous_gives_the_previous_error() {
        let (_tmp, paths) = fresh();
        std::fs::write(paths.header_prev(), &K[..10]).unwrap();
        assert!(matches!(
            load(&paths),
            Err(Error::HeaderCorrupt { field: "json" })
        ));
    }

    #[test]
    fn retire_previous_overwrites_the_kept_copy() {
        let (_tmp, paths) = fresh();
        write_atomic(&paths, &generation(1)).unwrap();
        write_atomic(&paths, &generation(2)).unwrap();
        retire_previous(&paths).unwrap();
        assert_eq!(
            std::fs::read(paths.header_prev()).unwrap(),
            std::fs::read(paths.header()).unwrap()
        );
        let (h, source) = load(&paths).unwrap();
        assert_eq!((h.key_generation, source), (2, HeaderSource::Current));
    }

    #[cfg(unix)]
    #[test]
    fn header_files_are_private() {
        let (_tmp, paths) = fresh();
        write_atomic(&paths, &generation(1)).unwrap();
        write_atomic(&paths, &generation(2)).unwrap();
        assert!(paths.header().is_file() && paths.header_prev().is_file());
        // This covers vault.json and vault.json.prev.
        assert_private(paths.root());
    }

    #[test]
    fn sibling_paths_ignore_a_trailing_separator() {
        assert_eq!(
            VaultPaths::new("/x/Croesus/").sibling(".old"),
            PathBuf::from("/x/Croesus.old")
        );
        assert_eq!(
            VaultPaths::new("/x/Croesus").snapshots(),
            PathBuf::from("/x/Croesus.snapshots")
        );
        assert_eq!(VaultPaths::new("v").sibling(".old"), PathBuf::from("v.old"));
    }

    #[test]
    fn the_parent_of_a_bare_name_is_the_current_folder() {
        assert_eq!(parent_of(Path::new("mac-vault")), PathBuf::from("."));
        assert_eq!(parent_of(Path::new("/x/Croesus")), PathBuf::from("/x"));
        sync_dir(&parent_of(Path::new("v"))).unwrap();
    }
}
