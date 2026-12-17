//! Import profiles: how one layout of CSV file is read. A profile is written in TOML (the form
//! is `data/import-profiles/inv-fr-checking.toml`); the built-in ones are embedded at build
//! time, and an owner-made mapping is stored in the vault in the same form (task 2.9a).

use rusqlite::params;
use serde::Deserialize;

use super::detect::TextEncoding;
use super::numbers::{DecimalMark, GroupMark, NegativeStyle, NumberFormat};
use super::sha256_hex;
use crate::error::{Error, Result};
use crate::ledger::Country;
use crate::ledger::transactions::from_sqlite;
use crate::money::Currency;
use crate::time::{DateFormat, now_utc_text};

/// How a profile recognises its heading row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadingMatch {
    /// The heading cells as the layout writes them.
    Cells(Vec<String>),
    /// `heading_fingerprint` of the cells, for a heading whose words are not to be written out.
    Fingerprint(String),
}

/// The columns that carry a row's amount (numbered from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmountColumns {
    Signed { column: usize },
    Inverted { column: usize },
    DebitCredit { debit: usize, credit: usize },
}

/// Where a row's currency comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrencySource {
    /// The whole file is in this currency.
    Fixed(Currency),
    /// Each row names its currency in this column.
    Column(usize),
}

/// One CSV layout. Columns are numbered from 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Lower-case letters, digits and dashes.
    pub id: String,
    pub name: String,
    pub country: Country,
    /// `None`: detected (`detect::decode`).
    pub encoding: Option<TextEncoding>,
    /// `None`: detected (`detect::detect_separator`).
    pub separator: Option<char>,
    pub quote: char,
    pub heading: HeadingMatch,
    /// Lines the layout has above the heading row: where the heading is looked for first.
    pub skip_above: u32,
    /// Footer lines after the last row.
    pub skip_below: u32,
    pub stable_ids: bool,
    pub date_column: usize,
    pub date_format: DateFormat,
    pub transaction_date_column: Option<usize>,
    /// Joined with one space.
    pub description_columns: Vec<usize>,
    pub amount: AmountColumns,
    pub number: NumberFormat,
    pub currency: CurrencySource,
    pub source_id_column: Option<usize>,
    pub balance_column: Option<usize>,
}

/// The lower-case hex SHA-256 of the cells, each trimmed and lower-cased, joined by U+001F.
pub fn heading_fingerprint(cells: &[&str]) -> String {
    let joined = cells
        .iter()
        .map(|cell| cell.trim().to_lowercase())
        .collect::<Vec<_>>()
        .join("\u{1f}");
    sha256_hex(joined.as_bytes())
}

/// The built-in profiles: every file under `data/import-profiles/`, in id order.
pub fn built_in() -> Vec<Profile> {
    const FILES: [(&str, &str); 4] = [
        (
            "inv-fr-checking",
            include_str!("../../../../data/import-profiles/inv-fr-checking.toml"),
        ),
        (
            "inv-fr-savings",
            include_str!("../../../../data/import-profiles/inv-fr-savings.toml"),
        ),
        (
            "inv-us-card",
            include_str!("../../../../data/import-profiles/inv-us-card.toml"),
        ),
        (
            "inv-us-checking",
            include_str!("../../../../data/import-profiles/inv-us-checking.toml"),
        ),
    ];
    let mut profiles: Vec<Profile> = FILES
        .iter()
        .map(|(file, text)| {
            Profile::from_toml(text)
                .unwrap_or_else(|e| panic!("built-in import profile {file} is invalid: {e}"))
        })
        .collect();
    profiles.sort_by(|a, b| a.id.cmp(&b.id));
    profiles
}

/// How many hex characters of the heading fingerprint a mapping's id carries.
const MAPPING_ID_HEX: usize = 12;

