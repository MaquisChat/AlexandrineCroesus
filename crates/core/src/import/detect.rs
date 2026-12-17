//! What kind of file it is, how its text is encoded, and which character divides its cells.
//! Each answer comes from a fixed order of checks, never from a score that could tip either way
//! on the same bytes.

use std::collections::BTreeMap;

use super::ImportFailure;
use crate::error::Result;

/// The three formats a bank file can be read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Csv,
    Ofx,
    Qif,
}

/// The encodings a bank file can be read in. A UTF-16 file is refused (stage 2 plan,
/// decision 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    /// UTF-8 that starts with a byte-order mark.
    Utf8Bom,
    Windows1252,
}

/// The UTF-8 byte-order mark.
pub(crate) const UTF8_MARK: &[u8] = &[0xEF, 0xBB, 0xBF];

/// The kind a file's first bytes announce. After a UTF-8 byte-order mark and white space, text
/// starting `OFXHEADER:`, `<?xml`, `<?OFX` or `<OFX>` (case ignored) is OFX; a first line
/// starting `!Type:`, `!Account`, `!Option:` or `!Clear:` is QIF; anything else is CSV.
pub fn sniff_kind(bytes: &[u8]) -> FileKind {
    let bytes = bytes.strip_prefix(UTF8_MARK).unwrap_or(bytes);
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let text = &bytes[start..];
    let starts_without_case = |prefix: &[u8]| {
        text.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    let ofx: [&[u8]; 4] = [b"OFXHEADER:", b"<?xml", b"<?OFX", b"<OFX>"];
    if ofx.iter().any(|prefix| starts_without_case(prefix)) {
        return FileKind::Ofx;
    }
    let qif: [&[u8]; 4] = [b"!Type:", b"!Account", b"!Option:", b"!Clear:"];
    if qif.iter().any(|prefix| text.starts_with(prefix)) {
        return FileKind::Qif;
    }
    FileKind::Csv
}

/// The file's text and the encoding it was read in, judged in this order: a UTF-8 byte-order
/// mark means UTF-8 (the mark is removed); a UTF-16 mark is refused; a pinned encoding is used
/// as stated; otherwise valid UTF-8 is UTF-8 and anything else Windows-1252. Text that is not
/// valid in the encoding chosen is `import.encoding`, stage `file.decode`.
pub fn decode(bytes: &[u8], pinned: Option<TextEncoding>) -> Result<(String, TextEncoding)> {
    if let Some(rest) = bytes.strip_prefix(UTF8_MARK) {
        return strict_utf8(rest).map(|text| (text, TextEncoding::Utf8Bom));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Err(decode_failure());
    }
    match pinned {
        Some(TextEncoding::Utf8 | TextEncoding::Utf8Bom) => {
            strict_utf8(bytes).map(|text| (text, TextEncoding::Utf8))
        }
        Some(TextEncoding::Windows1252) => Ok((windows_1252(bytes), TextEncoding::Windows1252)),
        None => match strict_utf8(bytes) {
            Ok(text) => Ok((text, TextEncoding::Utf8)),
            Err(_) => Ok((windows_1252(bytes), TextEncoding::Windows1252)),
        },
    }
}

fn strict_utf8(bytes: &[u8]) -> Result<String> {
    encoding_rs::UTF_8
        .decode_without_bom_handling_and_without_replacement(bytes)
        .map(|text| text.into_owned())
        .ok_or_else(decode_failure)
}

/// Every byte has a character in Windows-1252 as `encoding_rs` reads it, so this never fails.
fn windows_1252(bytes: &[u8]) -> String {
    encoding_rs::WINDOWS_1252
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}

fn decode_failure() -> crate::error::Error {
    ImportFailure::new("file.decode", "import.encoding").into_error()
}

/// The marks a CSV file may divide its cells with, in the order that breaks a tie.
const SEPARATORS: [char; 4] = [',', ';', '\t', '|'];

/// The character that divides the cells, judged over the first 50 non-blank lines. For each
/// mark, the most common cell count of at least 2 (the larger on a tie) and the number of lines
/// that have it; a mark qualifies when that number is at least half the lines. Among those, the
/// larger cell count wins, then the higher number, then the earlier mark. None qualifies:
/// `None`. (A decimal comma gives two cells on most lines; the real separator gives more.)
pub fn detect_separator(text: &str) -> Option<char> {
    let sample: Vec<&str> = lines(text)
        .map(|(_, line)| line)
        .filter(|line| !line.trim().is_empty())
        .take(50)
        .collect();
    let mut best: Option<(usize, usize, char)> = None;
    for mark in SEPARATORS {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for line in &sample {
            let cells = split_cells(line, mark, '"').len();
            if cells >= 2 {
                *counts.entry(cells).or_default() += 1;
            }
        }
        let Some((&columns, &score)) = counts.iter().max_by(|a, b| a.1.cmp(b.1).then(a.0.cmp(b.0)))
        else {
            continue;
        };
        if score * 2 < sample.len() {
            continue;
        }
        if best.is_none_or(|(c, s, _)| (columns, score) > (c, s)) {
            best = Some((columns, score, mark));
        }
    }
    best.map(|(_, _, mark)| mark)
}

/// The lines of `text` with their 1-based numbers. A line ends at `\r\n`, `\n` or a lone `\r`;
/// a final line ending does not start another line.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = (u32, &str)> {
    let mut rest = text;
    let mut number: u32 = 0;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let line = match rest.find(['\r', '\n']) {
            None => std::mem::take(&mut rest),
            Some(end) => {
                let line = &rest[..end];
                let ending = if rest[end..].starts_with("\r\n") {
                    2
                } else {
                    1
                };
                rest = &rest[end + ending..];
                line
            }
        };
        number = number.saturating_add(1);
        Some((number, line))
    })
}

