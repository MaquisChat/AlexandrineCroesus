//! Built from invented samples; confirm against layout samples in stage 3.
//! The OFX and QFX layout handled here comes from general knowledge of the format, not from a source read for this project.
//!
//! The in-house OFX and QFX reader (stage 2 plan, task 2.5), for both forms: the older one,
//! whose `KEY:VALUE` header comes before the body and whose leaves may have no close tag, and
//! the newer one, whose XML declaration names the encoding. One tokenizer reads both. It uses no
//! XML library, follows no outside reference and processes no document type: any `<!` refuses
//! the file. A file is refused as a whole when its header, its markup, its statement or a posted
//! date cannot be read; an amount that cannot be read sends its row to review. A failure names
//! its stage and code, and for a date the record's number and the shape of each field, never a
//! value from the file.

use std::collections::BTreeSet;

use super::detect::{TextEncoding, UTF8_MARK, decode};
use super::numbers::{AmountReading, DecimalMark, NegativeStyle, NumberFormat, parse_amount};
use super::shape::{field_kind, shape};
use super::{FieldShape, ImportFailure, ParsedRow, RawRecord, ReadFile, RowReading, check_size};
use crate::error::{Error, Result};
use crate::money::Currency;
use crate::time::{DateFormat, parse_date};

/// The longest leaf text accepted, in bytes, once its entities are replaced.
pub const MAX_FIELD_BYTES: usize = 64 * 1024;

/// The most aggregates that may be open at once.
pub const MAX_DEPTH: usize = 32;

/// The profile id of every file this reader reads, OFX or QFX.
const PROFILE_ID: &str = "ofx";

/// Tags that are leaves even when blank text follows them: the older form writes these fields
/// empty with no close tag (general knowledge, listed in note 0015).
const EMPTY_LEAVES: [&str; 6] = ["NAME", "MEMO", "CHECKNUM", "REFNUM", "PAYEEID", "DTUSER"];

/// Where a bank and a card statement sit (general knowledge, listed in note 0015).
const STATEMENT_PATHS: [[&str; 4]; 2] = [
    ["OFX", "BANKMSGSRSV1", "STMTTRNRS", "STMTRS"],
    ["OFX", "CREDITCARDMSGSRSV1", "CCSTMTTRNRS", "CCSTMTRS"],
];

/// Reads an OFX or QFX statement for an account in `currency`. The size is checked first
/// (`import.too_large`); the header decides the encoding (`header_encoding`), in which text the
/// file must then be valid (`import.encoding`); the markup becomes a tree; the file must hold
/// exactly one bank or card statement, in the account's currency. Each `STMTTRN` of its
/// `BANKTRANLIST`, numbered from 1, becomes one raw record and one row.
pub fn read_ofx(bytes: &[u8], currency: Currency) -> Result<ReadFile> {
    check_size(bytes.len())?;
    let encoding = header_encoding(bytes)?;
    let (text, _) = decode(bytes, Some(encoding))?;
    let body = text.find('<').map_or("", |start| &text[start..]);
    let tree = parse(body)?;
    let statement = statement(&tree)?;
    if leaf(statement, "CURDEF") != Some(currency.code()) {
        return Err(failure("ofx.statement", "import.ofx.currency"));
    }
    let account_last4 = ["BANKACCTFROM", "CCACCTFROM"]
        .into_iter()
        .flat_map(|from| aggregates(statement, from))
        .find_map(|from| leaf(from, "ACCTID"))
        .filter(|id| !id.is_empty())
        .map(last_four);
    let closing_balance = aggregates(statement, "LEDGERBAL")
        .next()
        .and_then(|balance| {
            let date = ofx_date(leaf(balance, "DTASOF")?)?;
            match amount(leaf(balance, "BALAMT")?, currency) {
                AmountReading::Minor(minor) => Some((date, minor)),
                AmountReading::NeedsReview(_) => None,
            }
        });
    let mut raw = Vec::new();
    let mut rows = Vec::new();
    let mut ids = Vec::new();
    let mut number: u32 = 0;
    for record in aggregates(statement, "BANKTRANLIST").flat_map(|list| aggregates(list, "STMTTRN"))
    {
        number = number.saturating_add(1);
        let mut fields = Vec::new();
        flatten(record, "", &mut fields);
        let (reading, id) = read_record(number, record, &fields, currency)?;
        ids.push(id);
        raw.push(RawRecord {
            row: number,
            fields,
        });
        rows.push(reading);
    }
    let mut seen = BTreeSet::new();
    let stable_ids = ids.iter().all(|id| id.is_some_and(|id| seen.insert(id)));
    Ok(ReadFile {
        profile_id: PROFILE_ID.to_string(),
        stable_ids,
        raw,
        rows,
        closing_balance,
        account_last4,
    })
}

