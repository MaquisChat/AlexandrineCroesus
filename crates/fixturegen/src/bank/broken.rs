//! `bank/broken/`: eighteen files, each a good file of the set with one deliberate fault, for
//! the readers' failure paths. Every one but `ofx-too-deep.ofx`, which is written from nothing,
//! keeps a `CANARY-` marker from the rows it keeps.

use super::{csv, ofx, qif, windows_1252};

/// The good files the faults are made in, as their writers build them before encoding.
pub(super) struct Good {
    /// `us-checking-1.csv`: the heading row, then the rows, as cells.
    pub(super) us_checking: Vec<Vec<String>>,
    /// `fr-checking-1.csv`: every line.
    pub(super) fr_checking: Vec<String>,
    /// `fr-savings-1.csv`: the heading row, then the rows, as cells.
    pub(super) fr_savings: Vec<Vec<String>>,
    /// `fr-ofx-bank-1.ofx`: the whole text.
    pub(super) fr_ofx_bank: String,
    /// `us-qif-1.qif`: its records.
    pub(super) us_qif: Vec<Vec<String>>,
}

/// The OFX reader refuses an aggregate deeper than 32; this file nests 33, `<OFX>` included.
const TOO_DEEP: usize = 33;
/// The OFX reader refuses a field longer than 65,536 bytes.
const OVERSIZED_FIELD_BYTES: usize = 65_537;
/// Five dates that read the same way day first or month first; the first is `03/04/2026`.
const AMBIGUOUS_DATES: [&str; 5] = [
    "03/04/2026",
    "04/05/2026",
    "05/06/2026",
    "06/07/2026",
    "07/08/2026",
];
/// One date only day first can read, one only month first can, and three either can.
const MIXED_DATES: [&str; 5] = [
    "13/02/2026",
    "02/13/2026",
    "03/04/2026",
    "04/05/2026",
    "05/06/2026",
];

