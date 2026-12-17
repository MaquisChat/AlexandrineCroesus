//! Documents: one `age` file per document under `vault/`, encrypted to a random document key
//! that is kept inside the database (docs/design.md section 9.3).
//!
//! Each file is an `age` file whose plaintext is `MAGIC`, the document's id as 8 big-endian
//! bytes, then the content. Its row in `documents` holds the file's random name, the file's
//! SHA-256, the content's length and the time it was stored. A file is tied to its row twice:
//! its hash is compared with the row before it is decrypted, and the id inside it after, so a
//! file swapped with another (even with the hashes swapped too) is refused.
//!
//! The document key is read from the database for each operation into a wiped buffer and
//! parsed there; the session never keeps it, so locking has nothing more to wipe.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::str::FromStr;

use rusqlite::OptionalExtension;
use rusqlite::types::ValueRef;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use zeroize::Zeroizing;

use super::db::{self, map_sqlite};
use super::fault;
use super::fsutil::{sync_dir, write_private_file};
use super::secret::{SecretBytes, random_array, to_hex};
use super::session::VaultSession;
use crate::error::{Error, Result};
use crate::settings::time_text;

/// The `secrets` row that holds the document key.
pub(crate) const DOCUMENT_KEY_NAME: &str = "document-key";

/// The first eight bytes of every document's plaintext, before its id.
pub(crate) const MAGIC: [u8; 8] = *b"CRDOC\x01\x00\x00";

/// The largest file `get` reads: the largest content and room for `age`'s header and its
/// 16 bytes per 64 KiB chunk. A larger file is refused unread.
const MAX_FILE_BYTES: u64 = DocumentStore::MAX_BYTES as u64 + 65_536;

/// The next id: one above the highest `AUTOINCREMENT` has handed out, so an id is never used
/// twice, even after its row is deleted.
const NEXT_ID: &str =
    "SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'documents'), 0) + 1";

/// A document's row id in `documents`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentId(pub i64);

/// The documents of an open vault (`VaultSession::documents`).
#[derive(Debug)]
pub struct DocumentStore<'a> {
    session: &'a VaultSession,
}

/// What a `documents` row says about its file.
struct Row {
    vault_file: String,
    cipher_sha256: String,
    byte_len: i64,
}

impl<'a> DocumentStore<'a> {
    /// The largest content `put` accepts: 64 MiB.
    pub const MAX_BYTES: usize = 64 * 1024 * 1024;

    pub(super) fn new(session: &'a VaultSession) -> Self {
        Self { session }
    }

    /// Stores `content` as a new document and returns its id. In order:
    /// 1. more than `MAX_BYTES` is `DocumentTooLarge`, and `now` must have an RFC 3339 form;
    ///    nothing has been touched yet;
    /// 2. a transaction on the session's connection. With one already open SQLite refuses it
    ///    (`Error::Database { code: 1 }`) before any file exists, so call `put` with none open;
    /// 3. the id, reserved inside the transaction (`NEXT_ID`);
    /// 4. the sealed file (`seal_document`) and a random name of 32 hex digits and `.age`;
    /// 5. written as `<name>.partial` in `vault/`, renamed to `<name>`, the folder flushed
    ///    (point `document.file_written`);
    /// 6. the row with that id, the name, the file's SHA-256, the content's length and `now`;
    ///    committed.
    ///
    /// An interruption after step 5 leaves a file that no row names; the next unlock removes
    /// it (`sweep_orphans`), and the id is free again because the transaction never committed.
    pub fn put(&self, content: &[u8], now: OffsetDateTime) -> Result<DocumentId> {
        if content.len() > Self::MAX_BYTES {
            return Err(Error::DocumentTooLarge);
        }
        let byte_len = i64::try_from(content.len()).map_err(|_| Error::DocumentTooLarge)?;
        let created_at = time_text(now)?;

        let tx = self
            .session
            .conn()
            .unchecked_transaction()
            .map_err(map_sqlite)?;
        let id: i64 = tx
            .query_row(NEXT_ID, [], |r| r.get(0))
            .map_err(map_sqlite)?;
        let sealed = seal_document(&read_document_key(&tx)?, id, content)?;
        let name = new_file_name()?;

        let folder = self.session.paths().documents();
        let partial = folder.join(format!("{name}.partial"));
        write_private_file(&partial, &sealed)?;
        fs::rename(&partial, folder.join(&name)).map_err(|e| Error::Io {
            op: "rename",
            kind: e.kind(),
        })?;
        sync_dir(&folder)?;
        fault::point("document.file_written")?;

        tx.execute(
            "INSERT INTO documents (id, vault_file, cipher_sha256, byte_len, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            (id, &name, sha256_hex(&sealed), byte_len, &created_at),
        )
        .map_err(map_sqlite)?;
        tx.commit().map_err(map_sqlite)?;
        Ok(DocumentId(id))
    }