/// One `STMTTRN`'s row, and its `FITID` when not blank. A missing or unreadable `DTPOSTED`, or a
/// `DTUSER` that is not blank and cannot be read, is `import.ofx.date` with the record's number
/// and the shape of each of its fields.
fn read_record<'e>(
    number: u32,
    record: &'e [Element],
    fields: &[(String, String)],
    currency: Currency,
) -> Result<(RowReading, Option<&'e str>)> {
    let unreadable_date = || {
        ImportFailure {
            row: Some(number),
            fields: field_shapes(fields),
            ..ofx_failure("ofx.rows", "import.ofx.date")
        }
        .into_error()
    };
    let posted_date = leaf(record, "DTPOSTED")
        .and_then(ofx_date)
        .ok_or_else(unreadable_date)?;
    let transaction_date = match leaf(record, "DTUSER").filter(|text| !text.is_empty()) {
        None => None,
        Some(text) => Some(ofx_date(text).ok_or_else(unreadable_date)?),
    };
    let id = leaf(record, "FITID").filter(|id| !id.is_empty());
    let reading = match amount(leaf(record, "TRNAMT").unwrap_or_default(), currency) {
        AmountReading::Minor(amount_minor) => RowReading::Parsed(ParsedRow {
            row: number,
            posted_date,
            transaction_date,
            amount_minor,
            description: description(record),
            source_id: id.map(str::to_string),
        }),
        AmountReading::NeedsReview(reason) => RowReading::NeedsReview {
            row: number,
            reason,
        },
    };
    Ok((reading, id))
}

/// `NAME`, then a space and `MEMO` when `MEMO` is not empty and differs; `MEMO` alone when
/// `NAME` is absent or empty; `CHECK <CHECKNUM>` when both are; otherwise empty.
fn description(record: &[Element]) -> String {
    let text = |tag| leaf(record, tag).filter(|text| !text.is_empty());
    match (text("NAME"), text("MEMO")) {
        (Some(name), Some(memo)) if memo != name => format!("{name} {memo}"),
        (Some(name), _) => name.to_string(),
        (None, Some(memo)) => memo.to_string(),
        (None, None) => text("CHECKNUM")
            .map(|number| format!("CHECK {number}"))
            .unwrap_or_default(),
    }
}

/// An amount as OFX writes it: no grouping marks, a leading minus only, and the decimal mark
/// `,` when the text has a comma, `.` otherwise (stage 2 plan, decision 9).
fn amount(text: &str, currency: Currency) -> AmountReading {
    let decimal = if text.contains(',') {
        DecimalMark::Comma
    } else {
        DecimalMark::Dot
    };
    let format = NumberFormat {
        decimal,
        grouping: Vec::new(),
        negative: vec![NegativeStyle::LeadingMinus],
    };
    parse_amount(text, &format, currency)
}

/// The first eight characters read as `YYYYMMDD`; a time and a time zone after them are
/// ignored, so the date is never shifted.
fn ofx_date(text: &str) -> Option<::time::Date> {
    parse_date(text.get(..8)?, DateFormat::YmdCompact)
}

/// The last four characters, or all of them when there are fewer.
fn last_four(id: &str) -> String {
    let count = id.chars().count();
    id.chars().skip(count.saturating_sub(4)).collect()
}

/// The kind and shape of each field, which hold no value.
fn field_shapes(fields: &[(String, String)]) -> Vec<FieldShape> {
    fields
        .iter()
        .enumerate()
        .map(|(index, (_, text))| FieldShape {
            index,
            kind: field_kind(text),
            shape: shape(text),
        })
        .collect()
}

/// A failure of this reader, which names its profile.
fn ofx_failure(stage: &'static str, code: &'static str) -> ImportFailure {
    ImportFailure {
        profile_id: Some(PROFILE_ID.to_string()),
        ..ImportFailure::new(stage, code)
    }
}

fn failure(stage: &'static str, code: &'static str) -> Error {
    ofx_failure(stage, code).into_error()
}

