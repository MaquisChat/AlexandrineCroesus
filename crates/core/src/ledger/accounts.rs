//! Institutions and accounts (docs/design.md section 12; stage 2 plan, task 2.2).
//!
//! One currency per account. An account keeps at most the last four characters of its number.
//! A deferred-debit card is a card account with the account that settles it, in the same
//! currency (docs/design.md section 11.1).

use rusqlite::{OptionalExtension, ToSql, params};

use super::transactions::from_sqlite;
use super::{AccountId, AccountType, Country, InstitutionId};
use crate::error::{Error, Result};
use crate::money::Currency;
use crate::time::now_utc_text;

/// An account to add. `settled_by` is set only for a deferred-debit card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAccount {
    pub institution: InstitutionId,
    pub name: String,
    pub kind: AccountType,
    pub currency: Currency,
    pub country: Country,
    pub number_last4: Option<String>,
    pub settled_by: Option<AccountId>,
}

/// A stored account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub institution: InstitutionId,
    pub name: String,
    pub kind: AccountType,
    pub currency: Currency,
    pub country: Country,
    pub number_last4: Option<String>,
    pub settled_by: Option<AccountId>,
    pub closed: bool,
}

/// The id of the institution named `name`: the one already stored under that name, or a new
/// one. A stored institution of that name in the other country is `ledger.institution_country`.
pub fn add_institution(
    conn: &rusqlite::Connection,
    name: &str,
    country: Country,
) -> Result<InstitutionId> {
    let stored: Option<(InstitutionId, Country)> = conn
        .query_row(
            "SELECT id, country FROM institutions WHERE name = ?1",
            [name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(from_sqlite)?;
    match stored {
        Some((id, stored_country)) if stored_country == country => Ok(id),
        Some(_) => Err(Error::InstitutionCountry),
        None => {
            conn.execute(
                "INSERT INTO institutions (name, country, created_at) VALUES (?1, ?2, ?3)",
                params![name, country, now_utc_text()],
            )
            .map_err(from_sqlite)?;
            Ok(InstitutionId(conn.last_insert_rowid()))
        }
    }
}

/// Adds an account and returns its id. In order: a `number_last4` that is empty or longer than
/// four characters is `ledger.account_number`; a `settled_by` for an account that is not a card
/// is `ledger.deferred_card`, and so is a settling account in another currency (one that does
/// not exist is `ledger.account_not_found`). A name already used is refused by the database
/// (`database.failed`).
pub fn add_account(conn: &rusqlite::Connection, new: &NewAccount) -> Result<AccountId> {
    if let Some(last4) = &new.number_last4
        && !(1..=4).contains(&last4.chars().count())
    {
        return Err(Error::AccountNumber);
    }
    if let Some(settling) = new.settled_by {
        if new.kind != AccountType::Card {
            return Err(Error::DeferredCard);
        }
        if account(conn, settling)?.currency != new.currency {
            return Err(Error::DeferredCard);
        }
    }
    conn.execute(
        "INSERT INTO accounts (institution_id, name, type, currency, country, number_last4, \
         deferred_debit, settled_by_account_id, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            new.institution,
            new.name,
            new.kind,
            new.currency,
            new.country,
            new.number_last4,
            new.settled_by.is_some(),
            new.settled_by,
            now_utc_text(),
        ],
    )
    .map_err(from_sqlite)?;
    Ok(AccountId(conn.last_insert_rowid()))
}

/// The account `id`; `ledger.account_not_found` when there is none.
pub fn account(conn: &rusqlite::Connection, id: AccountId) -> Result<Account> {
    account_where(conn, "id = ?1", &id)?.ok_or(Error::AccountNotFound)
}

/// The account named exactly `name`, if there is one.
pub fn account_by_name(conn: &rusqlite::Connection, name: &str) -> Result<Option<Account>> {
    account_where(conn, "name = ?1", &name)
}

/// Marks the account `id` closed; `ledger.account_not_found` when there is none. Its
/// transactions stay.
pub fn close_account(conn: &rusqlite::Connection, id: AccountId) -> Result<()> {
    let changed = conn
        .execute("UPDATE accounts SET closed = 1 WHERE id = ?1", [id])
        .map_err(from_sqlite)?;
    if changed == 0 {
        return Err(Error::AccountNotFound);
    }
    Ok(())
}

/// The one account for which `condition`, with `value` bound to `?1`, holds.
fn account_where(
    conn: &rusqlite::Connection,
    condition: &str,
    value: &dyn ToSql,
) -> Result<Option<Account>> {
    conn.query_row(
        &format!(
            "SELECT id, institution_id, name, type, currency, country, number_last4, \
             settled_by_account_id, closed FROM accounts WHERE {condition}"
        ),
        [value],
        |r| {
            Ok(Account {
                id: r.get(0)?,
                institution: r.get(1)?,
                name: r.get(2)?,
                kind: r.get(3)?,
                currency: r.get(4)?,
                country: r.get(5)?,
                number_last4: r.get(6)?,
                settled_by: r.get(7)?,
                closed: r.get(8)?,
            })
        },
    )
    .optional()
    .map_err(from_sqlite)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::testkit::up_to_date_conn;

    fn new_account(institution: InstitutionId, name: &str, last4: Option<&str>) -> NewAccount {
        NewAccount {
            institution,
            name: name.into(),
            kind: AccountType::Savings,
            currency: Currency::Eur,
            country: Country::Fr,
            number_last4: last4.map(String::from),
            settled_by: None,
        }
    }

    #[test]
    fn an_account_reads_back_whole_and_can_be_closed() {
        let (_dir, conn) = up_to_date_conn();
        let bank = add_institution(&conn, "Invented Bank FR", Country::Fr).unwrap();
        let id = add_account(&conn, &new_account(bank, "Livret", Some("0042"))).unwrap();
        let expected = Account {
            id,
            institution: bank,
            name: "Livret".into(),
            kind: AccountType::Savings,
            currency: Currency::Eur,
            country: Country::Fr,
            number_last4: Some("0042".into()),
            settled_by: None,
            closed: false,
        };
        assert_eq!(account(&conn, id).unwrap(), expected);
        assert_eq!(
            account_by_name(&conn, "Livret").unwrap(),
            Some(expected.clone())
        );
        assert_eq!(account_by_name(&conn, "livret").unwrap(), None);
        close_account(&conn, id).unwrap();
        assert!(account(&conn, id).unwrap().closed);
        assert_eq!(
            close_account(&conn, AccountId(99)).unwrap_err().code(),
            "ledger.account_not_found"
        );
        assert_eq!(
            account(&conn, AccountId(99)).unwrap_err().code(),
            "ledger.account_not_found"
        );
    }

    #[test]
    fn number_is_one_to_four_characters_and_names_are_unique() {
        let (_dir, conn) = up_to_date_conn();
        let bank = add_institution(&conn, "Invented Bank FR", Country::Fr).unwrap();
        assert_eq!(
            add_account(&conn, &new_account(bank, "Empty", Some("")))
                .unwrap_err()
                .code(),
            "ledger.account_number"
        );
        // Four characters, not four bytes.
        add_account(&conn, &new_account(bank, "Accents", Some("éàüö"))).unwrap();
        add_account(&conn, &new_account(bank, "None", None)).unwrap();
        assert_eq!(
            add_account(&conn, &new_account(bank, "None", None))
                .unwrap_err()
                .to_string(),
            "database.failed code=2067"
        );
    }

    #[test]
    fn settling_account_must_exist() {
        let (_dir, conn) = up_to_date_conn();
        let bank = add_institution(&conn, "Invented Bank FR", Country::Fr).unwrap();
        let card = NewAccount {
            kind: AccountType::Card,
            settled_by: Some(AccountId(7)),
            ..new_account(bank, "Card", Some("0004"))
        };
        assert_eq!(
            add_account(&conn, &card).unwrap_err().code(),
            "ledger.account_not_found"
        );
    }
}
