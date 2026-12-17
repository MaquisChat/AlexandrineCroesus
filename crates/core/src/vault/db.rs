//! The encrypted database `croesus.db` (docs/design.md sections 9.2 and 9.3; docs/plan.md
//! section 5.4).
//!
//! SQLCipher receives the database sub-key as a raw key, and every encryption and storage
//! setting is set explicitly and read back; none is left to the library's defaults. Changes to
//! the database are numbered files in `crates/core/migrations/`, applied in order, each in one
//! transaction, tracked by `PRAGMA user_version`. The database holds the vault identifier and
//! key generation, so a header and a database from different vaults are detected.
use std::path::Path;

use rusqlite::OptionalExtension;
use rusqlite::types::Value;
use zeroize::Zeroizing;

use super::VaultId;
use super::fault;
use super::fsutil::write_private_file;
use super::secret::{SecretBytes, to_hex};
use crate::error::{Error, Result};

/// One numbered file of `crates/core/migrations/`. A file is never edited after it is merged.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Migration {
    pub number: u32,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "read only by the test every_migration_file_is_listed_in_order"
        )
    )]
    pub name: &'static str,
    pub sql: &'static str,
}

/// Every migration file of this build, in order. Stage 1 owns `0001`; each later stage takes
/// the next free numbers.
pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration {
        number: 1,
        name: "vault",
        sql: include_str!("../../migrations/0001_vault.sql"),
    },
    // Stage 2, task 2.2: the ledger tables and the triggers that guard them.
    Migration {
        number: 2,
        name: "ledger",
        sql: include_str!("../../migrations/0002_ledger.sql"),
    },
    // Stage 2, task 2.9a: raw records, the change rows undo reads, the review queue and saved
    // mappings.
    Migration {
        number: 3,
        name: "import",
        sql: include_str!("../../migrations/0003_import.sql"),
    },
];

// `Error::Database` codes that SQLite does not give.
/// The error did not come from SQLite.
pub(crate) const NOT_SQLITE: i32 = -1;
/// A setting read back differs from the one `open` set.
pub(crate) const SETTING_DIFFERS: i32 = -2;
/// An integrity check failed.
pub(crate) const INTEGRITY: i32 = -3;

/// SQLite's result code when a file is not a database, as after a wrong key.
const SQLITE_NOTADB: i32 = 26;

/// Sent before the key: the log level first, because SQLCipher otherwise writes
/// `ERROR CORE …` lines on a wrong key (to standard error on Linux, the system log on a Mac);
/// memory wiping before the key arrives.
const BEFORE_KEY: &str = "PRAGMA cipher_log_level = NONE; PRAGMA cipher_memory_security = ON;";
/// The key statement, around 64 lower-case hex digits of the raw key.
const KEY_PREFIX: &str = "PRAGMA key = \"x'";
const KEY_SUFFIX: &str = "'\";";
/// Sent after the key. `journal_mode` (and `synchronous` after it) already read the file, so
/// with a wrong key this batch fails before the first read does (seen with SQLCipher 4.20.0).
const AFTER_KEY: &str = "PRAGMA cipher_page_size = 4096; \
     PRAGMA cipher_hmac_algorithm = HMAC_SHA512; \
     PRAGMA cipher_kdf_algorithm = PBKDF2_HMAC_SHA512; \
     PRAGMA cipher_plaintext_header_size = 0; \
     PRAGMA temp_store = MEMORY; \
     PRAGMA secure_delete = ON; \
     PRAGMA foreign_keys = ON; \
     PRAGMA journal_mode = DELETE; \
     PRAGMA synchronous = FULL;";
/// The first read of the schema.
const FIRST_READ: &str = "SELECT count(*) FROM sqlite_master;";