/// The file's encoding, from its header, judged in this order after a UTF-8 byte-order mark and
/// white space. A file starting `OFXHEADER:` has `KEY:VALUE` lines up to the first `<`:
/// `ENCODING:UTF-8` or `ENCODING:UNICODE` is UTF-8, whatever `CHARSET` says; otherwise
/// `ENCODING:USASCII` or no `ENCODING`, with `CHARSET` `1252`, `ISO-8859-1`, `NONE` or no
/// `CHARSET`, is Windows-1252. A file starting `<?xml` takes `encoding` from that declaration:
/// `UTF-8` or none is UTF-8, `windows-1252` or `ISO-8859-1` Windows-1252. A file starting
/// `<?OFX` has no declaration and is UTF-8. Any other encoding is `import.ofx.charset`; any
/// other start, a header line with no colon or a key given twice is `import.ofx.header`. Keys,
/// values and starts are compared without regard to ASCII case.
fn header_encoding(bytes: &[u8]) -> Result<TextEncoding> {
    let bytes = bytes.strip_prefix(UTF8_MARK).unwrap_or(bytes);
    let bytes = bytes.trim_ascii_start();
    let starts = |prefix: &[u8]| {
        bytes
            .get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    if starts(b"OFXHEADER:") {
        let end = bytes.iter().position(|&b| b == b'<').unwrap_or(bytes.len());
        sgml_header_encoding(&bytes[..end])
    } else if starts(b"<?xml") {
        xml_declaration_encoding(&bytes[b"<?xml".len()..])
    } else if starts(b"<?OFX") {
        Ok(TextEncoding::Utf8)
    } else {
        Err(failure("ofx.header", "import.ofx.header"))
    }
}

/// `header_encoding` for the `KEY:VALUE` lines of the older form.
fn sgml_header_encoding(header: &[u8]) -> Result<TextEncoding> {
    let header_failure = || failure("ofx.header", "import.ofx.header");
    let mut encoding = None;
    let mut charset = None;
    for line in header.split(|&b| b == b'\n' || b == b'\r') {
        let line = line.trim_ascii();
        if line.is_empty() {
            continue;
        }
        let colon = line
            .iter()
            .position(|&b| b == b':')
            .ok_or_else(header_failure)?;
        let key = line[..colon].trim_ascii();
        let value = line[colon + 1..].trim_ascii();
        let slot = if key.eq_ignore_ascii_case(b"ENCODING") {
            &mut encoding
        } else if key.eq_ignore_ascii_case(b"CHARSET") {
            &mut charset
        } else {
            continue;
        };
        if slot.replace(value).is_some() {
            return Err(header_failure());
        }
    }
    let is = |value: Option<&[u8]>, names: &[&[u8]]| {
        value.is_some_and(|value| names.iter().any(|name| value.eq_ignore_ascii_case(name)))
    };
    if is(encoding, &[b"UTF-8", b"UNICODE"]) {
        return Ok(TextEncoding::Utf8);
    }
    if (encoding.is_none() || is(encoding, &[b"USASCII"]))
        && (charset.is_none() || is(charset, &[b"1252", b"ISO-8859-1", b"NONE"]))
    {
        return Ok(TextEncoding::Windows1252);
    }
    Err(failure("ofx.header", "import.ofx.charset"))
}

/// `header_encoding` for an XML declaration; `declaration` follows its `<?xml`. A declaration
/// with no `?>`, or whose attributes are not `name="value"` or `name='value'`, is
/// `import.ofx.header`.
fn xml_declaration_encoding(declaration: &[u8]) -> Result<TextEncoding> {
    let header_failure = || failure("ofx.header", "import.ofx.header");
    let end = declaration
        .windows(2)
        .position(|pair| pair == b"?>")
        .ok_or_else(header_failure)?;
    let mut rest = declaration[..end].trim_ascii_start();
    let mut encoding = None;
    while !rest.is_empty() {
        let name_end = rest
            .iter()
            .position(|&b| b == b'=' || b.is_ascii_whitespace())
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        rest = rest[name_end..].trim_ascii_start();
        rest = rest
            .strip_prefix(b"=")
            .ok_or_else(header_failure)?
            .trim_ascii_start();
        let quote = match rest.first() {
            Some(&quote @ (b'"' | b'\'')) => quote,
            _ => return Err(header_failure()),
        };
        let close = rest[1..]
            .iter()
            .position(|&b| b == quote)
            .ok_or_else(header_failure)?;
        let value = &rest[1..1 + close];
        rest = rest[close + 2..].trim_ascii_start();
        if name.is_empty() {
            return Err(header_failure());
        }
        if name.eq_ignore_ascii_case(b"encoding") && encoding.replace(value).is_some() {
            return Err(header_failure());
        }
    }
    match encoding {
        None => Ok(TextEncoding::Utf8),
        Some(value) if value.eq_ignore_ascii_case(b"UTF-8") => Ok(TextEncoding::Utf8),
        Some(value)
            if value.eq_ignore_ascii_case(b"windows-1252")
                || value.eq_ignore_ascii_case(b"ISO-8859-1") =>
        {
            Ok(TextEncoding::Windows1252)
        }
        Some(_) => Err(failure("ofx.header", "import.ofx.charset")),
    }
}

/// One piece of the body. Tag names are ASCII letters, digits and dots, upper-cased.
enum Token<'t> {
    Open(String),
    Close(String),
    Text(&'t str),
}

/// The tokenizer for both forms: open tags, close tags and text. `<?…?>` is skipped; any `<!`
/// is `import.ofx.markup`, as is a tag whose name is empty or holds any other character; input
/// that ends inside a tag is `import.ofx.truncated`. It stops after its first failure.
struct Tokens<'t> {
    text: &'t str,
    at: usize,
}