/// Rewrites the text of every `<tag>` leaf (up to the next `<`) as `f(index, text)`.
fn map_leaves(text: &str, tag: &str, mut f: impl FnMut(usize, &str) -> String) -> String {
    let open = format!("<{tag}>");
    let mut out = String::new();
    let mut rest = text;
    let mut index = 0;
    while let Some(at) = rest.find(&open) {
        let start = at + open.len();
        let end = rest[start..].find('<').map_or(rest.len(), |e| start + e);
        out.push_str(&rest[..start]);
        out.push_str(&f(index, &rest[start..end]));
        index += 1;
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The text of the `index`-th `<tag>` leaf.
fn leaf_text(text: &str, tag: &str, index: usize) -> String {
    let mut found = None;
    map_leaves(text, tag, |i, t| {
        if i == index {
            found = Some(t.to_string());
        }
        t.to_string()
    });
    found.expect("the good file has that leaf")
}

/// `text` without its `index`-th `<tag>` leaf, tag and text both.
fn without_leaf(text: &str, tag: &str, index: usize) -> String {
    let open = format!("<{tag}>");
    let start = text
        .match_indices(&open)
        .nth(index)
        .expect("the good file has that leaf")
        .0;
    let end = text[start + open.len()..]
        .find('<')
        .map_or(text.len(), |e| start + open.len() + e);
    format!("{}{}", &text[..start], &text[end..])
}

/// The bytes of `bytes` up to a cut inside its fifth statement row: four characters into
/// that row's `NAME`.
fn cut_inside_fifth_row(bytes: &[u8]) -> Vec<u8> {
    let find = |from: usize, needle: &[u8]| {
        bytes[from..]
            .windows(needle.len())
            .position(|w| w == needle)
            .map(|p| from + p)
            .expect("the good file has five rows")
    };
    let mut at = 0;
    for _ in 0..5 {
        at = find(at, b"<STMTTRN>") + 1;
    }
    let name = find(at, b"<NAME>");
    bytes[..name + b"<NAME>".len() + 4].to_vec()
}

/// `09/03/2026` as `03/09/2026`.
fn day_first(mdy: &str) -> String {
    let parts: Vec<&str> = mdy.split('/').collect();
    format!("{}/{}/{}", parts[1], parts[0], parts[2])
}

/// The first five QIF records with their dates replaced, in order, by `dates`.
fn redated(records: &[Vec<String>], dates: [&str; 5]) -> Vec<Vec<String>> {
    records
        .iter()
        .zip(dates)
        .map(|(record, date)| {
            record
                .iter()
                .map(|line| {
                    if line.starts_with('D') {
                        format!("D{date}")
                    } else {
                        line.clone()
                    }
                })
                .collect()
        })
        .collect()
}

pub(super) fn files(good: &Good) -> Vec<(String, Vec<u8>)> {
    let named = |name: &str, bytes: Vec<u8>| (format!("bank/broken/{name}"), bytes);
    let ofx = &good.fr_ofx_bank;

    let reordered: Vec<Vec<String>> = good
        .us_checking
        .iter()
        .map(|c| vec![c[0].clone(), c[2].clone(), c[1].clone(), c[3].clone()])
        .collect();
    let mut preamble = good.fr_checking.clone();
    preamble.splice(
        3..3,
        [
            "Devise : EUR".to_string(),
            "Edité le : 01/10/2026".to_string(),
        ],
    );
    let mut footer = good.fr_checking.clone();
    footer.push("Fin du relevé".to_string());
    // The footer, `Total des opérations : N`, is the last line; without it the profile's one
    // footer line would be the last row.
    let mut no_footer = good.fr_checking.clone();
    no_footer.pop();
    let mut dates_day_first = good.us_checking.clone();
    for row in dates_day_first.iter_mut().skip(1) {
        row[0] = day_first(&row[0]);
    }
    let unknown: Vec<String> = good
        .us_checking
        .iter()
        .skip(1)
        .map(|c| [c[0].as_str(), c[1].as_str(), c[2].as_str()].join("\t"))
        .collect();
    let mut other_currency = good.fr_savings.clone();
    other_currency[2][4] = "USD".to_string();

    let first_fitid = leaf_text(ofx, "FITID", 0);
    let mut too_deep = String::from(ofx::SGML_HEADER);
    too_deep.push_str("<OFX>");
    too_deep.push_str(&"<NESTED>".repeat(TOO_DEEP - 1));
    too_deep.push_str("<CODE>0");
    too_deep.push_str(&"</NESTED>".repeat(TOO_DEEP - 1));
    too_deep.push_str("</OFX>\n");

    vec![
        named(
            "csv-utf8-not-1252.csv",
            csv::utf8(&good.fr_checking, "\r\n"),
        ),
        named(
            "csv-columns-reordered.csv",
            csv::us_checking_bytes(&reordered),
        ),
        named("csv-extra-preamble.csv", csv::fr_checking_bytes(&preamble)),
        named("csv-extra-footer.csv", csv::fr_checking_bytes(&footer)),
        named("csv-missing-footer.csv", csv::fr_checking_bytes(&no_footer)),
        named(
            "csv-day-first.csv",
            csv::us_checking_bytes(&dates_day_first),
        ),
        named("csv-unknown.csv", csv::utf8(&unknown, "\n")),
        named(
            "csv-other-currency.csv",
            csv::fr_savings_bytes(&other_currency),
        ),
        named(
            "ofx-truncated.ofx",
            cut_inside_fifth_row(&windows_1252(ofx)),
        ),
        named(
            "ofx-missing-fitid.ofx",
            windows_1252(&without_leaf(ofx, "FITID", 1)),
        ),
        named(
            "ofx-duplicate-fitid.ofx",
            windows_1252(&map_leaves(ofx, "FITID", |i, t| {
                if i == 1 {
                    first_fitid.clone()
                } else {
                    t.to_string()
                }
            })),
        ),
        named(
            "ofx-decimal-comma.ofx",
            windows_1252(&map_leaves(ofx, "TRNAMT", |_, t| t.replace('.', ","))),
        ),
        named(
            "ofx-date-timezone.ofx",
            windows_1252(&map_leaves(ofx, "DTPOSTED", |_, t| {
                format!("{t}120000[-5:EST]")
            })),
        ),
        named("ofx-too-deep.ofx", windows_1252(&too_deep)),
        named(
            "ofx-oversized-field.ofx",
            windows_1252(&map_leaves(ofx, "MEMO", |i, t| {
                if i == 0 {
                    "X".repeat(OVERSIZED_FIELD_BYTES)
                } else {
                    t.to_string()
                }
            })),
        ),
        named(
            "qif-ambiguous-dates.qif",
            qif::bytes(&redated(&good.us_qif, AMBIGUOUS_DATES)),
        ),
        named(
            "qif-mixed-dates.qif",
            qif::bytes(&redated(&good.us_qif, MIXED_DATES)),
        ),
        named(
            "qif-investment.qif",
            qif::bytes_with_type("!Type:Invst", &good.us_qif),
        ),
    ]
}