/// Every setting as it reads back. The last four `cipher_` settings are read back, not set:
/// SQLCipher 4's format fixes them, and the header does not record them (note 0010).
/// `cipher_use_hmac` on proves every page is checked; `fast_kdf_iter` and
/// `cipher_hmac_salt_mask` shape how the key of that check is derived from the raw key, and
/// `cipher_hmac_pgno` how the page number enters it (read back since the stage 1 security
/// review, finding F9). Setting the last three is
/// deprecated, and the salt mask is shared by the whole process.
const TEXT_SETTINGS: &[(&str, &str)] = &[
    ("cipher_log_level", "NONE"),
    ("cipher_page_size", "4096"),
    ("cipher_hmac_algorithm", "HMAC_SHA512"),
    ("cipher_kdf_algorithm", "PBKDF2_HMAC_SHA512"),
    ("cipher_plaintext_header_size", "0"),
    ("cipher_memory_security", "1"),
    ("cipher_use_hmac", "1"),
    ("fast_kdf_iter", "2"),
    ("cipher_hmac_salt_mask", "3a"),
    ("cipher_hmac_pgno", "le"),
    ("journal_mode", "delete"),
];
const INTEGER_SETTINGS: &[(&str, i64)] = &[
    ("temp_store", 2),
    ("secure_delete", 1),
    ("foreign_keys", 1),
    ("synchronous", 2),
];

/// `SqliteFailure(f, _)` becomes `Error::Database { code: f.extended_code }`, and so does
/// `SqlInputError { error: f, .. }` (`rusqlite` gives a statement that SQLite refuses at a known
/// place in the text, such as `CREATE TABLE` of a table that exists, in that form); any other
/// `rusqlite` error becomes `Database { code: NOT_SQLITE }`. Nothing of SQLite's message or of
/// the SQL text is kept.
pub(crate) fn map_sqlite(e: rusqlite::Error) -> Error {
    match e {
        rusqlite::Error::SqliteFailure(f, _) | rusqlite::Error::SqlInputError { error: f, .. } => {
            Error::Database {
                code: f.extended_code,
            }
        }
        _ => Error::Database { code: NOT_SQLITE },
    }
}

/// Opens the encrypted database at `path` with the raw 32-byte `key`, creating it (empty and
/// private) when it does not exist. Every setting is set in a fixed order and read back.
/// A wrong key fails on the first statement that reads the file (`PRAGMA journal_mode`, then
/// the first read) with `Error::HeaderDatabaseMismatch`.
pub(crate) fn open(path: &Path, key: &SecretBytes<32>) -> Result<rusqlite::Connection> {
    // SQLite creates files readable by others; the file is made private before it sees it.
    let exists = path.try_exists().map_err(|e| Error::Io {
        op: "exists",
        kind: e.kind(),
    })?;
    if !exists {
        write_private_file(path, b"")?;
    }
    let conn = rusqlite::Connection::open(path).map_err(map_sqlite)?;
    conn.execute_batch(BEFORE_KEY).map_err(map_sqlite)?;
    conn.execute_batch(&key_statement(key))
        .map_err(map_sqlite)?;
    // From here on the file is read: "not a database" means the key does not fit it.
    let reading = |e| match map_sqlite(e) {
        Error::Database {
            code: SQLITE_NOTADB,
        } => Error::HeaderDatabaseMismatch,
        other => other,
    };
    conn.execute_batch(AFTER_KEY).map_err(reading)?;
    conn.execute_batch(FIRST_READ).map_err(reading)?;
    verify_settings(&conn)?;
    Ok(conn)
}

/// `PRAGMA key = "x'<64 lower-case hex digits>'";`, written straight into a wiped buffer of
/// its final size, so it never moves and leaves no copy behind.
fn key_statement(key: &SecretBytes<32>) -> Zeroizing<String> {
    key_text(KEY_PREFIX, key, KEY_SUFFIX)
}

/// `prefix`, the 64 lower-case hex digits of `key`, then `suffix`, written straight into a
/// wiped buffer of its final size, so it never moves and leaves no copy behind.
fn key_text(prefix: &str, key: &SecretBytes<32>, suffix: &str) -> Zeroizing<String> {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = Zeroizing::new(String::with_capacity(prefix.len() + 64 + suffix.len()));
    text.push_str(prefix);
    for &byte in key.expose() {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text.push_str(suffix);
    text
}

/// Reads every setting back; a difference is `Error::Database { code: SETTING_DIFFERS }`.
pub(crate) fn verify_settings(conn: &rusqlite::Connection) -> Result<()> {
    let read = |name: &str| -> Result<Option<Value>> {
        conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, Value>(0))
            .optional()
            .map_err(map_sqlite)
    };
    for &(name, expected) in TEXT_SETTINGS {
        if read(name)? != Some(Value::Text(expected.to_string())) {
            return Err(Error::Database {
                code: SETTING_DIFFERS,
            });
        }
    }
    for &(name, expected) in INTEGER_SETTINGS {
        if read(name)? != Some(Value::Integer(expected)) {
            return Err(Error::Database {
                code: SETTING_DIFFERS,
            });
        }
    }
    Ok(())
}