    /// The content of document `id`. No row is `DocumentNotFound`. A file that is missing,
    /// larger than `MAX_FILE_BYTES` (refused unread), whose SHA-256 differs from the row
    /// (compared before decrypting), that does not open (`open_document`), or whose content's
    /// length differs from the row, is `DocumentCorrupt`; so is a row whose file name is not
    /// of the form `put` gives.
    pub fn get(&self, id: DocumentId) -> Result<Zeroizing<Vec<u8>>> {
        let conn = self.session.conn();
        let row = conn
            .query_row(
                "SELECT vault_file, cipher_sha256, byte_len FROM documents WHERE id = ?1",
                [id.0],
                |r| {
                    Ok(Row {
                        vault_file: r.get(0)?,
                        cipher_sha256: r.get(1)?,
                        byte_len: r.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(map_sqlite)?
            .ok_or(Error::DocumentNotFound)?;
        let key = read_document_key(conn)?;
        self.open(&key, id.0, &row)
    }

    /// Checks every row as `get` would (file present, hash equal, decrypts, tied to its id,
    /// of the recorded length) and returns how many there are. The first failure is returned.
    pub fn verify_all(&self) -> Result<u32> {
        let conn = self.session.conn();
        let key = read_document_key(conn)?;
        let mut statement = conn
            .prepare("SELECT id, vault_file, cipher_sha256, byte_len FROM documents ORDER BY id")
            .map_err(map_sqlite)?;
        let rows = statement
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    Row {
                        vault_file: r.get(1)?,
                        cipher_sha256: r.get(2)?,
                        byte_len: r.get(3)?,
                    },
                ))
            })
            .map_err(map_sqlite)?;
        let mut count: u32 = 0;
        for row in rows {
            let (id, row) = row.map_err(map_sqlite)?;
            // The content is wiped as soon as it is dropped here.
            self.open(&key, id, &row)?;
            count = count.saturating_add(1);
        }
        Ok(count)
    }

    /// Removes every file in `vault/` named 32 lower-case hex digits and `.age` that no row
    /// names, and every one named so with `.age.partial`, and returns how many it removed.
    /// Other files and every folder are left alone. A missing `vault/` holds nothing to
    /// remove.
    pub(crate) fn sweep_orphans(&self) -> Result<u32> {
        let folder = self.session.paths().documents();
        let io_error = |op: &'static str| move |e: io::Error| Error::Io { op, kind: e.kind() };
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(io_error("read_dir")(e)),
        };
        let conn = self.session.conn();
        let mut removed: u32 = 0;
        for entry in entries {
            let entry = entry.map_err(io_error("read_dir"))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let orphan = match name.strip_suffix(".partial") {
                Some(stem) => is_document_file_name(stem),
                None => is_document_file_name(name) && !named_by_a_row(conn, name)?,
            };
            if !orphan || entry.file_type().map_err(io_error("file_type"))?.is_dir() {
                continue;
            }
            fs::remove_file(entry.path()).map_err(io_error("remove_file"))?;
            removed = removed.saturating_add(1);
        }
        if removed > 0 {
            sync_dir(&folder)?;
        }
        Ok(removed)
    }

    /// The content of the document `id` whose row is `row`, opened with `key` (see `get`).
    fn open(&self, key: &str, id: i64, row: &Row) -> Result<Zeroizing<Vec<u8>>> {
        if !is_document_file_name(&row.vault_file) {
            return Err(Error::DocumentCorrupt);
        }
        let ciphertext = read_file(&self.session.paths().documents().join(&row.vault_file))?;
        if sha256_hex(&ciphertext) != row.cipher_sha256 {
            return Err(Error::DocumentCorrupt);
        }
        let content = open_document(key, id, &ciphertext)?;
        if i64::try_from(content.len()) != Ok(row.byte_len) {
            return Err(Error::DocumentCorrupt);
        }
        Ok(content)
    }
}

