//! The ledger tables and their rules (docs/plans/stage-2-ledger-import.md, task 2.2): what the
//! database itself refuses, what the ledger interface refuses, and the invariant check.

mod support;
use support::*;

use croesus_core::ledger::accounts::{self, NewAccount, add_account, add_institution};
use croesus_core::ledger::transactions::{from_sqlite, insert, set_splits};
use croesus_core::ledger::{AccountType, Country, InvariantReport, check_invariants, verify};
use croesus_core::money::Currency;
use croesus_core::time::now_utc_text;

#[test]
fn fresh_vault_has_two_system_categories_and_is_clean() {
    let (_dir, s) = invented_vault();
    assert_eq!(count(s.conn(), "SELECT count(*) FROM categories"), 2);
    assert_eq!(
        count(
            s.conn(),
            "SELECT count(*) FROM categories WHERE (name, kind, system_key) IN (('Uncategorised','expense','uncategorised'), ('Transfer','transfer','transfer'))"
        ),
        2
    );
    assert!(check_invariants(s.conn()).unwrap().is_clean());
}

#[test]
fn database_refuses_the_three_forbidden_changes() {
    let (_dir, mut s) = invented_vault();
    let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd);
    let t = posted(
        s.conn_mut(),
        a,
        ymd(2026, 9, 3),
        -1234,
        "CANARY-7QX2M9KA COFFEE",
    );
    let u = posted(s.conn_mut(), a, ymd(2026, 9, 4), -500, "TWO");
    let refused = |sql: &str| from_sqlite(s.conn().execute(sql, [t.0]).unwrap_err()).code();
    assert_eq!(
        refused("UPDATE transactions SET original_description = 'x' WHERE id = ?1"),
        "ledger.original_description_fixed"
    );
    assert_eq!(
        refused("UPDATE splits SET transaction_id = transaction_id + 1 WHERE transaction_id = ?1"),
        "ledger.split_transaction_fixed"
    );
    assert_eq!(
        refused("DELETE FROM splits WHERE transaction_id = ?1"),
        "ledger.last_split"
    );
    assert_eq!(
        s.conn()
            .execute("DELETE FROM transactions WHERE id = ?1", [u.0])
            .unwrap(),
        1
    ); // a whole transaction may go; its splits go with it
    assert_eq!(count(s.conn(), "SELECT count(*) FROM splits"), 1);
}

#[test]
fn interface_refuses_no_split_and_a_wrong_sum() {
    let (_dir, mut s) = invented_vault();
    let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd);
    let tx = s.conn_mut().transaction().unwrap();
    let new = new_transaction(a, ymd(2026, 9, 3), -1234, "X");
    assert_eq!(
        insert(&tx, &new, &[]).unwrap_err().code(),
        "ledger.no_splits"
    );
    assert_eq!(
        insert(&tx, &new, &[split(-1000), split(-200)])
            .unwrap_err()
            .code(),
        "ledger.split_sum"
    );
    assert_eq!(count(&tx, "SELECT count(*) FROM transactions"), 0);
    let t = insert(&tx, &new, &[split(-1000), split(-234)]).unwrap();
    assert_eq!(
        set_splits(&tx, t, &[split(-1234), split(1)], &now_utc_text())
            .unwrap_err()
            .code(),
        "ledger.split_sum"
    );
    set_splits(&tx, t, &[split(-1234)], &now_utc_text()).unwrap();
    assert_eq!(count(&tx, "SELECT count(*) FROM splits"), 1);
}

#[test]
fn invariant_check_names_each_broken_row() {
    let (_dir, mut s) = invented_vault();
    let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd);
    let none = bare_transaction(s.conn(), a);
    let sum = posted(s.conn_mut(), a, ymd(2026, 9, 3), -1234, "SUM");
    let one_way = posted(s.conn_mut(), a, ymd(2026, 9, 4), -500, "ONE WAY");
    let lone = posted(s.conn_mut(), a, ymd(2026, 9, 5), 700, "Card settlement");
    s.conn()
        .execute(
            "UPDATE splits SET amount_minor = amount_minor + 1 WHERE transaction_id = ?1",
            [sum.0],
        )
        .unwrap();
    s.conn()
        .execute(
            "UPDATE transactions SET transfer_partner_id = ?1 WHERE id = ?2",
            [sum.0, one_way.0],
        )
        .unwrap();
    s.conn()
        .execute(
            "UPDATE transactions SET source_id = 'settlement:1' WHERE id = ?1",
            [lone.0],
        )
        .unwrap();
    assert_eq!(
        check_invariants(s.conn()).unwrap(),
        InvariantReport {
            no_split: vec![none],
            split_sum: vec![sum],
            one_way_transfer: vec![one_way],
            lone_counter_entry: vec![lone]
        }
    );
}

#[test]
fn account_keeps_four_characters_and_a_deferred_card_needs_a_settling_account_in_its_currency() {
    let (_dir, s) = invented_vault();
    let main = open_account(s.conn(), "Main", AccountType::Checking, Currency::Eur);
    let usd = open_account(s.conn(), "Dollars", AccountType::Checking, Currency::Usd);
    let bank = add_institution(s.conn(), "Card Bank", Country::Fr).unwrap();
    let card = |last4: &str, kind, settled_by| NewAccount {
        institution: bank,
        name: format!("Card {last4}"),
        kind,
        currency: Currency::Eur,
        country: Country::Fr,
        number_last4: Some(last4.into()),
        settled_by,
    };
    assert_eq!(
        add_account(s.conn(), &card("00004", AccountType::Card, None))
            .unwrap_err()
            .code(),
        "ledger.account_number"
    );
    assert_eq!(
        add_account(s.conn(), &card("0005", AccountType::Card, Some(usd)))
            .unwrap_err()
            .code(),
        "ledger.deferred_card"
    );
    assert_eq!(
        add_account(s.conn(), &card("0006", AccountType::Savings, Some(main)))
            .unwrap_err()
            .code(),
        "ledger.deferred_card"
    );
    let id = add_account(s.conn(), &card("0004", AccountType::Card, Some(main))).unwrap();
    assert_eq!(
        accounts::account(s.conn(), id).unwrap().settled_by,
        Some(main)
    );
    assert_eq!(
        add_institution(s.conn(), "Card Bank", Country::Fr).unwrap(),
        bank
    );
    assert_eq!(
        add_institution(s.conn(), "Card Bank", Country::Us)
            .unwrap_err()
            .code(),
        "ledger.institution_country"
    );
}

#[test]
fn verify_runs_the_vault_checks_then_the_ledger_rules() {
    let (_dir, s) = invented_vault();
    let (report, rules) = verify(&s).unwrap();
    assert_eq!((report.documents, rules.is_clean()), (0, true));
    let a = open_account(s.conn(), "A", AccountType::Checking, Currency::Usd);
    let none = bare_transaction(s.conn(), a);
    assert_eq!(verify(&s).unwrap().1.no_split, [none]);
}
