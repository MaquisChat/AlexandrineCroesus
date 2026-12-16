use crate::accounts::{US_ROUTING_NUMBER, card_ending, fr_iban, us_account_number};
use crate::names::{Country, banks, merchants, people};
use crate::rng::{canary, stream};
use std::path::Path;

pub struct GeneratedFile {
    pub path: &'static str,
    pub bytes: Vec<u8>,
}
const README: &str = include_str!("readme.md");
fn sample_text() -> String {
    let label = "names/sample.txt";
    let mut rng = stream(label);
    let mut out = String::from("country\tperson\tbank\tmerchant\taccount\tcard\tmarker\n");
    for i in 0..12 {
        let (code, country) = if i % 2 == 0 {
            ("US", Country::Us)
        } else {
            ("FR", Country::Fr)
        };
        let person = *rng.pick(people(country));
        let bank = *rng.pick(banks(country));
        let merchant = *rng.pick(merchants(country));
        let account = match country {
            Country::Us => format!("{US_ROUTING_NUMBER} {}", us_account_number(&mut rng)),
            Country::Fr => fr_iban(&mut rng),
        };
        let card = card_ending(&mut rng);
        let marker = canary(&mut rng);
        out.push_str(&format!(
            "{code}\t{person}\t{bank}\t{merchant}\t{account}\t{card}\t{marker}\n"
        ));
    }
    out
}
pub fn generate() -> Vec<GeneratedFile> {
    let mut files = vec![
        GeneratedFile {
            path: "README.md",
            bytes: README.as_bytes().to_vec(),
        },
        GeneratedFile {
            path: "names/sample.txt",
            bytes: sample_text().into_bytes(),
        },
    ];
    files.sort_by_key(|f| f.path);
    files
}
/// Writes every generated file under `out`, then `manifest.json`.
/// Existing files are overwritten; nothing is ever deleted, so a stale file left
/// in `fixtures/` shows up as a difference in `just fixtures-check`.
pub fn write_tree(out: &Path) -> std::io::Result<()> {
    let files = generate();
    for f in &files {
        let full = out.join(f.path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(full, &f.bytes)?;
    }
    std::fs::write(out.join("manifest.json"), crate::manifest::render(&files))
}
#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE_SHA256: &str = "e56309f618f7a18216f2ddc7d7d6da3410b49eedc279a19f8e2c9fa0f05e36d7";
    fn sample() -> String {
        String::from_utf8(
            generate()
                .into_iter()
                .find(|f| f.path == "names/sample.txt")
                .unwrap()
                .bytes,
        )
        .unwrap()
    }
    #[test]
    fn sample_starts_with_the_recorded_rows() {
        let text = sample();
        let mut lines = text.lines();
        assert_eq!(
            lines.next(),
            Some("country\tperson\tbank\tmerchant\taccount\tcard\tmarker")
        );
        assert_eq!(
            lines.next(),
            Some(
                "US\tCalvin Thistlemore\tLarkmoor Federal Bank\tThistledown Hardware\t000000000 8904191220\t0001\tCANARY-5E9AFUSV"
            )
        );
        assert_eq!(
            lines.next(),
            Some(
                "FR\tMaëlys Tournebride\tBanque Fontclair\tÉpicerie Vauclos\tFR0097372407807290624109193\t0001\tCANARY-YDY0ST46"
            )
        );
        assert_eq!(text.lines().count(), 13);
    }
    #[test]
    fn sample_hash_is_the_recorded_one() {
        assert_eq!(
            crate::manifest::sha256_hex(sample().as_bytes()),
            SAMPLE_SHA256
        );
    }
    #[test]
    fn generated_files_are_in_path_order() {
        assert_eq!(
            generate().iter().map(|f| f.path).collect::<Vec<_>>(),
            ["README.md", "names/sample.txt"]
        );
    }
    #[test]
    fn readme_ends_with_exactly_one_line_feed() {
        let readme = &generate()[0].bytes;
        assert!(readme.ends_with(b"plain form.\n") && !readme.ends_with(b"\n\n"));
    }
}
