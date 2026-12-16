//! Settings rows in the encrypted database (docs/plan.md section 5.3; docs/design.md 9.2).
//!
//! Each setting is one row of the table `settings` (`key`, `value`, both text). The setter for
//! the idle time lives on the session (task 1.6b), because lengthening it needs a `&Reauth`.

use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use crate::error::{Error, Result};
use crate::vault::db::map_sqlite;

/// The idle lock when none is set: 5 minutes (docs/design.md 9.2).
pub const IDLE_LOCK_DEFAULT_SECONDS: u32 = 300;
/// The shortest idle lock that can be set: 1 minute.
pub const IDLE_LOCK_MIN_SECONDS: u32 = 60;
/// The longest idle lock that can be set: 30 minutes (docs/design.md 9.2).
pub const IDLE_LOCK_MAX_SECONDS: u32 = 1800;

pub(crate) const IDLE_LOCK_SECONDS_KEY: &str = "idle_lock_seconds";
const BACKUP_DESTINATION_KEY: &str = "backup_destination";
const LAST_BACKUP_AT_KEY: &str = "last_backup_at";

/// The value of the setting `key`, or `None` when it is not set.
pub(crate) fn get(conn: &rusqlite::Connection, key: &str) -> Result<Option<String>> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(map_sqlite)
}

/// Sets `key` to `value`, replacing any earlier value.
pub(crate) fn set(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        [key, value],
    )
    .map_err(map_sqlite)?;
    Ok(())
}

/// Seconds without use before the vault locks: `IDLE_LOCK_DEFAULT_SECONDS` when not set.
/// A stored value that is not a whole number from `IDLE_LOCK_MIN_SECONDS` to
/// `IDLE_LOCK_MAX_SECONDS` is `settings.out_of_range key=idle_lock_seconds`: it is neither
/// clamped nor replaced by the default.
pub fn idle_lock_seconds(conn: &rusqlite::Connection) -> Result<u32> {
    let Some(text) = get(conn, IDLE_LOCK_SECONDS_KEY)? else {
        return Ok(IDLE_LOCK_DEFAULT_SECONDS);
    };
    text.parse::<u32>()
        .ok()
        .filter(|s| (IDLE_LOCK_MIN_SECONDS..=IDLE_LOCK_MAX_SECONDS).contains(s))
        .ok_or(Error::SettingOutOfRange {
            key: IDLE_LOCK_SECONDS_KEY,
        })
}

/// The folder backups go to, or `None` when the owner has not chosen one.
pub fn backup_destination(conn: &rusqlite::Connection) -> Result<Option<PathBuf>> {
    Ok(get(conn, BACKUP_DESTINATION_KEY)?.map(PathBuf::from))
}

/// Stores the folder backups go to. A path that is not UTF-8 is refused with
/// `io.failed op=path kind=InvalidInput`.
pub fn set_backup_destination(conn: &rusqlite::Connection, folder: &Path) -> Result<()> {
    let text = folder.to_str().ok_or(Error::Io {
        op: "path",
        kind: std::io::ErrorKind::InvalidInput,
    })?;
    set(conn, BACKUP_DESTINATION_KEY, text)
}

/// When the last backup was written, or `None` before the first. A stored value that is not
/// RFC 3339 is `settings.out_of_range key=last_backup_at`.
pub fn last_backup_at(conn: &rusqlite::Connection) -> Result<Option<OffsetDateTime>> {
    get(conn, LAST_BACKUP_AT_KEY)?
        .map(|text| {
            OffsetDateTime::parse(&text, &Rfc3339).map_err(|_| Error::SettingOutOfRange {
                key: LAST_BACKUP_AT_KEY,
            })
        })
        .transpose()
}

/// Stores `now` as the time of the last backup, in UTC to the whole second.
// Backups (task 1.8a) are the first users outside tests; remove this when clippy reports the
// expectation unfulfilled.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "first used outside tests by task 1.8a")
)]
pub(crate) fn set_last_backup_at(conn: &rusqlite::Connection, now: OffsetDateTime) -> Result<()> {
    set(conn, LAST_BACKUP_AT_KEY, &time_text(now)?)
}

/// `time` in UTC to the whole second, as RFC 3339 (`YYYY-MM-DDTHH:MM:SSZ`), the form the header
/// uses too. A time with no such form (before the year 0) is `io.failed op=time
/// kind=InvalidInput`.
pub(crate) fn time_text(time: OffsetDateTime) -> Result<String> {
    time.checked_to_offset(UtcOffset::UTC)
        .and_then(|t| t.replace_nanosecond(0).ok())
        .and_then(|t| t.format(&Rfc3339).ok())
        .ok_or(Error::Io {
            op: "time",
            kind: std::io::ErrorKind::InvalidInput,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::testkit::{t0, up_to_date_conn};

    #[test]
    fn idle_lock_defaults_to_300() {
        let (_dir, conn) = up_to_date_conn();
        assert_eq!(idle_lock_seconds(&conn).unwrap(), 300);
        set(&conn, "idle_lock_seconds", "120").unwrap();
        assert_eq!(idle_lock_seconds(&conn).unwrap(), 120);
    }

    #[test]
    fn backup_settings_round_trip() {
        let (_dir, conn) = up_to_date_conn();
        assert_eq!(backup_destination(&conn).unwrap(), None);
        assert_eq!(last_backup_at(&conn).unwrap(), None);
        set_backup_destination(&conn, Path::new("/invented/drive")).unwrap();
        set_last_backup_at(&conn, t0()).unwrap();
        assert_eq!(
            backup_destination(&conn).unwrap(),
            Some("/invented/drive".into())
        );
        assert_eq!(last_backup_at(&conn).unwrap(), Some(t0()));
    }

    // Added to the plan's list: a stored value that does not fit is refused, not clamped or
    // replaced by the default.
    #[test]
    fn stored_values_that_do_not_fit_are_refused() {
        let (_dir, conn) = up_to_date_conn();
        for (text, seconds) in [("60", 60), ("1800", 1800)] {
            set(&conn, "idle_lock_seconds", text).unwrap();
            assert_eq!(idle_lock_seconds(&conn).unwrap(), seconds);
        }
        for bad in ["59", "1801", "0", "-300", "300.0", "", "five minutes"] {
            set(&conn, "idle_lock_seconds", bad).unwrap();
            assert!(matches!(
                idle_lock_seconds(&conn),
                Err(Error::SettingOutOfRange {
                    key: "idle_lock_seconds"
                })
            ));
        }
        set(&conn, "last_backup_at", "2026-12-01").unwrap();
        assert!(matches!(
            last_backup_at(&conn),
            Err(Error::SettingOutOfRange {
                key: "last_backup_at"
            })
        ));
    }

    // Added to the plan's list: the refusals of step 3, and nothing is stored.
    #[cfg(unix)]
    #[test]
    fn destination_that_is_not_utf8_is_refused() {
        use std::os::unix::ffi::OsStrExt;
        let (_dir, conn) = up_to_date_conn();
        let folder = Path::new(std::ffi::OsStr::from_bytes(b"/invented/\xff"));
        assert!(matches!(
            set_backup_destination(&conn, folder),
            Err(Error::Io {
                op: "path",
                kind: std::io::ErrorKind::InvalidInput
            })
        ));
        assert_eq!(backup_destination(&conn).unwrap(), None);
    }
}
