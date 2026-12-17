//! Log rows in the encrypted database (docs/plan.md section 5.3).
//!
//! A row is a time, a stable code and the internal row numbers the event touched: never an
//! amount, a description, a merchant or a secret (docs/plan.md section 1).

use time::OffsetDateTime;

use crate::error::Result;
use crate::settings::time_text;
use crate::vault::db::map_sqlite;

/// What happened. Each code is stable once written.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogCode {
    VaultCreated,
    PassphraseChanged,
    RecoveryUsed,
    RecoveryKeyReplaced,
    KeysRotated,
    BackupWritten,
    DatabaseUpgraded,
    /// A bank file was imported as one batch (stage 2, task 2.9a); the row is the batch's id.
    ImportCommitted,
    /// An import batch was undone (stage 2, task 2.9b); the row is the batch's id.
    ImportUndone,
}

impl LogCode {
    /// The code as it is stored, e.g. `"vault.created"`.
    pub fn as_str(&self) -> &'static str {
        match self {
            LogCode::VaultCreated => "vault.created",
            LogCode::PassphraseChanged => "vault.passphrase_changed",
            LogCode::RecoveryUsed => "vault.recovery_used",
            LogCode::RecoveryKeyReplaced => "vault.recovery_key_replaced",
            LogCode::KeysRotated => "vault.keys_rotated",
            LogCode::BackupWritten => "backup.written",
            LogCode::DatabaseUpgraded => "database.upgraded",
            LogCode::ImportCommitted => "import.committed",
            LogCode::ImportUndone => "import.undone",
        }
    }
}

/// `record_at` at the present time (docs/plan.md section 5.3 names it without a time).
pub fn record(conn: &rusqlite::Connection, code: LogCode, rows: &[i64]) -> Result<()> {
    record_at(conn, code, rows, OffsetDateTime::now_utc())
}

/// Adds a log row: `now` in UTC to the whole second as RFC 3339, the code, and `rows` as a
/// JSON array of integers (`[1,2]`, or `[]`).
pub fn record_at(
    conn: &rusqlite::Connection,
    code: LogCode,
    rows: &[i64],
    now: OffsetDateTime,
) -> Result<()> {
    let rows = format!(
        "[{}]",
        rows.iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    conn.execute(
        "INSERT INTO log (at, code, rows) VALUES (?1, ?2, ?3)",
        [time_text(now)?.as_str(), code.as_str(), rows.as_str()],
    )
    .map_err(map_sqlite)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::testkit::{t0, up_to_date_conn};
    use time::format_description::well_known::Rfc3339;

    #[test]
    fn record_at_writes_code_time_and_rows() {
        let (_dir, conn) = up_to_date_conn();
        record_at(&conn, LogCode::VaultCreated, &[1, 2], t0()).unwrap();
        assert_eq!(
            conn.query_row("SELECT at, code, rows FROM log", [], |r| Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?
            )))
            .unwrap(),
            (
                "2026-12-01T00:00:00Z".into(),
                "vault.created".into(),
                "[1,2]".into()
            )
        );
    }

    // Added to the plan's list: the codes are stored text and must not change.
    #[test]
    fn codes_are_stable_text() {
        let all = [
            LogCode::VaultCreated,
            LogCode::PassphraseChanged,
            LogCode::RecoveryUsed,
            LogCode::RecoveryKeyReplaced,
            LogCode::KeysRotated,
            LogCode::BackupWritten,
            LogCode::DatabaseUpgraded,
            LogCode::ImportCommitted,
            LogCode::ImportUndone,
        ];
        assert_eq!(
            all.map(|c| c.as_str()),
            [
                "vault.created",
                "vault.passphrase_changed",
                "vault.recovery_used",
                "vault.recovery_key_replaced",
                "vault.keys_rotated",
                "backup.written",
                "database.upgraded",
                "import.committed",
                "import.undone",
            ]
        );
    }

    // Added to the plan's list: `record` writes the present time to the whole second, and an
    // empty list as `[]`.
    #[test]
    fn record_writes_the_present_time_to_the_second() {
        let (_dir, conn) = up_to_date_conn();
        let before = OffsetDateTime::now_utc().replace_nanosecond(0).unwrap();
        record(&conn, LogCode::BackupWritten, &[]).unwrap();
        let after = OffsetDateTime::now_utc();
        let (at, code, rows) = conn
            .query_row("SELECT at, code, rows FROM log", [], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .unwrap();
        let at_time = OffsetDateTime::parse(&at, &Rfc3339).unwrap();
        assert!(before <= at_time && at_time <= after, "{at}");
        assert_eq!(at.len(), "2026-12-01T00:00:00Z".len());
        assert_eq!((code.as_str(), rows.as_str()), ("backup.written", "[]"));
    }

    // Added to the plan's list: a time with no RFC 3339 form is refused and nothing is written.
    #[test]
    fn time_before_the_year_0_is_refused() {
        let (_dir, conn) = up_to_date_conn();
        let early = time::Date::from_calendar_date(-1, time::Month::January, 1)
            .unwrap()
            .midnight()
            .assume_utc();
        assert!(matches!(
            record_at(&conn, LogCode::VaultCreated, &[-3, 0], early),
            Err(crate::error::Error::Io {
                op: "time",
                kind: std::io::ErrorKind::InvalidInput
            })
        ));
        let count: i64 = conn
            .query_row("SELECT count(*) FROM log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}