/// The document key's text, read from `secrets` as bytes straight into a wiped buffer of its
/// exact size. A missing row, or a value that is not a blob of UTF-8 text, is
/// `Error::Database { code: db::INTEGRITY }`.
fn read_document_key(conn: &rusqlite::Connection) -> Result<Zeroizing<String>> {
    conn.query_row(
        "SELECT value FROM secrets WHERE name = ?1",
        [DOCUMENT_KEY_NAME],
        |r| {
            let mut key = Zeroizing::new(String::new());
            if let ValueRef::Blob(bytes) = r.get_ref(0)?
                && let Ok(text) = std::str::from_utf8(bytes)
            {
                key.reserve_exact(text.len());
                key.push_str(text);
            }
            Ok(key)
        },
    )
    .optional()
    .map_err(map_sqlite)?
    .filter(|key| !key.is_empty())
    .ok_or(Error::Database {
        code: db::INTEGRITY,
    })
}

/// Whether a row names `name` as its file.
fn named_by_a_row(conn: &rusqlite::Connection, name: &str) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM documents WHERE vault_file = ?1)",
        [name],
        |r| r.get(0),
    )
    .map_err(map_sqlite)
}

/// 32 lower-case hex digits, then `.age`: the names `put` gives.
pub(super) fn is_document_file_name(name: &str) -> bool {
    name.strip_suffix(".age").is_some_and(|stem| {
        stem.len() == 32
            && stem
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// A document's file, whole. Missing, not a file, or larger than `MAX_FILE_BYTES` is
/// `DocumentCorrupt`, and a file too large is not read.
fn read_file(path: &Path) -> Result<Vec<u8>> {
    let io_error = |e: io::Error| Error::Io {
        op: "read_document",
        kind: e.kind(),
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Error::DocumentCorrupt),
        Err(e) => return Err(io_error(e)),
    };
    let meta = file.metadata().map_err(io_error)?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err(Error::DocumentCorrupt);
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    // `take` keeps the limit even if the file grows after its size was read.
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::DocumentCorrupt);
    }
    Ok(bytes)
}

/// A new random document file name: 32 lower-case hex digits, then `.age`.
pub(super) fn new_file_name() -> Result<String> {
    Ok(format!("{}.age", to_hex(&random_array::<16>()?)))
}

/// Lower-case hex of the SHA-256 of `bytes`, as a row's `cipher_sha256` holds it.
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    to_hex(&Sha256::digest(bytes))
}

/// An `age` file, encrypted to the document key `identity`, whose plaintext is `MAGIC`, `id`
/// as 8 big-endian bytes, then `content`. The three parts are written to `age`'s writer one
/// after the other, so no plaintext buffer is built here; `age` wipes its own. A key that does
/// not parse is `Error::Database { code: db::INTEGRITY }`.
pub(crate) fn seal_document(identity: &str, id: i64, content: &[u8]) -> Result<Vec<u8>> {
    let identity = age::x25519::Identity::from_str(identity).map_err(|_| Error::Database {
        code: db::INTEGRITY,
    })?;
    let failed = |kind: io::ErrorKind| Error::Io {
        op: "seal_document",
        kind,
    };
    let io_failed = |e: io::Error| failed(e.kind());
    let encryptor = age::Encryptor::with_recipients(std::iter::once(
        &identity.to_public() as &dyn age::Recipient
    ))
    .map_err(|_| failed(io::ErrorKind::Other))?;
    let mut sealed = Vec::with_capacity(content.len().saturating_add(1024));
    let mut writer = encryptor.wrap_output(&mut sealed).map_err(io_failed)?;
    writer.write_all(&MAGIC).map_err(io_failed)?;
    writer.write_all(&id.to_be_bytes()).map_err(io_failed)?;
    writer.write_all(content).map_err(io_failed)?;
    writer.finish().map_err(io_failed)?;
    Ok(sealed)
}