/// The cells of one line, as the `csv` crate reads them with this separator and quote (both
/// ASCII: a profile allows no other). A line holding no record has no cells.
pub(crate) fn split_cells(line: &str, separator: char, quote: char) -> Vec<String> {
    let ascii = |c: char| u8::try_from(c).ok().filter(u8::is_ascii);
    let (Some(separator), Some(quote)) = (ascii(separator), ascii(quote)) else {
        return vec![line.to_string()];
    };
    let mut reader = ::csv::ReaderBuilder::new()
        .delimiter(separator)
        .quote(quote)
        .has_headers(false)
        .flexible(true)
        .from_reader(line.as_bytes());
    let mut record = ::csv::StringRecord::new();
    match reader.read_record(&mut record) {
        Ok(true) => record.iter().map(str::to_string).collect(),
        // The input is text, so the reader cannot fail on its encoding or on reading it.
        Ok(false) | Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_order() {
        assert_eq!(
            decode(&[0xEF, 0xBB, 0xBF, b'a'], None).unwrap(),
            ("a".to_string(), TextEncoding::Utf8Bom)
        );
        assert_eq!(decode("é".as_bytes(), None).unwrap().1, TextEncoding::Utf8);
        assert_eq!(
            decode(&[0xE9], None).unwrap(),
            ("é".to_string(), TextEncoding::Windows1252)
        );
        assert_eq!(
            decode(&[0xE9], Some(TextEncoding::Utf8))
                .unwrap_err()
                .code(),
            "import.encoding"
        );
        assert_eq!(
            decode(&[0xFF, 0xFE, b'a', 0], None).unwrap_err().code(),
            "import.encoding"
        );
        assert_eq!(detect_separator("a;b;c\n1;2,5;3\n4;5,5;6\n"), Some(';'));
        assert_eq!(detect_separator("one line of prose\n"), None);
        // A comma ties on score; more columns win.
        assert_eq!(
            detect_separator(
                "Solde : 1 234,56\nDate;Libellé;Montant\n01/09/2026;CAFE;-4,50\n02/09/2026;LIVRES;-12,00\n03/09/2026;PAIN;-1,20\n"
            ),
            Some(';')
        );
        assert_eq!(
            detect_separator(
                "Date;Libellé;Montant\n01/09/2026;CAFE;-4,50\n02/09/2026;LIVRES;-12,00\nSolde au 30/09/2026 : 1 234,56\n"
            ),
            Some(';')
        );
        assert_eq!(sniff_kind(b"OFXHEADER:100\r\n"), FileKind::Ofx);
        assert_eq!(
            sniff_kind(b"<?xml version=\"1.0\"?><?OFX OFXHEADER=\"200\"?>"),
            FileKind::Ofx
        );
        assert_eq!(sniff_kind(b"\n!Type:Bank\n"), FileKind::Qif);
        assert_eq!(sniff_kind(b"Date,Amount\n"), FileKind::Csv);
        assert_eq!(sniff_kind(b"\xEF\xBB\xBF <ofx>"), FileKind::Ofx);
        assert_eq!(sniff_kind(b"  <?OFX OFXHEADER=\"200\"?>"), FileKind::Ofx);
        assert_eq!(sniff_kind(b"!Account\nNA\n^\n"), FileKind::Qif);
        assert_eq!(sniff_kind(b"!Option:AutoSwitch\n"), FileKind::Qif);
        assert_eq!(sniff_kind(b"Memo,!Type:Bank\n"), FileKind::Csv);
    }

    #[test]
    fn lines_end_at_any_line_ending() {
        let text = "a\r\nb\rc\n\nd";
        assert_eq!(
            lines(text).collect::<Vec<_>>(),
            [(1, "a"), (2, "b"), (3, "c"), (4, ""), (5, "d")]
        );
        assert_eq!(lines("a\n").count(), 1);
        assert_eq!(lines("").count(), 0);
        assert_eq!(split_cells("a;\"b;c\";", ';', '"'), ["a", "b;c", ""]);
        assert_eq!(split_cells("a;'b;c'", ';', '\''), ["a", "b;c"]);
        // A pinned encoding is used as stated; a byte-order mark still wins.
        assert_eq!(
            decode(&[0xC3, 0xA9], Some(TextEncoding::Windows1252)).unwrap(),
            ("\u{c3}\u{a9}".to_string(), TextEncoding::Windows1252)
        );
        assert_eq!(
            decode(
                &[0xEF, 0xBB, 0xBF, 0xC3, 0xA9],
                Some(TextEncoding::Windows1252)
            )
            .unwrap(),
            ("é".to_string(), TextEncoding::Utf8Bom)
        );
        assert_eq!(
            decode(&[0xEF, 0xBB, 0xBF, 0xE9], None).unwrap_err().code(),
            "import.encoding"
        );
        assert_eq!(
            decode(&[0xFE, 0xFF, 0, b'a'], Some(TextEncoding::Windows1252))
                .unwrap_err()
                .import_failure()
                .unwrap()
                .stage,
            "file.decode"
        );
    }
}