impl<'t> Iterator for Tokens<'t> {
    type Item = Result<Token<'t>>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let rest = &self.text[self.at..];
            if rest.is_empty() {
                return None;
            }
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.at += end;
                return Some(Ok(Token::Text(&rest[..end])));
            }
            if let Some(instruction) = rest.strip_prefix("<?") {
                let Some(end) = instruction.find("?>") else {
                    return Some(Err(self.stop("import.ofx.truncated")));
                };
                self.at += "<?".len() + end + "?>".len();
                continue;
            }
            if rest.starts_with("<!") {
                return Some(Err(self.stop("import.ofx.markup")));
            }
            let Some(end) = rest.find('>') else {
                return Some(Err(self.stop("import.ofx.truncated")));
            };
            let inner = &rest[1..end];
            let (close, name) = match inner.strip_prefix('/') {
                Some(name) => (true, name),
                None => (false, inner),
            };
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.') {
                return Some(Err(self.stop("import.ofx.markup")));
            }
            self.at += end + 1;
            let name = name.to_ascii_uppercase();
            return Some(Ok(if close {
                Token::Close(name)
            } else {
                Token::Open(name)
            }));
        }
    }
}

impl Tokens<'_> {
    /// A markup failure; the tokenizer yields nothing after it.
    fn stop(&mut self, code: &'static str) -> Error {
        self.at = self.text.len();
        failure("ofx.markup", code)
    }
}

/// A leaf with its text, or an aggregate with its children.
struct Element {
    tag: String,
    content: Content,
}

enum Content {
    Leaf(String),
    Aggregate(Vec<Element>),
}

/// The body as a tree. An open tag followed by non-blank text is a leaf, and a close tag of the
/// same name directly after the text is consumed; so is one of `EMPTY_LEAVES` followed by blank
/// text, with empty text. Any other open tag is an aggregate, pushed on a stack. Leaf text is
/// trimmed, then its entities replaced (`replace_entities`). A close tag that is not the top
/// of the stack, or non-blank text after a close tag, is `import.ofx.structure`; more than
/// `MAX_DEPTH` aggregates open is `import.ofx.depth`; a leaf text above `MAX_FIELD_BYTES` is
/// `import.ofx.field_too_large`; the end of input with the stack not empty is
/// `import.ofx.truncated`. Unknown tags are read like any other and left for the caller to
/// ignore.
fn parse(body: &str) -> Result<Vec<Element>> {
    let markup_failure = |code| failure("ofx.markup", code);
    let mut tokens = Tokens { text: body, at: 0 }.peekable();
    let mut open: Vec<(String, Vec<Element>)> = Vec::new();
    let mut top: Vec<Element> = Vec::new();
    while let Some(token) = tokens.next() {
        match token? {
            Token::Text(text) => {
                if !text.trim().is_empty() {
                    return Err(markup_failure("import.ofx.structure"));
                }
            }
            Token::Close(tag) => {
                let Some((name, children)) = open.pop() else {
                    return Err(markup_failure("import.ofx.structure"));
                };
                if name != tag {
                    return Err(markup_failure("import.ofx.structure"));
                }
                let element = Element {
                    tag,
                    content: Content::Aggregate(children),
                };
                open.last_mut()
                    .map_or(&mut top, |(_, children)| children)
                    .push(element);
            }
            Token::Open(tag) => {
                let text = match tokens.peek() {
                    Some(Ok(Token::Text(text))) => {
                        let text = text.trim();
                        tokens.next();
                        text
                    }
                    _ => "",
                };
                if text.is_empty() && !EMPTY_LEAVES.contains(&tag.as_str()) {
                    if open.len() >= MAX_DEPTH {
                        return Err(markup_failure("import.ofx.depth"));
                    }
                    open.push((tag, Vec::new()));
                    continue;
                }
                let text = replace_entities(text);
                if text.len() > MAX_FIELD_BYTES {
                    return Err(markup_failure("import.ofx.field_too_large"));
                }
                if matches!(tokens.peek(), Some(Ok(Token::Close(close))) if *close == tag) {
                    tokens.next();
                }
                let element = Element {
                    tag,
                    content: Content::Leaf(text),
                };
                open.last_mut()
                    .map_or(&mut top, |(_, children)| children)
                    .push(element);
            }
        }
    }
    if !open.is_empty() {
        return Err(markup_failure("import.ofx.truncated"));
    }
    Ok(top)
}

