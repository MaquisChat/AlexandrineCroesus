use crate::accounts::{US_ROUTING_NUMBER, card_ending, fr_iban, us_account_number};
use crate::bank::bank_files;
use crate::manifest::{Entry, generator_entries, render_entries, sha256_hex};
use crate::names::{Country, banks, merchants, people};
use crate::rates::rate_file;
use crate::rng::{canary, stream};
use crate::vault_fixture::PASSPHRASE;
use std::io;
use std::path::Path;

pub struct GeneratedFile {
    pub path: String,
    pub bytes: Vec<u8>,
}
const README: &str = include_str!("readme.md");
/// The committed invented vault and its recovery key (`croesus-fixturegen vault-fixture`, note
/// 0012). It cannot be made again with the same bytes, so `write_tree` never writes, changes or
/// deletes anything at these paths: it lists their files in `manifest.json` as they are on disk.
pub const KEPT: [&str; 2] = ["vault-v1", "vault-v1.recovery-key.txt"];
/// The day the committed vault was made, as the generated README states it.
pub const VAULT_FIXTURE_MADE_ON: &str = "2026-12-16";
/// `readme.md`, then the point about the committed vault.
fn readme() -> String {
    format!(
        "{README}- `vault-v1/` and `vault-v1.recovery-key.txt` are an invented vault in format 1, made once on Linux on {VAULT_FIXTURE_MADE_ON} with `croesus-fixturegen vault-fixture`. Its passphrase is `{PASSPHRASE}`. A vault cannot be made twice with the same bytes, so it is never regenerated: `manifest.json` lists its files by the hash of the bytes on disk, and `crates/core/tests/vault_fixture.rs` proves that it opens.\n"
    )
}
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
            path: "README.md".into(),
            bytes: readme().into_bytes(),
        },
        GeneratedFile {
            path: "names/sample.txt".into(),
            bytes: sample_text().into_bytes(),
        },
    ];
    let (rates_path, rates_bytes) = rate_file();
    files.extend(
        bank_files()
            .into_iter()
            .chain([(rates_path, rates_bytes)])
            .map(|(path, bytes)| GeneratedFile { path, bytes }),
    );
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}
/// Every regular file at or under a `KEPT` path in `out`: its path below `out` with "/", the
/// SHA-256 of its bytes on disk, and source `"vault-fixture"`. A `KEPT` path that is absent
/// gives nothing. A link or any other kind of file there, or a name the manifest cannot hold
/// as it is, is an error.
pub fn kept_entries(out: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for kept in KEPT {
        match std::fs::symlink_metadata(out.join(kept)) {
            Ok(_) => collect_kept(out, kept.to_string(), &mut entries)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(entries)
}
/// Adds the file at `below` (a path below `out` with "/"), or every file under that folder.
fn collect_kept(out: &Path, below: String, entries: &mut Vec<Entry>) -> io::Result<()> {
    let full = out.join(&below);
    let kind = std::fs::symlink_metadata(&full)?.file_type();
    if kind.is_dir() {
        for entry in std::fs::read_dir(&full)? {
            let name = entry?.file_name();
            let name = name
                .to_str()
                .filter(|n| !n.chars().any(|c| c == '"' || c == '\\' || c.is_control()))
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "a kept file name cannot be written in manifest.json",
                    )
                })?;
            collect_kept(out, format!("{below}/{name}"), entries)?;
        }
        Ok(())
    } else if kind.is_file() {
        entries.push(Entry {
            sha256: sha256_hex(&std::fs::read(&full)?),
            path: below,
            source: "vault-fixture",
        });
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a kept path holds something other than files and folders",
        ))
    }
}
/// Writes every generated file under `out`, then `manifest.json`, which lists the generated
/// files and `kept_entries(out)`.
/// Existing files are overwritten; nothing is ever deleted, so a stale file left
/// in `fixtures/` shows up as a difference in `just fixtures-check`.
pub fn write_tree(out: &Path) -> io::Result<()> {
    let files = generate();
    for f in &files {
        let full = out.join(&f.path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(full, &f.bytes)?;
    }
    let mut entries = generator_entries(&files);
    entries.extend(kept_entries(out)?);
    std::fs::write(out.join("manifest.json"), render_entries(&entries))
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
        let files = generate();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        let mut sorted = paths.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(paths, sorted);
        assert_eq!(
            paths
                .iter()
                .filter(|p| !p.starts_with("bank/"))
                .collect::<Vec<_>>(),
            [
                &"README.md",
                &"names/sample.txt",
                &"rates/ecb-history-invented.csv"
            ]
        );
        // Eighteen good files, `expected.json` and eighteen broken files (note 0007).
        assert_eq!(paths.iter().filter(|p| p.starts_with("bank/")).count(), 37);
    }
    /// The paths `manifest.json` lists, in its order.
    fn listed_paths(manifest: &str) -> Vec<&str> {
        manifest
            .lines()
            .filter_map(|l| l.strip_prefix("    {\"path\": \""))
            .map(|l| l.split('"').next().unwrap())
            .collect()
    }
    #[test]
    fn kept_vault_files_are_listed_and_left_alone() {
        assert!(generate().iter().all(|f| {
            KEPT.iter()
                .all(|k| f.path != *k && !f.path.starts_with(&format!("{k}/")))
        }));
        let generated: Vec<String> = generate().into_iter().map(|f| f.path).collect();
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path();
        std::fs::create_dir_all(out.join("vault-v1/vault")).unwrap();
        std::fs::write(out.join("vault-v1/vault.json"), "abc").unwrap();
        std::fs::write(out.join("vault-v1/vault/x.age"), "").unwrap();
        std::fs::write(out.join("vault-v1.recovery-key.txt"), "abc").unwrap();
        write_tree(out).unwrap();
        let manifest = std::fs::read_to_string(out.join("manifest.json")).unwrap();
        let paths = listed_paths(&manifest);
        let mut expected: Vec<&str> = generated.iter().map(String::as_str).collect();
        expected.extend([
            "vault-v1.recovery-key.txt",
            "vault-v1/vault.json",
            "vault-v1/vault/x.age",
        ]);
        expected.sort_unstable();
        assert_eq!(paths, expected);
        assert!(manifest.contains("    {\"path\": \"vault-v1/vault.json\", \"sha256\": \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\", \"source\": \"vault-fixture\"},\n"));
        assert!(manifest.contains("    {\"path\": \"vault-v1/vault/x.age\", \"sha256\": \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\", \"source\": \"vault-fixture\"}\n"));
        assert_eq!(
            std::fs::read(out.join("vault-v1/vault.json")).unwrap(),
            b"abc"
        );
        assert_eq!(
            std::fs::read(out.join("vault-v1/vault/x.age")).unwrap(),
            b""
        );
        assert_eq!(
            std::fs::read(out.join("vault-v1.recovery-key.txt")).unwrap(),
            b"abc"
        );
        write_tree(out).unwrap();
        assert_eq!(
            std::fs::read_to_string(out.join("manifest.json")).unwrap(),
            manifest
        );
        let bare = tempfile::tempdir().unwrap();
        write_tree(bare.path()).unwrap();
        let bare_manifest = std::fs::read_to_string(bare.path().join("manifest.json")).unwrap();
        assert_eq!(listed_paths(&bare_manifest), generated);
    }
    #[test]
    fn readme_ends_with_exactly_one_line_feed() {
        let readme = &generate()[0].bytes;
        assert!(readme.ends_with(b"proves that it opens.\n") && !readme.ends_with(b"\n\n"));
    }
}