/// Applies every file of `list` whose number is above `PRAGMA user_version`, in order, each in
/// one transaction together with the new `user_version`, and returns how many it applied.
/// Before the first of them, if the database already holds data (`user_version` 1 or more),
/// `before_upgrade` is called once; its error is returned unchanged and nothing is applied.
/// A database whose `user_version` is above every number in `list` is `DatabaseTooNew`.
pub(crate) fn migrate(
    conn: &mut rusqlite::Connection,
    list: &[Migration],
    before_upgrade: &mut dyn FnMut(&rusqlite::Connection) -> Result<()>,
) -> Result<u32> {
    let current = user_version(conn)?;
    refuse_too_new(current, list)?;
    let pending: Vec<&Migration> = list
        .iter()
        .filter(|m| i64::from(m.number) > current)
        .collect();
    if current >= 1 && !pending.is_empty() {
        before_upgrade(conn)?;
    }
    let mut applied = 0;
    for migration in pending {
        let tx = conn.transaction().map_err(map_sqlite)?;
        tx.execute_batch(migration.sql).map_err(map_sqlite)?;
        fault::point("migrate.applied_uncommitted")?;
        tx.execute_batch(&format!("PRAGMA user_version = {};", migration.number))
            .map_err(map_sqlite)?;
        tx.commit().map_err(map_sqlite)?;
        applied += 1;
    }
    Ok(applied)
}

/// The database's `PRAGMA user_version`: the number of the last migration applied to it.
pub(crate) fn user_version(conn: &rusqlite::Connection) -> Result<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(map_sqlite)
}

/// `DatabaseTooNew` when `user_version` is above every number in `list`: a later build has
/// upgraded the database, and this one cannot open it. `migrate` checks it, and so does
/// `backup::restore` before it changes anything (security review, finding F31).
pub(crate) fn refuse_too_new(user_version: i64, list: &[Migration]) -> Result<()> {
    let highest = list.iter().map(|m| i64::from(m.number)).max().unwrap_or(0);
    if user_version > highest {
        return Err(Error::DatabaseTooNew);
    }
    Ok(())
}

/// The first column of every row `PRAGMA <name>` returns.
pub(crate) fn pragma_rows(conn: &rusqlite::Connection, name: &str) -> Result<Vec<Value>> {
    let mut statement = conn
        .prepare(&format!("PRAGMA {name}"))
        .map_err(map_sqlite)?;
    let rows = statement.query_map([], |r| r.get(0)).map_err(map_sqlite)?;
    rows.collect::<rusqlite::Result<_>>().map_err(map_sqlite)
}

/// Writes an encrypted copy of the database behind `conn` to `dest` with `VACUUM INTO`: the
/// same key and settings, a consistent snapshot. In order: `dest` must be text, because a
/// `Path` cannot be bound as a parameter and its text can (otherwise
/// `io.failed op=path kind=InvalidInput`, and nothing is written); the file is created empty
/// and private, because SQLite would create it readable by others and accepts an empty file;
/// `VACUUM INTO`; the copy is flushed to disk. Seen with SQLCipher 4.20.0: the copy opens
/// with the same key and keeps mode `0o600`. Fails inside a transaction.
pub(crate) fn snapshot_into(conn: &rusqlite::Connection, dest: &Path) -> Result<()> {
    let text = dest.to_str().ok_or(Error::Io {
        op: "path",
        kind: std::io::ErrorKind::InvalidInput,
    })?;
    write_private_file(dest, b"")?;
    conn.execute("VACUUM INTO ?1", [text]).map_err(map_sqlite)?;
    sync_file(dest)
}

/// The cipher settings of the copy `export_rekeyed` attaches as `rotated`, as `open` sets
/// them for a database it opens.
const EXPORT_SETTINGS: &str = "PRAGMA rotated.cipher_page_size = 4096; \
     PRAGMA rotated.cipher_hmac_algorithm = HMAC_SHA512; \
     PRAGMA rotated.cipher_kdf_algorithm = PBKDF2_HMAC_SHA512; \
     PRAGMA rotated.cipher_plaintext_header_size = 0;";

