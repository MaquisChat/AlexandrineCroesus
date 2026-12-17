//! The four invented OFX families: SGML (version 1.0.2) for the two French files and the US
//! QFX card, XML (version 2.2.0) for the US bank account. Both forms are built from one list of
//! nodes, so they differ only in the header and in the closing tags of leaves.

use super::{
    FR_INCOME, Family, Format, OPENING_BANK_MINOR, Period, Scenario, US_INCOME, What, compact,
    plain_amount, upper, windows_1252, with_canary,
};
use crate::accounts::US_ROUTING_NUMBER;

/// The header of an SGML file, one `KEY:VALUE` per line, then a blank line.
pub(super) const SGML_HEADER: &str = "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nSECURITY:NONE\nENCODING:USASCII\nCHARSET:1252\nCOMPRESSION:NONE\nOLDFILEUID:NONE\nNEWFILEUID:NONE\n\n";
const XML_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?OFX OFXHEADER=\"200\" VERSION=\"220\" SECURITY=\"NONE\" OLDFILEUID=\"NONE\" NEWFILEUID=\"NONE\"?>\n";

enum Node {
    Open(&'static str),
    Close(&'static str),
    Leaf(&'static str, String),
    /// A line break.
    End,
}
use Node::{Close, End, Leaf, Open};

fn leaf(tag: &'static str, text: &str) -> Node {
    Leaf(tag, text.to_string())
}

/// `&`, `<` and `>` as entities, as both forms require.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn render(nodes: &[Node], xml: bool) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            Open(tag) => out.push_str(&format!("<{tag}>")),
            Close(tag) => out.push_str(&format!("</{tag}>")),
            Leaf(tag, text) => {
                out.push_str(&format!("<{tag}>{}", escape(text)));
                if xml {
                    out.push_str(&format!("</{tag}>"));
                }
            }
            End => out.push('\n'),
        }
    }
    out
}

/// The statement tree: sign-on, one statement with the account, the rows of `period`, and the
/// ledger balance on its last day.
fn nodes(family: &Family, scenario: &Scenario, period: Period) -> Vec<Node> {
    let card = family.is_card();
    let french = family.is_french();
    let number = scenario
        .number
        .as_deref()
        .expect("an OFX family has an account number");
    let (messages, wrapper, statement) = if card {
        ("CREDITCARDMSGSRSV1", "CCSTMTTRNRS", "CCSTMTRS")
    } else {
        ("BANKMSGSRSV1", "STMTTRNRS", "STMTRS")
    };
    let mut n = vec![
        Open("OFX"),
        Open("SIGNONMSGSRSV1"),
        Open("SONRS"),
        Open("STATUS"),
        leaf("CODE", "0"),
        leaf("SEVERITY", "INFO"),
        Close("STATUS"),
        Leaf("DTSERVER", format!("{}120000", compact(period.last))),
        leaf("LANGUAGE", if french { "FRA" } else { "ENG" }),
    ];
    if family.format == Format::UsQfxCard {
        let org = scenario.bank.split(' ').next().unwrap_or(scenario.bank);
        n.extend([
            Open("FI"),
            leaf("ORG", org),
            leaf("FID", "00000"),
            Close("FI"),
            leaf("INTU.BID", "00000"),
        ]);
    }
    n.extend([Close("SONRS"), Close("SIGNONMSGSRSV1"), End]);
    n.extend([
        Open(messages),
        Open(wrapper),
        leaf("TRNUID", "1"),
        Open("STATUS"),
        leaf("CODE", "0"),
        leaf("SEVERITY", "INFO"),
        Close("STATUS"),
        Open(statement),
        leaf("CURDEF", if french { "EUR" } else { "USD" }),
        End,
    ]);
    if card {
        n.extend([
            Open("CCACCTFROM"),
            leaf("ACCTID", number),
            Close("CCACCTFROM"),
            End,
        ]);
    } else {
        n.push(Open("BANKACCTFROM"));
        if french {
            n.extend([leaf("BANKID", "00000"), leaf("BRANCHID", "00000")]);
        } else {
            n.push(leaf("BANKID", US_ROUTING_NUMBER));
        }
        n.extend([
            leaf("ACCTID", number),
            leaf("ACCTTYPE", &family.kind.to_uppercase()),
            Close("BANKACCTFROM"),
            End,
        ]);
    }
    n.extend([
        Open("BANKTRANLIST"),
        Leaf("DTSTART", compact(period.first)),
        Leaf("DTEND", compact(period.last)),
        End,
    ]);
    for row in scenario.rows_in(period) {
        let (kind, name, memo) = match row.what {
            What::Purchase(merchant) => (
                "DEBIT",
                upper(merchant),
                (family.format == Format::FrOfxBank).then(|| format!("CARTE X{}", scenario.card)),
            ),
            What::Income if french => ("CREDIT", FR_INCOME.to_string(), None),
            What::Income => ("DIRECTDEP", US_INCOME.to_string(), None),
            What::Fixed(text) => ("XFER", text.to_string(), None),
        };
        let (name, memo) = match memo {
            Some(memo) => (name, Some(with_canary(memo, row))),
            None => (with_canary(name, row), None),
        };
        n.extend([
            Open("STMTTRN"),
            leaf("TRNTYPE", kind),
            Leaf("DTPOSTED", compact(row.date)),
        ]);
        if matches!(row.what, What::Purchase(_)) {
            n.push(Leaf("DTUSER", compact(row.transaction_date())));
        }
        n.extend([
            Leaf("TRNAMT", plain_amount(row.minor)),
            leaf("FITID", &row.id),
            Leaf("NAME", name),
        ]);
        if let Some(memo) = memo {
            n.push(Leaf("MEMO", memo));
        }
        n.extend([Close("STMTTRN"), End]);
    }
    let opening = if card { 0 } else { OPENING_BANK_MINOR };
    n.extend([
        Close("BANKTRANLIST"),
        Open("LEDGERBAL"),
        Leaf(
            "BALAMT",
            plain_amount(scenario.balance_on(period.last, opening)),
        ),
        Leaf("DTASOF", compact(period.last)),
        Close("LEDGERBAL"),
        Close(statement),
        Close(wrapper),
        Close(messages),
        Close("OFX"),
        End,
    ]);
    n
}

/// The whole file as text, header included.
pub(super) fn text(family: &Family, scenario: &Scenario, period: Period) -> String {
    let xml = family.format == Format::UsOfx2Bank;
    let header = if xml { XML_HEADER } else { SGML_HEADER };
    format!("{header}{}", render(&nodes(family, scenario, period), xml))
}

/// The file's bytes: UTF-8 for the XML form, Windows-1252 for SGML, as their headers say.
pub(super) fn bytes(family: &Family, scenario: &Scenario, period: Period) -> Vec<u8> {
    let text = text(family, scenario, period);
    if family.format == Format::UsOfx2Bank {
        text.into_bytes()
    } else {
        windows_1252(&text)
    }
}
