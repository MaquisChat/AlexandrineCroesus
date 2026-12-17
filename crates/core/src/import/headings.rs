//! The column-heading words the reader knows, and the role each gives its column. A mapping
//! proposal (task 2.4) and the layout sample (task 2.14) use this one list.

/// What a column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Date,
    TransactionDate,
    Description,
    Amount,
    Debit,
    Credit,
    Balance,
    Currency,
    SourceId,
    Ignore,
}

// General knowledge of bank export headings, not read from a source: see the decision note.
const HEADINGS: &[(&str, Role)] = &[
    ("date", Role::Date),
    ("posting date", Role::Date),
    ("post date", Role::Date),
    ("posted date", Role::Date),
    ("date opération", Role::Date),
    ("date operation", Role::Date),
    ("date de l'opération", Role::Date),
    ("date comptable", Role::Date),
    ("transaction date", Role::TransactionDate),
    ("value date", Role::TransactionDate),
    ("date valeur", Role::TransactionDate),
    ("date de valeur", Role::TransactionDate),
    ("description", Role::Description),
    ("memo", Role::Description),
    ("details", Role::Description),
    ("payee", Role::Description),
    ("name", Role::Description),
    ("libellé", Role::Description),
    ("libelle", Role::Description),
    ("détail", Role::Description),
    ("detail", Role::Description),
    ("amount", Role::Amount),
    ("montant", Role::Amount),
    ("debit", Role::Debit),
    ("débit", Role::Debit),
    ("withdrawal", Role::Debit),
    ("withdrawals", Role::Debit),
    ("credit", Role::Credit),
    ("crédit", Role::Credit),
    ("deposit", Role::Credit),
    ("deposits", Role::Credit),
    ("balance", Role::Balance),
    ("running balance", Role::Balance),
    ("solde", Role::Balance),
    ("currency", Role::Currency),
    ("devise", Role::Currency),
    ("reference", Role::SourceId),
    ("reference number", Role::SourceId),
    ("référence", Role::SourceId),
    ("id", Role::SourceId),
    ("transaction id", Role::SourceId),
    ("numéro", Role::SourceId),
    ("type", Role::Ignore),
    ("category", Role::Ignore),
    ("catégorie", Role::Ignore),
    ("categorie", Role::Ignore),
    ("status", Role::Ignore),
    ("account", Role::Ignore),
    ("compte", Role::Ignore),
    ("check number", Role::Ignore),
    ("card no.", Role::Ignore),
];

/// The role of a heading cell, once trimmed and lower-cased; `None` for a word not in the list.
pub fn heading_role(cell: &str) -> Option<Role> {
    let word = cell.trim().to_lowercase();
    HEADINGS
        .iter()
        .find(|(known, _)| *known == word)
        .map(|&(_, role)| role)
}