/// Stores an owner-made mapping, a profile in the TOML form, so that the next file with its
/// heading is read by it (stage 2 plan, decision 17). The text must read as a profile
/// (`Profile::from_toml`); its id must be `mapping-` and the first 12 hex characters of its
/// heading fingerprint (`import.profile_invalid` field `id`), so the id that diagnostics show is
/// never text the owner typed; and the heading must not be a built-in profile's (field
/// `heading`). The text is stored as given; a mapping for a heading already mapped replaces it.
pub fn save_mapping(conn: &rusqlite::Connection, profile_toml: &str) -> Result<()> {
    let profile = Profile::from_toml(profile_toml)?;
    let fingerprint = profile.heading_fingerprint();
    if profile.id != format!("mapping-{}", &fingerprint[..MAPPING_ID_HEX]) {
        return Err(invalid("id"));
    }
    if built_in()
        .iter()
        .any(|built| built.heading_fingerprint() == fingerprint)
    {
        return Err(invalid("heading"));
    }
    conn.execute(
        "INSERT INTO import_mappings (heading_fingerprint, profile_toml, created_at) \
         VALUES (?1, ?2, ?3) \
         ON CONFLICT (heading_fingerprint) DO UPDATE SET profile_toml = excluded.profile_toml",
        params![fingerprint, profile_toml, now_utc_text()],
    )
    .map_err(from_sqlite)?;
    Ok(())
}

/// Every stored mapping, in the order they were first saved.
pub fn saved_mappings(conn: &rusqlite::Connection) -> Result<Vec<Profile>> {
    let texts: Vec<String> = conn
        .prepare("SELECT profile_toml FROM import_mappings ORDER BY id")
        .map_err(from_sqlite)?
        .query_map([], |r| r.get(0))
        .map_err(from_sqlite)?
        .collect::<rusqlite::Result<_>>()
        .map_err(from_sqlite)?;
    texts.iter().map(|text| Profile::from_toml(text)).collect()
}