/// The content of the `age` file `ciphertext`, decrypted with the document key `identity`,
/// provided its plaintext starts with `MAGIC` and `id` as 8 big-endian bytes. Any failure is
/// `DocumentCorrupt`. The plaintext is read into a wiped buffer the size of the ciphertext,
/// which is longer than any plaintext it holds, so the buffer never moves.
pub(crate) fn open_document(
    identity: &str,
    id: i64,
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    let identity = age::x25519::Identity::from_str(identity).map_err(|_| Error::DocumentCorrupt)?;
    let mut reader = age::Decryptor::new(ciphertext)
        .and_then(|d| d.decrypt(std::iter::once(&identity as &dyn age::Identity)))
        .map_err(|_| Error::DocumentCorrupt)?;
    let mut plain = Zeroizing::new(vec![0u8; ciphertext.len()]);
    let mut filled = 0;
    loop {
        if filled == plain.len() {
            // An `age` file is always longer than its plaintext.
            return Err(Error::DocumentCorrupt);
        }
        match reader.read(&mut plain[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Error::DocumentCorrupt),
        }
    }
    let prefix = MAGIC.len() + 8;
    if filled < prefix
        || plain[..MAGIC.len()] != MAGIC
        || plain[MAGIC.len()..prefix] != id.to_be_bytes()
    {
        return Err(Error::DocumentCorrupt);
    }
    plain.truncate(filled);
    // Moves the content to the front of the same buffer; the bytes left behind it are wiped
    // with the rest of the buffer when it is dropped.
    plain.drain(..prefix);
    Ok(plain)
}

/// A new random document key: an `age` X25519 identity in its text form, 74 characters
/// starting `AGE-SECRET-KEY-`. Its 32 bytes are drawn by the core (`SecretBytes::random`), so a
/// failing draw is `Error::Random`; `age`'s own `Identity::generate` panics instead (stage 1
/// security review, finding F4).
pub(crate) fn new_document_key() -> Result<Zeroizing<String>> {
    Ok(document_key_text(&SecretBytes::<32>::random()?))
}

/// Bech32's human-readable part of an `age` X25519 identity, as the checksum covers it.
const AGE_SECRET_KEY_HRP: &[u8] = b"age-secret-key-";
/// What `age` writes before the key: that part in upper case, then the separator `1`.
const AGE_SECRET_KEY_PREFIX: &str = "AGE-SECRET-KEY-1";
/// Bech32's 32 characters (BIP 173), in upper case.
const BECH32_UPPER: &[u8; 32] = b"QPZRY9X8GF2TVDW0S3JN54KHCE6MUA7L";
/// The length of the text: the prefix, 52 characters of key, 6 of checksum.
const DOCUMENT_KEY_LEN: usize = AGE_SECRET_KEY_PREFIX.len() + 52 + 6;

/// `key` as `age` 0.13.0 writes an X25519 identity: Bech32 (BIP 173, without its length limit,
/// as `age-core` has it) of the 32 bytes with the human-readable part `age-secret-key-`, all in
/// upper case. Written straight into a wiped buffer of its final size, so it never moves; the
/// 5-bit values are kept in a wiped buffer too.
fn document_key_text(key: &SecretBytes<32>) -> Zeroizing<String> {
    let key = key.expose();
    // 256 bits, then four zero bits, as 52 values of 5 bits.
    let mut values = Zeroizing::new([0u8; 52]);
    for bit in 0..256 {
        values[bit / 5] |= (key[bit / 8] >> (7 - bit % 8) & 1) << (4 - bit % 5);
    }
    let mut checksum = 1;
    for &c in AGE_SECRET_KEY_HRP {
        checksum = bech32_step(checksum, c >> 5);
    }
    checksum = bech32_step(checksum, 0);
    for &c in AGE_SECRET_KEY_HRP {
        checksum = bech32_step(checksum, c & 31);
    }
    for &v in values.iter() {
        checksum = bech32_step(checksum, v);
    }
    for _ in 0..6 {
        checksum = bech32_step(checksum, 0);
    }
    checksum ^= 1;
    let mut text = Zeroizing::new(String::with_capacity(DOCUMENT_KEY_LEN));
    text.push_str(AGE_SECRET_KEY_PREFIX);
    for &v in values.iter() {
        text.push(char::from(BECH32_UPPER[usize::from(v)]));
    }
    for i in (0..6).rev() {
        text.push(char::from(
            BECH32_UPPER[(checksum >> (5 * i) & 31) as usize],
        ));
    }
    text
}