/// Writes a copy of the database behind `conn` to `dest`, encrypted under the raw key
/// `new_key` (key rotation, task 1.9). In order: `dest` must be text, as for `snapshot_into`
/// (otherwise `io.failed op=path kind=InvalidInput`, and nothing is written); the source's
/// `user_version` is read; the file is created empty and private; `ATTACH DATABASE ?1 AS rotated
/// KEY ?2`, where `?2` is the text `x'<64 lower-case hex digits>'`, built in a wiped buffer and
/// bound as a parameter (SQLCipher takes text of that form as a raw key, as in `PRAGMA key`);
/// the four cipher settings of `EXPORT_SETTINGS`; `SELECT sqlcipher_export('rotated')`;
/// `PRAGMA rotated.user_version` set to the source's, because `sqlcipher_export` leaves it at 0
/// (seen with SQLCipher 4.20.0; the document id counter in `sqlite_sequence` is copied);
/// `DETACH DATABASE rotated`, also when a step after the `ATTACH` failed, whose error is then
/// the one returned; the copy is flushed to disk. Fails inside a transaction.
pub(crate) fn export_rekeyed(
    conn: &rusqlite::Connection,
    dest: &Path,
    new_key: &SecretBytes<32>,
) -> Result<()> {
    let text = dest.to_str().ok_or(Error::Io {
        op: "path",
        kind: std::io::ErrorKind::InvalidInput,
    })?;
    let user_version: i64 = conn
        .query_row("PRAGMA main.user_version", [], |r| r.get(0))
        .map_err(map_sqlite)?;
    write_private_file(dest, b"")?;
    {
        let key = key_text("x'", new_key, "'");
        conn.execute("ATTACH DATABASE ?1 AS rotated KEY ?2", [text, key.as_str()])
            .map_err(map_sqlite)?;
    }
    let exported = conn
        .execute_batch(EXPORT_SETTINGS)
        .and_then(|()| conn.query_row("SELECT sqlcipher_export('rotated')", [], |_| Ok(())))
        .and_then(|()| {
            conn.execute_batch(&format!("PRAGMA rotated.user_version = {user_version};"))
        })
        .map_err(map_sqlite);
    let detached = conn
        .execute_batch("DETACH DATABASE rotated;")
        .map_err(map_sqlite);
    exported?;
    detached?;
    sync_file(dest)
}

/// Flushes the file at `path` to disk.
fn sync_file(path: &Path) -> Result<()> {
    std::fs::File::open(path)
        .and_then(|file| file.sync_all())
        .map_err(|e| Error::Io {
            op: "sync",
            kind: e.kind(),
        })
}

/// The `vault_meta` keys of the identity.
const VAULT_ID_KEY: &str = "vault_id";
const KEY_GENERATION_KEY: &str = "key_generation";

/// Writes the `vault_meta` rows `"vault_id"` (lower-case hex) and `"key_generation"`
/// (decimal), replacing any earlier values, in one statement.
pub(crate) fn write_identity(
    conn: &rusqlite::Connection,
    id: &VaultId,
    key_generation: u64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO vault_meta (key, value) VALUES (?1, ?2), (?3, ?4) \
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        [
            VAULT_ID_KEY,
            &to_hex(&id.0),
            KEY_GENERATION_KEY,
            &key_generation.to_string(),
        ],
    )
    .map_err(map_sqlite)?;
    Ok(())
}