/// `text` with `&amp; &lt; &gt; &quot; &apos;`, `&#N;` and `&#xN;` replaced; every other `&`,
/// a number that names no character included, stays as written.
fn replace_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        match entity(rest) {
            Some((c, length)) => {
                out.push(c);
                rest = &rest[length..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The character the entity at the start of `text` stands for, and the entity's length.
fn entity(text: &str) -> Option<(char, usize)> {
    const NAMED: [(&str, char); 5] = [
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
    ];
    if let Some((name, c)) = NAMED.iter().find(|(name, _)| text.starts_with(name)) {
        return Some((*c, name.len()));
    }
    let (digits, radix, start) = if let Some(digits) = text.strip_prefix("&#x") {
        (digits, 16, 3)
    } else {
        (text.strip_prefix("&#")?, 10, 2)
    };
    let length = digits.chars().take_while(|c| c.is_digit(radix)).count();
    if length == 0 || !digits[length..].starts_with(';') {
        return None;
    }
    let value = u32::from_str_radix(&digits[..length], radix).ok()?;
    Some((char::from_u32(value)?, start + length + 1))
}

/// The text of the first leaf named `tag` among `children`.
fn leaf<'e>(children: &'e [Element], tag: &str) -> Option<&'e str> {
    children.iter().find_map(|element| match &element.content {
        Content::Leaf(text) if element.tag == tag => Some(text.as_str()),
        _ => None,
    })
}

/// The children of each aggregate named `tag` among `children`, in order.
fn aggregates<'e>(children: &'e [Element], tag: &'e str) -> impl Iterator<Item = &'e [Element]> {
    children
        .iter()
        .filter_map(move |element| match &element.content {
            Content::Aggregate(inner) if element.tag == tag => Some(inner.as_slice()),
            _ => None,
        })
}

/// The children of the one statement at either of `STATEMENT_PATHS`; none or several is
/// `import.ofx.statement_count`.
fn statement(tree: &[Element]) -> Result<&[Element]> {
    let mut found = STATEMENT_PATHS.iter().flat_map(|path| {
        path.iter().fold(vec![tree], |level, tag| {
            level
                .into_iter()
                .flat_map(|children| aggregates(children, tag))
                .collect()
        })
    });
    match (found.next(), found.next()) {
        (Some(statement), None) => Ok(statement),
        _ => Err(failure("ofx.statement", "import.ofx.statement_count")),
    }
}

/// Every leaf under `children` as (tag, text), in order; a leaf inside a nested aggregate is
/// named by its path from `children`, e.g. `PAYEE/NAME`.
fn flatten(children: &[Element], prefix: &str, out: &mut Vec<(String, String)>) {
    for element in children {
        let name = if prefix.is_empty() {
            element.tag.clone()
        } else {
            format!("{prefix}/{}", element.tag)
        };
        match &element.content {
            Content::Leaf(text) => out.push((name, text.clone())),
            Content::Aggregate(inner) => flatten(inner, &name, out),
        }
    }
}

/// The tests' window onto the tokenizer and the tree: the text of the first leaf named `tag`
/// anywhere in `body`, depth first.
#[cfg(test)]
fn leaf_text(body: &str, tag: &str) -> Result<Option<String>> {
    fn find(elements: &[Element], tag: &str) -> Option<String> {
        elements.iter().find_map(|element| match &element.content {
            Content::Leaf(text) if element.tag == tag => Some(text.clone()),
            Content::Leaf(_) => None,
            Content::Aggregate(inner) => find(inner, tag),
        })
    }
    Ok(find(&parse(body)?, tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_decides_the_encoding_in_a_fixed_order() {
        let enc = |h: &str| header_encoding(h.as_bytes()).map_err(|e| e.code());
        assert_eq!(
            enc("OFXHEADER:100\nENCODING:UTF-8\nCHARSET:NONE\n\n<OFX>"),
            Ok(TextEncoding::Utf8)
        );
        // An É written in UTF-8 stays É.
        assert_eq!(
            enc("OFXHEADER:100\nENCODING:UNICODE\nCHARSET:1252\n\n<OFX>"),
            Ok(TextEncoding::Utf8)
        );
        for c in [
            "CHARSET:1252\n",
            "CHARSET:ISO-8859-1\n",
            "CHARSET:NONE\n",
            "",
        ] {
            assert_eq!(
                enc(&format!("OFXHEADER:100\nENCODING:USASCII\n{c}\n<OFX>")),
                Ok(TextEncoding::Windows1252)
            );
        }
        assert_eq!(
            enc("OFXHEADER:100\nENCODING:USASCII\nCHARSET:8859-15\n\n<OFX>"),
            Err("import.ofx.charset")
        );
        assert_eq!(
            enc("<?xml version=\"1.0\" encoding=\"KOI8-R\"?>"),
            Err("import.ofx.charset")
        );
        assert_eq!(enc("Date,Amount"), Err("import.ofx.header"));
    }

    #[test]
    fn entities_bare_ampersands_both_forms_and_refused_markup() {
        assert_eq!(
            leaf_text(
                "<OFX><NAME>AT&T &amp; CO &#233;&#xE9; &lt;x&gt; &quot;&apos; &nbsp;</OFX>",
                "NAME"
            )
            .unwrap()
            .unwrap(),
            "AT&T & CO éé <x> \"' &nbsp;"
        );
        for body in [
            "<OFX><A><B>1\n<C>2\n</A></OFX>",
            "<OFX><A><B>1</B><C>2</C></A></OFX>",
        ] {
            assert_eq!(leaf_text(body, "C").unwrap().unwrap(), "2");
        }
        assert_eq!(
            leaf_text("<!DOCTYPE OFX SYSTEM \"x\"><OFX><A>1</OFX>", "A")
                .unwrap_err()
                .code(),
            "import.ofx.markup"
        );
        let empty_memo = "<OFX><STMTTRN><NAME>A<MEMO>\n<FITID>7</STMTTRN></OFX>";
        assert_eq!(leaf_text(empty_memo, "MEMO").unwrap().unwrap(), "");
        assert_eq!(leaf_text(empty_memo, "FITID").unwrap().unwrap(), "7");
        // Input that ends inside a tag.
        assert_eq!(
            leaf_text("<OFX><NAME>A</OF", "NAME").unwrap_err().code(),
            "import.ofx.truncated"
        );
    }

    // Tests added beside the plan's (note 0015).

    /// An older-form dollar statement holding `transactions`, with an account number and a
    /// closing balance; every value is invented.
    fn statement_file(transactions: &str) -> Vec<u8> {
        format!(
            "OFXHEADER:100\nENCODING:USASCII\nCHARSET:1252\n\n<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS>\
             <CURDEF>USD<BANKACCTFROM><ACCTID>42</BANKACCTFROM><BANKTRANLIST>{transactions}\
             </BANKTRANLIST><LEDGERBAL><BALAMT>1,5<DTASOF>20261001</LEDGERBAL></STMTRS>\
             </STMTTRNRS></BANKMSGSRSV1></OFX>"
        )
        .into_bytes()
    }

    fn read(transactions: &str) -> Result<ReadFile> {
        read_ofx(&statement_file(transactions), Currency::Usd)
    }

    fn parsed(file: &ReadFile) -> Vec<&ParsedRow> {
        file.rows
            .iter()
            .filter_map(|row| match row {
                RowReading::Parsed(p) => Some(p),
                RowReading::NeedsReview { .. } => None,
            })
            .collect()
    }

    #[test]
    fn rows_take_their_fields_as_stated() {
        let file = read(
            "<STMTTRN><DTPOSTED>20261001<DTUSER><TRNAMT>-4.5<FITID>A1<NAME>QUILL<MEMO>QUILL</STMTTRN>\
             <STMTTRN><DTPOSTED>20261002<DTUSER>20260930<TRNAMT>12<MEMO>NIB</STMTTRN>\
             <STMTTRN><DTPOSTED>20261003<TRNAMT>-80.00<CHECKNUM>1007<PAYEE><NAME>INKWELL</PAYEE></STMTTRN>\
             <STMTTRN><DTPOSTED>20261004<TRNAMT>+3.00<FITID>A4</STMTTRN>\
             <STMTTRN><DTPOSTED>20261005<FITID>A5<NAME>BLOTTER</STMTTRN>",
        )
        .unwrap();
        assert_eq!(file.raw.len(), file.rows.len());
        let rows = parsed(&file);
        let date = |d| crate::time::ymd(2026, 10, d).unwrap();
        assert_eq!(
            rows.iter()
                .map(|p| (
                    p.posted_date,
                    p.transaction_date,
                    p.amount_minor,
                    p.description.as_str(),
                    p.source_id.as_deref()
                ))
                .collect::<Vec<_>>(),
            [
                (date(1), None, -450, "QUILL", Some("A1")),
                (
                    date(2),
                    Some(crate::time::ymd(2026, 9, 30).unwrap()),
                    1200,
                    "NIB",
                    None
                ),
                (date(3), None, -8000, "CHECK 1007", None),
            ]
        );
        assert_eq!(
            file.rows[3..],
            [
                RowReading::NeedsReview {
                    row: 4,
                    reason: "amount.malformed"
                },
                RowReading::NeedsReview {
                    row: 5,
                    reason: "amount.empty"
                }
            ]
        );
        assert_eq!(
            file.raw[2].fields,
            [
                ("DTPOSTED", "20261003"),
                ("TRNAMT", "-80.00"),
                ("CHECKNUM", "1007"),
                ("PAYEE/NAME", "INKWELL")
            ]
            .map(|(tag, text)| (tag.to_string(), text.to_string()))
        );
        assert!(!file.stable_ids);
        assert_eq!(file.account_last4.as_deref(), Some("42"));
        assert_eq!(file.closing_balance, Some((date(1), 150)));
        assert!(read("").unwrap().rows.is_empty());
        // A blank identifier is none; in the older form it is an aggregate and breaks the file.
        let blank = read(
            "<STMTTRN><DTPOSTED>20261001</DTPOSTED><TRNAMT>1</TRNAMT><FITID> </FITID></STMTTRN>",
        )
        .unwrap();
        assert_eq!(parsed(&blank)[0].source_id, None);
        assert_eq!(
            read("<STMTTRN><DTPOSTED>20261001<TRNAMT>1<FITID> <NAME>QUILL</STMTTRN>")
                .unwrap_err()
                .code(),
            "import.ofx.structure"
        );
    }

    #[test]
    fn a_bad_date_fails_with_the_record_number_and_shapes_only() {
        let err = read(
            "<STMTTRN><DTPOSTED>20261001<TRNAMT>-1.00<NAME>QUILL</STMTTRN>\
             <STMTTRN><DTPOSTED>20261002<DTUSER>2026-10-01<TRNAMT>-2.00<NAME>SECRETWORD</STMTTRN>",
        )
        .unwrap_err();
        let failure = err.import_failure().unwrap();
        assert_eq!(
            (
                failure.stage,
                failure.code,
                failure.profile_id.as_deref(),
                failure.row
            ),
            ("ofx.rows", "import.ofx.date", Some("ofx"), Some(2))
        );
        assert_eq!(
            failure
                .fields
                .iter()
                .map(|f| f.shape.as_str())
                .collect::<Vec<_>>(),
            ["d{8}", "dddd-dd-dd", "-d.dd", "A{10}"]
        );
        assert!(!format!("{err} {err:?}").contains("SECRETWORD"));
        assert_eq!(
            read("<STMTTRN><DTPOSTED>2026100<TRNAMT>1</STMTTRN>")
                .unwrap_err()
                .code(),
            "import.ofx.date"
        );
    }

    #[test]
    fn statements_structure_and_markup_are_judged_strictly() {
        let code = |body: &str| {
            let file = format!("OFXHEADER:100\n\n{body}");
            read_ofx(file.as_bytes(), Currency::Usd).unwrap_err()
        };
        let statement = "<STMTTRNRS><STMTRS><CURDEF>USD</STMTRS></STMTTRNRS>";
        for (body, expected) in [
            ("<OFX></OFX>", "import.ofx.statement_count"),
            (
                &format!("<OFX><BANKMSGSRSV1>{statement}{statement}</BANKMSGSRSV1></OFX>"),
                "import.ofx.statement_count",
            ),
            (
                "<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>",
                "import.ofx.structure",
            ),
            ("<OFX><A>1</A>stray</OFX>", "import.ofx.structure"),
            ("<OFX></OFX></OFX>", "import.ofx.structure"),
            ("<OFX><A B=\"1\">2</OFX>", "import.ofx.markup"),
            ("<OFX><>1</OFX>", "import.ofx.markup"),
            ("<OFX><A_B>1</OFX>", "import.ofx.markup"),
            ("<OFX><?PI", "import.ofx.truncated"),
            ("<OFX><A>1", "import.ofx.truncated"),
        ] {
            let err = code(body);
            assert_eq!(err.code(), expected, "{body}");
            assert_eq!(
                err.import_failure().unwrap().profile_id.as_deref(),
                Some("ofx")
            );
        }
        let card = "<OFX><CREDITCARDMSGSRSV1><CCSTMTTRNRS><CCSTMTRS><CURDEF>EUR</CCSTMTRS>\
                    </CCSTMTTRNRS></CREDITCARDMSGSRSV1></OFX>";
        assert_eq!(code(card).code(), "import.ofx.currency");
        // Tag names are read without regard to case.
        let lower = "OFXHEADER:100\n\n<ofx><creditcardmsgsrsv1><ccstmttrnrs><ccstmtrs><curdef>EUR\
                     </ccstmtrs></ccstmttrnrs></creditcardmsgsrsv1></ofx>";
        let file = read_ofx(lower.as_bytes(), Currency::Eur).unwrap();
        assert_eq!((file.account_last4, file.closing_balance), (None, None));
    }

    #[test]
    fn depth_and_field_size_stop_exactly_at_their_limits() {
        let nested = |depth: usize| format!("{}<C>0", "<A>".repeat(depth));
        assert_eq!(
            leaf_text(
                &format!("{}{}", nested(MAX_DEPTH), "</A>".repeat(MAX_DEPTH)),
                "C"
            )
            .unwrap()
            .unwrap(),
            "0"
        );
        assert_eq!(
            leaf_text(&nested(MAX_DEPTH + 1), "C").unwrap_err().code(),
            "import.ofx.depth"
        );
        let field = |bytes: usize| format!("<OFX><NAME>{}&amp;</OFX>", "N".repeat(bytes - 1));
        assert_eq!(
            leaf_text(&field(MAX_FIELD_BYTES), "NAME")
                .unwrap()
                .unwrap()
                .len(),
            MAX_FIELD_BYTES
        );
        assert_eq!(
            leaf_text(&field(MAX_FIELD_BYTES + 1), "NAME")
                .unwrap_err()
                .code(),
            "import.ofx.field_too_large"
        );
    }

    #[test]
    fn header_details() {
        let enc = |h: &[u8]| header_encoding(h).map_err(|e| e.code());
        assert_eq!(
            enc(b"<?xml version='1.0' encoding='windows-1252'?><OFX>"),
            Ok(TextEncoding::Windows1252)
        );
        assert_eq!(
            enc(b"<?xml version=\"1.0\" encoding = \"iso-8859-1\" ?>"),
            Ok(TextEncoding::Windows1252)
        );
        assert_eq!(enc(b"<?xml version=\"1.0\"?>"), Ok(TextEncoding::Utf8));
        assert_eq!(enc(b"<?OFX OFXHEADER=\"200\"?>"), Ok(TextEncoding::Utf8));
        assert_eq!(
            enc(b"\xEF\xBB\xBF \r\nofxheader:100\r\ncharset:none\r\n<OFX>"),
            Ok(TextEncoding::Windows1252)
        );
        assert_eq!(
            enc(b"OFXHEADER:100\nENCODING:UTF-8\nENCODING:USASCII\n<OFX>"),
            Err("import.ofx.header")
        );
        assert_eq!(
            enc(b"OFXHEADER:100\nNOT A HEADER LINE\n<OFX>"),
            Err("import.ofx.header")
        );
        assert_eq!(enc(b"<?xml version=\"1.0\""), Err("import.ofx.header"));
        assert_eq!(enc(b"<?xml version=1.0?>"), Err("import.ofx.header"));
        assert_eq!(enc(b"<OFX>"), Err("import.ofx.header"));
        assert_eq!(
            enc(b"OFXHEADER:100\nENCODING:LATIN1\n<OFX>"),
            Err("import.ofx.charset")
        );
        // The header decides; bytes that are not valid in its encoding are refused.
        assert_eq!(
            read_ofx(
                b"OFXHEADER:100\nENCODING:UTF-8\n\n<OFX><NAME>\xE9</OFX>",
                Currency::Usd
            )
            .unwrap_err()
            .code(),
            "import.encoding"
        );
    }

    #[test]
    fn numbers_that_name_no_character_stay_as_written() {
        let text = |entities: &str| {
            leaf_text(&format!("<OFX><NAME>{entities}</OFX>"), "NAME")
                .unwrap()
                .unwrap()
        };
        assert_eq!(text("&#x41;&#66;"), "AB");
        for kept in [
            "&#xD800;",
            "&#;",
            "&#x;",
            "&#X41;",
            "&AMP;",
            "&#99999999999;",
            "&#65",
        ] {
            assert_eq!(text(kept), kept);
        }
    }
}