/// The TOML form, as written. Every table refuses a key it does not know.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileText {
    id: String,
    name: String,
    country: String,
    encoding: String,
    separator: String,
    quote: String,
    heading: Option<Vec<String>>,
    heading_fingerprint: Option<String>,
    #[serde(default)]
    skip_above: u32,
    #[serde(default)]
    skip_below: u32,
    #[serde(default)]
    stable_ids: bool,
    source_id_column: Option<usize>,
    balance_column: Option<usize>,
    date: DateText,
    description: DescriptionText,
    amount: AmountText,
    currency: CurrencyText,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DateText {
    column: usize,
    format: String,
    transaction_column: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DescriptionText {
    columns: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AmountText {
    kind: String,
    column: Option<usize>,
    debit_column: Option<usize>,
    credit_column: Option<usize>,
    decimal_mark: String,
    grouping: Vec<String>,
    negative: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CurrencyText {
    fixed: Option<String>,
    column: Option<usize>,
}

fn invalid(field: &'static str) -> Error {
    Error::ProfileInvalid { field }
}

impl Profile {
    /// Reads a profile from its TOML form. Text the TOML reader refuses (a syntax error, a
    /// missing or unknown key, a value of the wrong type) is `import.profile_invalid` with
    /// field `toml`; a value outside its list, a column the amount kind does not take or lacks,
    /// a decimal mark also listed as a grouping mark, or a column past the heading's last cell
    /// is `import.profile_invalid` naming the field. No error carries the text.
    pub fn from_toml(text: &str) -> Result<Profile> {
        let form: ProfileText = toml::from_str(text).map_err(|_| invalid("toml"))?;
        let id_ok = !form.id.is_empty()
            && form
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !id_ok {
            return Err(invalid("id"));
        }
        if form.name.trim().is_empty() {
            return Err(invalid("name"));
        }
        let country = Country::from_stored(&form.country).ok_or(invalid("country"))?;
        let encoding = match form.encoding.as_str() {
            "auto" => None,
            "utf-8" => Some(TextEncoding::Utf8),
            "windows-1252" => Some(TextEncoding::Windows1252),
            _ => return Err(invalid("encoding")),
        };
        let separator = match form.separator.as_str() {
            "auto" => None,
            "," => Some(','),
            ";" => Some(';'),
            "\t" => Some('\t'),
            "|" => Some('|'),
            _ => return Err(invalid("separator")),
        };
        let quote = match form.quote.as_str() {
            "\"" => '"',
            "'" => '\'',
            _ => return Err(invalid("quote")),
        };
        let heading = match (form.heading, form.heading_fingerprint) {
            (Some(cells), None) if !cells.is_empty() => HeadingMatch::Cells(cells),
            (None, Some(hex))
                if hex.len() == 64
                    && hex
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) =>
            {
                HeadingMatch::Fingerprint(hex)
            }
            _ => return Err(invalid("heading")),
        };
        let date_format = DateFormat::from_name(&form.date.format).ok_or(invalid("date.format"))?;
        if form.description.columns.is_empty() {
            return Err(invalid("description.columns"));
        }
        let amount = match (
            form.amount.kind.as_str(),
            form.amount.column,
            form.amount.debit_column,
            form.amount.credit_column,
        ) {
            ("signed", Some(column), None, None) => AmountColumns::Signed { column },
            ("inverted", Some(column), None, None) => AmountColumns::Inverted { column },
            ("debit_credit", None, Some(debit), Some(credit)) => {
                AmountColumns::DebitCredit { debit, credit }
            }
            ("signed" | "inverted" | "debit_credit", _, _, _) => {
                return Err(invalid("amount.column"));
            }
            _ => return Err(invalid("amount.kind")),
        };
        let decimal = match form.amount.decimal_mark.as_str() {
            "." => DecimalMark::Dot,
            "," => DecimalMark::Comma,
            _ => return Err(invalid("amount.decimal_mark")),
        };
        let grouping = form
            .amount
            .grouping
            .iter()
            .map(|name| group_mark(name).ok_or(invalid("amount.grouping")))
            .collect::<Result<Vec<_>>>()?;
        let decimal_also_groups = grouping.iter().any(|mark| {
            matches!(
                (decimal, mark),
                (DecimalMark::Dot, GroupMark::Dot) | (DecimalMark::Comma, GroupMark::Comma)
            )
        });
        if decimal_also_groups {
            return Err(invalid("amount.grouping"));
        }
        let negative = form
            .amount
            .negative
            .iter()
            .map(|name| negative_style(name).ok_or(invalid("amount.negative")))
            .collect::<Result<Vec<_>>>()?;
        let currency = match (form.currency.fixed, form.currency.column) {
            (Some(code), None) => CurrencySource::Fixed(
                Currency::from_code(&code).map_err(|_| invalid("currency.fixed"))?,
            ),
            (None, Some(column)) => CurrencySource::Column(column),
            _ => return Err(invalid("currency")),
        };
        let profile = Profile {
            id: form.id,
            name: form.name,
            country,
            encoding,
            separator,
            quote,
            heading,
            skip_above: form.skip_above,
            skip_below: form.skip_below,
            stable_ids: form.stable_ids,
            date_column: form.date.column,
            date_format,
            transaction_date_column: form.date.transaction_column,
            description_columns: form.description.columns,
            amount,
            number: NumberFormat {
                decimal,
                grouping,
                negative,
            },
            currency,
            source_id_column: form.source_id_column,
            balance_column: form.balance_column,
        };
        if let HeadingMatch::Cells(cells) = &profile.heading
            && let Some(field) = profile.column_past(cells.len())
        {
            return Err(invalid(field));
        }
        Ok(profile)
    }

    /// The fingerprint of the heading row this profile reads.
    pub fn heading_fingerprint(&self) -> String {
        match &self.heading {
            HeadingMatch::Cells(cells) => {
                heading_fingerprint(&cells.iter().map(String::as_str).collect::<Vec<_>>())
            }
            HeadingMatch::Fingerprint(hex) => hex.clone(),
        }
    }

    /// The name of the first field whose column is not below `cells`, the number of cells in
    /// the heading; `None` when every column is.
    pub(crate) fn column_past(&self, cells: usize) -> Option<&'static str> {
        let mut columns: Vec<(&'static str, usize)> = vec![("date.column", self.date_column)];
        columns.extend(
            self.transaction_date_column
                .map(|c| ("date.transaction_column", c)),
        );
        columns.extend(
            self.description_columns
                .iter()
                .map(|&c| ("description.columns", c)),
        );
        match self.amount {
            AmountColumns::Signed { column } | AmountColumns::Inverted { column } => {
                columns.push(("amount.column", column));
            }
            AmountColumns::DebitCredit { debit, credit } => {
                columns.push(("amount.debit_column", debit));
                columns.push(("amount.credit_column", credit));
            }
        }
        if let CurrencySource::Column(c) = self.currency {
            columns.push(("currency.column", c));
        }
        columns.extend(self.source_id_column.map(|c| ("source_id_column", c)));
        columns.extend(self.balance_column.map(|c| ("balance_column", c)));
        columns
            .into_iter()
            .find(|&(_, column)| column >= cells)
            .map(|(field, _)| field)
    }
}

fn group_mark(name: &str) -> Option<GroupMark> {
    Some(match name {
        "space" => GroupMark::Space,
        "nbsp" => GroupMark::NoBreakSpace,
        "narrow-nbsp" => GroupMark::NarrowNoBreakSpace,
        "apostrophe" => GroupMark::Apostrophe,
        "." => GroupMark::Dot,
        "," => GroupMark::Comma,
        _ => return None,
    })
}

fn negative_style(name: &str) -> Option<NegativeStyle> {
    Some(match name {
        "leading-minus" => NegativeStyle::LeadingMinus,
        "unicode-minus" => NegativeStyle::UnicodeMinus,
        "trailing-minus" => NegativeStyle::TrailingMinus,
        "parentheses" => NegativeStyle::Parentheses,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_fingerprint_is_pinned() {
        assert_eq!(
            heading_fingerprint(&[" Date", "Description", "AMOUNT", "Balance "]),
            "5360792149f409f01feb5b17223675beca21950e74caf836c3a7bfc5e9bac031"
        );
    }

    #[test]
    fn unknown_key_and_unknown_mark_are_refused() {
        let good = include_str!("../../../../data/import-profiles/inv-fr-checking.toml");
        assert_eq!(built_in().len(), 4);
        assert_eq!(
            Profile::from_toml(&good.replace("skip_below", "skip_bellow"))
                .unwrap_err()
                .code(),
            "import.profile_invalid"
        );
        assert_eq!(
            Profile::from_toml(&good.replace("decimal_mark = \",\"", "decimal_mark = \" \""))
                .unwrap_err()
                .code(),
            "import.profile_invalid"
        );
    }

    /// The field each rule names, from changes to the reference profile. No error carries the
    /// profile's text.
    #[test]
    fn each_rule_names_its_field() {
        let good = include_str!("../../../../data/import-profiles/inv-fr-checking.toml");
        let field = |text: String| match Profile::from_toml(&text).unwrap_err() {
            Error::ProfileInvalid { field } => field,
            other => panic!("{other}"),
        };
        let changed = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            field(good.replacen(from, to, 1))
        };
        assert_eq!(changed("id = \"inv-fr-checking\"", "id = \"Inv FR\""), "id");
        assert_eq!(
            changed("name = \"Invented French current account\"", "name = \" \""),
            "name"
        );
        assert_eq!(changed("country = \"FR\"", "country = \"DE\""), "country");
        assert_eq!(changed("\"windows-1252\"", "\"latin-1\""), "encoding");
        assert_eq!(
            changed("separator = \";\"", "separator = \":\""),
            "separator"
        );
        assert_eq!(changed("quote = \"\\\"\"", "quote = \"`\""), "quote");
        let both = format!("heading_fingerprint = \"{}\"\n", "0".repeat(64));
        assert_eq!(
            changed("skip_above", &format!("{both}skip_above")),
            "heading"
        );
        assert_eq!(
            changed("format = \"DD/MM/YYYY\"", "format = \"D/M/Y\""),
            "date.format"
        );
        assert_eq!(
            changed(
                "[description]\ncolumns = [1]",
                "[description]\ncolumns = []"
            ),
            "description.columns"
        );
        assert_eq!(
            changed("kind = \"debit_credit\"", "kind = \"signed\""),
            "amount.column"
        );
        assert_eq!(
            changed("kind = \"debit_credit\"", "kind = \"sum\""),
            "amount.kind"
        );
        assert_eq!(
            changed("grouping = [\"space\"", "grouping = [\",\", \"space\""),
            "amount.grouping"
        );
        assert_eq!(
            changed("grouping = [\"space\"", "grouping = [\"tab\""),
            "amount.grouping"
        );
        assert_eq!(
            changed("[\"leading-minus\"]", "[\"minus\"]"),
            "amount.negative"
        );
        assert_eq!(
            changed("fixed = \"EUR\"", "fixed = \"GBP\""),
            "currency.fixed"
        );
        assert_eq!(
            changed("fixed = \"EUR\"", "fixed = \"EUR\"\ncolumn = 3"),
            "currency"
        );
        assert_eq!(
            changed("credit_column = 3", "credit_column = 4"),
            "amount.credit_column"
        );
        assert_eq!(
            changed("# balance_column = 3", "balance_column = 9"),
            "balance_column"
        );
        let err = Profile::from_toml("id = \"CANARY-7QX2M9KA\"").unwrap_err();
        assert_eq!(err.to_string(), "import.profile_invalid field=toml");
        assert!(!format!("{err:?}").contains("CANARY"));
    }

    #[test]
    fn built_in_profiles_read_as_written() {
        let ids: Vec<String> = built_in().into_iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            [
                "inv-fr-checking",
                "inv-fr-savings",
                "inv-us-card",
                "inv-us-checking"
            ]
        );
        let fr = &built_in()[0];
        assert_eq!(
            (
                fr.country,
                fr.encoding,
                fr.separator,
                fr.quote,
                fr.skip_above,
                fr.skip_below
            ),
            (
                Country::Fr,
                Some(TextEncoding::Windows1252),
                Some(';'),
                '"',
                3,
                1
            )
        );
        assert_eq!(
            fr.amount,
            AmountColumns::DebitCredit {
                debit: 2,
                credit: 3
            }
        );
        assert_eq!(fr.currency, CurrencySource::Fixed(Currency::Eur));
        assert_eq!(
            fr.heading_fingerprint(),
            heading_fingerprint(&["date", "libellé", "débit", "crédit"])
        );
        let savings = &built_in()[1];
        assert_eq!(
            (
                savings.encoding,
                savings.currency,
                savings.source_id_column,
                savings.stable_ids
            ),
            (None, CurrencySource::Column(4), Some(1), true)
        );
        let card = &built_in()[2];
        assert_eq!(
            (card.date_column, card.transaction_date_column, card.amount),
            (1, Some(0), AmountColumns::Inverted { column: 3 })
        );
        // A heading given by its fingerprint names the same row as the cells.
        let good = include_str!("../../../../data/import-profiles/inv-fr-checking.toml");
        let by_fingerprint = Profile::from_toml(&good.replacen(
            "heading = [\"Date\", \"Libellé\", \"Débit\", \"Crédit\"]",
            &format!("heading_fingerprint = \"{}\"", fr.heading_fingerprint()),
            1,
        ))
        .unwrap();
        assert_eq!(
            by_fingerprint.heading_fingerprint(),
            fr.heading_fingerprint()
        );
        assert_eq!(by_fingerprint.column_past(4), None);
        assert_eq!(by_fingerprint.column_past(3), Some("amount.credit_column"));
    }
}