/// `Error::HeaderDatabaseMismatch` unless the database holds exactly this vault identifier and
/// key generation.
pub(crate) fn check_identity(
    conn: &rusqlite::Connection,
    id: &VaultId,
    key_generation: u64,
) -> Result<()> {
    let read = |key: &str| -> Result<Option<String>> {
        conn.query_row("SELECT value FROM vault_meta WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()
        .map_err(map_sqlite)
    };
    if read(VAULT_ID_KEY)? != Some(to_hex(&id.0))
        || read(KEY_GENERATION_KEY)? != Some(key_generation.to_string())
    {
        return Err(Error::HeaderDatabaseMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use crate::vault::fsutil::create_private_dir;
    use crate::vault::testkit::{assert_private, one_more, seq};

    fn key(b: u8) -> SecretBytes<32> {
        SecretBytes::from_array([b; 32])
    }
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

    /// `n` of the plan: how many migration files this build has.
    fn n() -> i64 {
        MIGRATIONS.len() as i64
    }

    /// A path for a database file (it does not exist yet) in a private folder, made with
    /// `create_private_dir` inside a new temporary folder, which itself has the default mode.
    fn db_path() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("vault");
        create_private_dir(&folder).unwrap();
        let db = folder.join("croesus.db");
        (dir, db)
    }

    /// `open(&db, &key(7))`; `CREATE TABLE t(x)`; insert the marker; close.
    fn make_marked_db(db: &Path) {
        let conn = open(db, &key(7)).unwrap();
        conn.execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES ('CANARY-7QX2M9KA');")
            .unwrap();
        drop(conn);
    }

    /// A new database opened with `open` alone.
    fn fresh() -> (tempfile::TempDir, rusqlite::Connection) {
        let (dir, db) = db_path();
        let conn = open(&db, &key(7)).unwrap();
        (dir, conn)
    }

    /// A new database brought up to date with `MIGRATIONS`.
    fn up_to_date() -> (tempfile::TempDir, rusqlite::Connection) {
        let (dir, mut conn) = fresh();
        migrate(&mut conn, MIGRATIONS, &mut |_| Ok(())).unwrap();
        (dir, conn)
    }

    #[test]
    fn file_has_no_readable_header_or_marker() {
        let (_dir, db) = db_path();
        make_marked_db(&db);
        let bytes = std::fs::read(&db).unwrap();
        assert!(!bytes.starts_with(b"SQLite format 3"));
        assert!(!bytes.windows(15).any(|w| w == b"CANARY-7QX2M9KA"));
    }

    #[cfg(unix)]
    #[test]
    fn database_file_is_private() {
        let (_dir, db) = db_path();
        assert!(!db.exists());
        make_marked_db(&db);
        assert_private(db.parent().unwrap());
    }

    #[test]
    fn wrong_key_fails_on_first_read() {
        let (_dir, db) = db_path();
        make_marked_db(&db);
        assert!(matches!(
            open(&db, &key(1)),
            Err(Error::HeaderDatabaseMismatch)
        ));
    }

    /// Points SQLCipher's log at `file` and sets its level to `WARN`, the level a new process
    /// starts with; both settings hold for the whole process.
    fn log_to(conn: &rusqlite::Connection, file: &Path) {
        let set = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(
            set(&format!("PRAGMA cipher_log = '{}'", file.display())),
            "0"
        );
        assert_eq!(set("PRAGMA cipher_log_level = WARN"), "WARN");
    }

    // SQLCipher writes its log to standard error on Linux (the system log on a Mac). A test in
    // crates/core/src/ may not start a process (scripts/check-net-boundary.sh), so the log is
    // pointed at a file and its level raised to a new process's. Both settings hold for the
    // whole process, and any other test's `open` reading the level back while it is raised
    // would fail, so this test runs alone: `just test` runs it by itself (note 0010).
    #[test]
    #[ignore = "changes SQLCipher's process-wide log settings; `just test` runs it alone"]
    fn wrong_key_prints_nothing_to_standard_error() {
        let (_dir, db) = db_path();
        make_marked_db(&db);
        let (_other, scratch) = db_path();
        let conn = open(&scratch, &key(8)).unwrap();
        let log = scratch.with_file_name("sqlcipher.log");
        log_to(&conn, &log);
        assert!(matches!(
            open(&db, &key(1)),
            Err(Error::HeaderDatabaseMismatch)
        ));
        // Back to SQLCipher's own target, which closes the file and so writes out what it
        // buffered; `open` left the level at NONE.
        let default_target = if cfg!(target_vendor = "apple") {
            "PRAGMA cipher_log = device;"
        } else {
            "PRAGMA cipher_log = stderr;"
        };
        conn.execute_batch(default_target).unwrap();
        assert_eq!(String::from_utf8(std::fs::read(&log).unwrap()).unwrap(), "");
    }

    #[test]
    fn every_setting_reads_back() {
        let (_dir, conn) = fresh();
        let text = |p: &str| {
            conn.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, String>(0))
                .unwrap()
        };
        let int = |p: &str| {
            conn.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(
            [
                text("cipher_log_level"),
                text("cipher_page_size"),
                text("cipher_hmac_algorithm"),
                text("cipher_kdf_algorithm"),
                text("cipher_plaintext_header_size"),
                text("cipher_memory_security"),
                text("cipher_use_hmac"),
                text("fast_kdf_iter"),
                text("cipher_hmac_salt_mask"),
                text("cipher_hmac_pgno"),
                text("journal_mode"),
            ],
            [
                "NONE",
                "4096",
                "HMAC_SHA512",
                "PBKDF2_HMAC_SHA512",
                "0",
                "1",
                "1",
                "2",
                "3a",
                "le",
                "delete"
            ]
        );
        assert_eq!(
            [
                int("temp_store"),
                int("secure_delete"),
                int("foreign_keys"),
                int("synchronous")
            ],
            [2, 1, 1, 2]
        );
        verify_settings(&conn).unwrap();
        conn.execute_batch("PRAGMA synchronous = OFF;").unwrap();
        assert!(matches!(
            verify_settings(&conn),
            Err(Error::Database {
                code: SETTING_DIFFERS
            })
        ));
    }

    /// The settings SQLCipher 4's format fixes and `open` does not set are read back too: a
    /// connection that numbers pages the other way in each page's check, or derives the key of
    /// that check with another count, is refused (stage 1 security review, finding F9). The
    /// third, `cipher_hmac_salt_mask`, is shared by the whole process, so it is not changed here.
    #[test]
    fn a_format_setting_left_to_the_library_is_read_back() {
        for change in ["PRAGMA cipher_hmac_pgno = be", "PRAGMA fast_kdf_iter = 3"] {
            let (_dir, conn) = fresh();
            verify_settings(&conn).unwrap();
            // Each answers with one row: SQLCipher's note that the setting is deprecated.
            conn.query_row(change, [], |_| Ok(())).unwrap();
            assert!(
                matches!(
                    verify_settings(&conn),
                    Err(Error::Database {
                        code: SETTING_DIFFERS
                    })
                ),
                "{change}"
            );
        }
    }

    #[test]
    fn migration_0001_creates_exactly_five_tables() {
        let (_dir, mut conn) = fresh();
        migrate(&mut conn, &MIGRATIONS[..1], &mut |_| Ok(())).unwrap();
        let mut names: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        names.sort();
        assert_eq!(
            names,
            ["documents", "log", "secrets", "settings", "vault_meta"]
        );
        assert!(
            conn.execute(
                "INSERT INTO log (at, code, rows) VALUES ('2026-12-01T00:00:00Z', 'test', '{\"a\":1}')",
                [],
            )
            .is_err()
        );
    }

    // Added to the plan's list: the files in crates/core/migrations/ are exactly the list, in
    // order, numbered from 1 and named `<number, four digits>_<name>.sql`.
    #[test]
    fn every_migration_file_is_listed_in_order() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
        let mut files: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        let listed: Vec<String> = MIGRATIONS
            .iter()
            .map(|m| format!("{:04}_{}.sql", m.number, m.name))
            .collect();
        assert_eq!(files, listed);
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(m.number as usize, i + 1);
            assert_eq!(
                std::fs::read_to_string(folder.join(&files[i])).unwrap(),
                m.sql
            );
        }
    }

    #[test]
    fn migrations_apply_once() {
        let (_dir, mut conn) = fresh();
        assert_eq!(
            migrate(&mut conn, MIGRATIONS, &mut |_| Ok(())).unwrap() as i64,
            n()
        );
        assert_eq!(user_version(&conn), n());
        assert_eq!(migrate(&mut conn, MIGRATIONS, &mut |_| Ok(())).unwrap(), 0);
    }

    #[test]
    fn upgrade_calls_the_backup_hook_first_and_only_when_data_exists() {
        let (_dir, mut conn) = fresh();
        let n = n();
        let more = one_more();
        let mut calls = 0;
        migrate(&mut conn, MIGRATIONS, &mut |_| {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 0); // a new database: no backup
        migrate(&mut conn, &more, &mut |c| {
            calls += 1;
            assert_eq!(user_version(c), n);
            assert!(!table_exists(c, "test_upgrade"));
            Ok(())
        })
        .unwrap();
        assert_eq!((calls, user_version(&conn)), (1, n + 1));
        migrate(&mut conn, &more, &mut |_| {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 1);
    }

    #[test]
    fn failing_hook_stops_the_upgrade() {
        let (_dir, mut conn) = up_to_date();
        assert!(matches!(
            migrate(&mut conn, &one_more(), &mut |_| Err(
                Error::UpgradeNeedsBackup
            )),
            Err(Error::UpgradeNeedsBackup)
        ));
        assert_eq!(user_version(&conn), n());
        assert!(!table_exists(&conn, "test_upgrade"));
    }

    #[test]
    fn failed_migration_rolls_back() {
        let (_dir, mut conn) = up_to_date();
        let mut list = MIGRATIONS.to_vec();
        list.push(Migration {
            number: n() as u32 + 1,
            name: "test",
            sql: "CREATE TABLE z(x); CREATE TABLE z(x);",
        });
        assert!(matches!(
            migrate(&mut conn, &list, &mut |_| Ok(())),
            Err(Error::Database { code: 1 })
        ));
        assert_eq!(user_version(&conn), n());
        assert!(!table_exists(&conn, "z"));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn interrupted_migration_rolls_back() {
        use crate::vault::fault;
        let (_dir, mut conn) = up_to_date();
        fault::arm("migrate.applied_uncommitted");
        assert!(matches!(
            migrate(&mut conn, &one_more(), &mut |_| Ok(())),
            Err(Error::InjectedFault {
                point: "migrate.applied_uncommitted"
            })
        ));
        assert_eq!(user_version(&conn), n());
        assert!(!table_exists(&conn, "test_upgrade"));
        migrate(&mut conn, &one_more(), &mut |_| Ok(())).unwrap();
        assert_eq!(user_version(&conn), n() + 1);
    }

    #[test]
    fn newer_database_is_refused() {
        let (_dir, mut conn) = fresh();
        conn.execute_batch("PRAGMA user_version = 99;").unwrap();
        assert!(matches!(
            migrate(&mut conn, MIGRATIONS, &mut |_| Ok(())),
            Err(Error::DatabaseTooNew)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_refuses_a_path_that_is_not_text() {
        use std::os::unix::ffi::OsStrExt;
        let (_dir, db) = db_path();
        let (_other, conn) = up_to_date();
        let bad = db.with_file_name(std::ffi::OsStr::from_bytes(b"\xff.db"));
        assert!(matches!(
            snapshot_into(&conn, &bad),
            Err(Error::Io {
                op: "path",
                kind: std::io::ErrorKind::InvalidInput
            })
        ));
        assert!(!bad.exists());
    }

    // Not in the plan's list (task 1.9, note 0010): the copy opens under the new key only and
    // holds the data, the settings and the `user_version`; it is private and holds no plain
    // text; nothing stays attached to the source; a path that is not text writes nothing.
    #[cfg(unix)]
    #[test]
    fn export_rekeyed_gives_a_copy_under_the_new_key_only() {
        use std::os::unix::ffi::OsStrExt;
        let (_dir, conn) = up_to_date();
        conn.execute_batch("INSERT INTO settings (key, value) VALUES ('note', 'CANARY-7QX2M9KA');")
            .unwrap();
        let (_out, copy) = db_path();
        export_rekeyed(&conn, &copy, &key(9)).unwrap();
        assert_eq!(pragma_rows(&conn, "database_list").unwrap().len(), 1);

        let bytes = std::fs::read(&copy).unwrap();
        assert!(!bytes.starts_with(b"SQLite format 3"));
        assert!(!bytes.windows(15).any(|w| w == b"CANARY-7QX2M9KA"));
        assert_private(copy.parent().unwrap());
        assert!(matches!(
            open(&copy, &key(7)),
            Err(Error::HeaderDatabaseMismatch)
        ));
        let rotated = open(&copy, &key(9)).unwrap();
        assert_eq!(user_version(&rotated), n());
        let note: String = rotated
            .query_row("SELECT value FROM settings WHERE key = 'note'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(note, "CANARY-7QX2M9KA");

        let bad = copy.with_file_name(std::ffi::OsStr::from_bytes(b"\xff.db"));
        assert!(matches!(
            export_rekeyed(&conn, &bad, &key(9)),
            Err(Error::Io {
                op: "path",
                kind: std::io::ErrorKind::InvalidInput
            })
        ));
        assert!(!bad.exists());
    }

    #[test]
    fn identity_cross_check() {
        let (_dir, conn) = up_to_date();
        write_identity(&conn, &VaultId(seq(0x00)), 1).unwrap();
        check_identity(&conn, &VaultId(seq(0x00)), 1).unwrap();
        assert!(matches!(
            check_identity(&conn, &VaultId(seq(0x01)), 1),
            Err(Error::HeaderDatabaseMismatch)
        ));
        assert!(matches!(
            check_identity(&conn, &VaultId(seq(0x00)), 2),
            Err(Error::HeaderDatabaseMismatch)
        ));
    }

    /// What SQLite reads back for a word the header records (read in the bundled source,
    /// `sqlcipher-src` 420.0.0 `sqlcipher/sqlcipher.c`, on 2026-12-17: `getSafetyLevel` and
    /// `getTempStore`; `secure_delete`, `foreign_keys` and `cipher_memory_security` read back
    /// 0 or 1). A word not listed here fails the test, so a new one comes with its number.
    fn as_read_back(field: &str, word: &str) -> String {
        let number = match (field, word) {
            ("journal_mode", mode) => return mode.to_ascii_lowercase(),
            ("synchronous", "OFF") | ("temp_store", "DEFAULT") => 0,
            ("synchronous", "NORMAL") | ("temp_store", "FILE") => 1,
            ("synchronous", "FULL") | ("temp_store", "MEMORY") => 2,
            ("synchronous", "EXTRA") => 3,
            ("secure_delete" | "foreign_keys" | "cipher_memory_security", "OFF") => 0,
            ("secure_delete" | "foreign_keys" | "cipher_memory_security", "ON") => 1,
            (
                "synchronous"
                | "temp_store"
                | "secure_delete"
                | "foreign_keys"
                | "cipher_memory_security",
                other,
            ) => panic!("database.{field}: no number for {other}"),
            (_, text) => return text.to_owned(),
        };
        number.to_string()
    }

    /// Settings `open` reads back that the header does not record: the level of SQLCipher's
    /// messages is not a property of the file, and the other four are fixed by SQLCipher 4's
    /// format (note 0010; stage 1 security review, finding F9).
    const NOT_RECORDED: &[&str] = &[
        "cipher_log_level",
        "cipher_use_hmac",
        "fast_kdf_iter",
        "cipher_hmac_salt_mask",
        "cipher_hmac_pgno",
    ];

    /// Every field of a new vault's `database` block is what its database reads back, and every
    /// setting `open` reads back is in that block or in `NOT_RECORDED`. The header and `open`
    /// keep separate lists; this ties them (stage 1 security review, finding F8).
    #[test]
    fn the_header_records_the_settings_the_database_reads_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("v");
        let (s, _rk) = crate::vault::testkit::new_vault(&root);
        let file: serde_json::Value = serde_json::from_slice(
            &std::fs::read(crate::vault::VaultPaths::new(&root).header()).unwrap(),
        )
        .unwrap();
        let read = |name: &str| match s
            .conn()
            .query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, Value>(0))
            .unwrap()
        {
            Value::Integer(n) => n.to_string(),
            Value::Text(t) => t,
            other => panic!("PRAGMA {name}: {other:?}"),
        };
        let block = file["database"].as_object().unwrap();
        for (field, value) in block {
            let recorded = match value {
                serde_json::Value::String(t) => t.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                other => panic!("database.{field}: {other}"),
            };
            assert_eq!(
                read(field),
                as_read_back(field, &recorded),
                "database.{field}"
            );
        }
        let read_back = TEXT_SETTINGS
            .iter()
            .map(|(name, _)| *name)
            .chain(INTEGER_SETTINGS.iter().map(|(name, _)| *name));
        for name in read_back {
            assert!(
                block.contains_key(name) || NOT_RECORDED.contains(&name),
                "{name} is read back by open but not recorded in the header"
            );
        }
    }
}