/// One step of Bech32's checksum (BIP 173, `bech32_polymod`) over the 5-bit value `v`.
fn bech32_step(checksum: u32, v: u8) -> u32 {
    const GENERATOR: [u32; 5] = [
        0x3b6a_57b2,
        0x2650_8e6d,
        0x1ea1_19fa,
        0x3d42_33dd,
        0x2a14_62b3,
    ];
    let top = checksum >> 25;
    let mut next = (checksum & 0x01ff_ffff) << 5 ^ u32::from(v);
    for (i, g) in GENERATOR.iter().enumerate() {
        if top >> i & 1 == 1 {
            next ^= g;
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::str::FromStr;

    use age::secrecy::ExposeSecret;

    use crate::error::Error;
    use crate::vault::secret::to_hex;
    use crate::vault::testkit::*;
    use crate::vault::*;

    // Not in the plan's list: pins the form the plan records ("seen with age 0.13.0").
    #[test]
    fn document_key_is_an_age_identity() {
        let key = new_document_key().unwrap();
        assert_eq!(key.len(), 74);
        assert!(key.starts_with("AGE-SECRET-KEY-"));
        // age reads it and writes it back unchanged.
        let identity = age::x25519::Identity::from_str(&key).unwrap();
        assert_eq!(identity.to_string().expose_secret(), key.as_str());
        assert_ne!(*key, *new_document_key().unwrap());
    }

    /// The document key is drawn by the core (so a failing draw is `Error::Random`, not a panic
    /// inside `age`) and written as `age` writes an X25519 identity. Known answers from the
    /// reference code of BIP 173, run on 2026-12-17 (stage 1 security review, finding F4).
    #[test]
    fn document_key_text_is_bech32_as_age_writes_it() {
        for (first, text) in [
            (
                0x00,
                "AGE-SECRET-KEY-1QQQSYQCYQ5RQWZQFPG9SCRGWPUGPZYSNZS23V9CCRYDPK8QARC0SWRYDWG",
            ),
            (
                0xc0,
                "AGE-SECRET-KEY-1CRQU9S7YCHRV0JXFET9UENWWELGDR5KN6N2AD47CM8DDHHXAMM0S2L2P3P",
            ),
        ] {
            let key = document_key_text(&SecretBytes::from_array(seq::<32>(first)));
            assert_eq!(key.as_str(), text);
            assert_eq!(key.capacity(), 74);
            let identity = age::x25519::Identity::from_str(&key).unwrap();
            assert_eq!(identity.to_string().expose_secret(), text);
        }
    }

    /// `root` of the test conventions (a path inside a new temporary folder that does not
    /// exist yet) and its `paths`.
    fn fresh() -> (tempfile::TempDir, PathBuf, VaultPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let paths = VaultPaths::new(&root);
        (tmp, root, paths)
    }

    /// The file of document `id`, as its row names it.
    fn file_of(s: &VaultSession, id: DocumentId) -> PathBuf {
        let name: String = s
            .conn()
            .query_row(
                "SELECT vault_file FROM documents WHERE id = ?1",
                [id.0],
                |r| r.get(0),
            )
            .unwrap();
        s.paths().documents().join(name)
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

    /// How many rows `documents` holds. Only the test that arms a fault needs it.
    #[cfg(debug_assertions)]
    fn rows(s: &VaultSession) -> i64 {
        s.conn()
            .query_row("SELECT count(*) FROM documents", [], |r| r.get(0))
            .unwrap()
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

    /// `P1` opens the vault at `paths` at `t0()`.
    fn unlock_p1(paths: &VaultPaths) -> VaultSession {
        unlock_at(paths, &Passphrase::new(P1), t0()).unwrap()
    }

    #[test]
    fn round_trip() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        let a = d.put(b"CANARY-R6N1YD4H invented receipt", t0()).unwrap();
        let b = d.put(b"", t0()).unwrap();
        assert_eq!((a, b), (DocumentId(1), DocumentId(2)));
        assert_eq!(
            d.get(a).unwrap().as_slice(),
            b"CANARY-R6N1YD4H invented receipt"
        );
        assert_eq!(d.get(b).unwrap().len(), 0);
        assert_eq!(d.verify_all().unwrap(), 2);
        let names = names_in(&paths.documents());
        assert_eq!(names.len(), 2);
        for name in &names {
            assert!(is_document_name(name), "file name: {name}");
            let bytes = std::fs::read(paths.documents().join(name)).unwrap();
            assert!(bytes.starts_with(b"age-encryption.org/v1"));
            assert!(!bytes.windows(6).any(|w| w == b"CANARY"));
        }
        let (byte_len, cipher_sha256): (i64, String) = s
            .conn()
            .query_row(
                "SELECT byte_len, cipher_sha256 FROM documents WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(byte_len, 32);
        let file = std::fs::read(file_of(&s, a)).unwrap();
        assert_eq!(
            cipher_sha256,
            to_hex(&<sha2::Sha256 as sha2::Digest>::digest(&file))
        );
        assert_private(paths.root());
    }

    #[test]
    fn altered_file_is_refused() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        let a = d.put(b"invented document one", t0()).unwrap();
        let path = file_of(&s, a);
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        std::fs::write(&path, &bytes).unwrap();
        assert!(matches!(d.get(a), Err(Error::DocumentCorrupt)));
    }

    #[test]
    fn swapped_files_are_refused_even_with_matching_hashes() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        // Of the same length, so that only the id inside the file tells them apart.
        let a = d.put(b"invented document one", t0()).unwrap();
        let b = d.put(b"invented document two", t0()).unwrap();
        let (file_a, file_b) = (file_of(&s, a), file_of(&s, b));
        let (bytes_a, bytes_b) = (
            std::fs::read(&file_a).unwrap(),
            std::fs::read(&file_b).unwrap(),
        );
        std::fs::write(&file_a, &bytes_b).unwrap();
        std::fs::write(&file_b, &bytes_a).unwrap();
        assert!(matches!(d.get(a), Err(Error::DocumentCorrupt)));
        assert!(matches!(d.get(b), Err(Error::DocumentCorrupt)));

        let hash = |id: DocumentId| -> String {
            s.conn()
                .query_row(
                    "SELECT cipher_sha256 FROM documents WHERE id = ?1",
                    [id.0],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let (hash_a, hash_b) = (hash(a), hash(b));
        let set_hash = |id: DocumentId, value: &str| {
            s.conn()
                .execute(
                    "UPDATE documents SET cipher_sha256 = ?1 WHERE id = ?2",
                    (value, id.0),
                )
                .unwrap();
        };
        set_hash(a, &hash_b);
        set_hash(b, &hash_a);
        assert!(matches!(d.get(a), Err(Error::DocumentCorrupt)));
        assert!(matches!(d.get(b), Err(Error::DocumentCorrupt)));
    }

    #[test]
    fn missing_file_and_unknown_id() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        let a = d.put(b"invented document one", t0()).unwrap();
        std::fs::remove_file(file_of(&s, a)).unwrap();
        assert!(matches!(d.get(a), Err(Error::DocumentCorrupt)));
        assert!(matches!(d.verify_all(), Err(Error::DocumentCorrupt)));
        assert!(matches!(
            d.get(DocumentId(99)),
            Err(Error::DocumentNotFound)
        ));
    }

    #[test]
    fn too_large_is_refused_before_any_work() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        let big = vec![0u8; DocumentStore::MAX_BYTES + 1];
        assert!(matches!(d.put(&big, t0()), Err(Error::DocumentTooLarge)));
        assert_eq!(std::fs::read_dir(paths.documents()).unwrap().count(), 0);
    }

    #[test]
    fn put_inside_an_open_transaction_is_refused_before_any_file_is_written() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        let _tx = s.conn().unchecked_transaction().unwrap();
        assert!(matches!(
            d.put(b"x", t0()),
            Err(Error::Database { code: 1 })
        ));
        assert_eq!(std::fs::read_dir(paths.documents()).unwrap().count(), 0);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn interrupted_put_leaves_an_orphan_that_unlock_removes() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        fault::arm("document.file_written");
        assert!(matches!(
            s.documents().put(b"invented document one", t0()),
            Err(Error::InjectedFault {
                point: "document.file_written"
            })
        ));
        assert_eq!(names_in(&paths.documents()).len(), 1);
        assert_eq!(rows(&s), 0);
        s.lock();
        let s = unlock_p1(&paths);
        assert!(names_in(&paths.documents()).is_empty());
        let d = s.documents();
        let id = d.put(b"invented document one", t0()).unwrap();
        assert_eq!(id, DocumentId(1));
        assert_eq!(d.get(id).unwrap().as_slice(), b"invented document one");
    }

    #[test]
    fn sweep_leaves_other_files_alone() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        std::fs::write(paths.documents().join("notes.txt"), b"invented notes").unwrap();
        std::fs::write(
            paths
                .documents()
                .join("0123456789abcdef0123456789abcdef.age.partial"),
            b"invented partial file",
        )
        .unwrap();
        s.lock();
        let _s = unlock_p1(&paths);
        assert_eq!(names_in(&paths.documents()), ["notes.txt"]);
    }

    #[test]
    fn ids_are_never_reused() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        assert_eq!(
            d.put(b"invented document one", t0()).unwrap(),
            DocumentId(1)
        );
        assert_eq!(
            d.put(b"invented document two", t0()).unwrap(),
            DocumentId(2)
        );
        s.conn()
            .execute("DELETE FROM documents WHERE id = 2", [])
            .unwrap();
        s.lock();
        let s = unlock_p1(&paths);
        assert_eq!(
            s.documents().put(b"invented document three", t0()).unwrap(),
            DocumentId(3)
        );
    }

    #[test]
    fn verify_reports_counts() {
        let (_tmp, root, _paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        d.put(b"invented document one", t0()).unwrap();
        d.put(b"invented document two", t0()).unwrap();
        let v = s.verify().unwrap();
        assert_eq!(
            (v.documents, v.key_generation, v.header_source),
            (2, 1, HeaderSource::Current)
        );
    }

    // Not in the plan's list: pins the two checks of a row that the plan left open (note
    // 0010): the length it records, and a file name of the form `put` gives.
    #[test]
    fn a_row_that_does_not_fit_its_file_is_refused() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        let d = s.documents();
        let a = d.put(b"invented document one", t0()).unwrap();
        s.conn()
            .execute("UPDATE documents SET byte_len = 20 WHERE id = 1", [])
            .unwrap();
        assert!(matches!(d.get(a), Err(Error::DocumentCorrupt)));
        assert!(matches!(d.verify_all(), Err(Error::DocumentCorrupt)));
        // A whole copy of the right file, outside `vault/`, named by the row.
        std::fs::copy(file_of(&s, a), paths.root().join("copy.age")).unwrap();
        s.conn()
            .execute(
                "UPDATE documents SET byte_len = 21, vault_file = '../copy.age' WHERE id = 1",
                [],
            )
            .unwrap();
        assert!(matches!(d.get(a), Err(Error::DocumentCorrupt)));
        assert!(matches!(d.verify_all(), Err(Error::DocumentCorrupt)));
    }

    // Not in the plan's list: pins `verify`'s page check. The last page of the database belongs
    // to a table that unlocking does not read, so the vault still opens with it damaged.
    #[test]
    fn verify_finds_a_damaged_page() {
        let (_tmp, root, paths) = fresh();
        let (s, _rk) = new_vault(&root);
        s.documents().put(b"invented document one", t0()).unwrap();
        s.conn()
            .execute_batch(
                "CREATE TABLE filler (x BLOB); INSERT INTO filler VALUES (zeroblob(20000));",
            )
            .unwrap();
        s.verify().unwrap();
        s.lock();
        let mut bytes = std::fs::read(paths.database()).unwrap();
        let in_last_page = bytes.len() - 4096 + 100;
        bytes[in_last_page] ^= 0x01;
        std::fs::write(paths.database(), &bytes).unwrap();
        let s = unlock_p1(&paths);
        assert!(matches!(
            s.verify(),
            Err(Error::Database {
                code: db::INTEGRITY
            })
        ));
    }
}
