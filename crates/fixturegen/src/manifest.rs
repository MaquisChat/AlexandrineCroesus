use crate::tree::GeneratedFile;
use sha2::{Digest, Sha256};
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
/// One line of `manifest.json`: a file's path below the folder (with "/"), its SHA-256 in hex,
/// and where it came from: `"generator"` for a file `generate` writes, `"vault-fixture"` for a
/// file of the committed vault, which is never regenerated (note 0012).
pub struct Entry {
    pub path: String,
    pub sha256: String,
    pub source: &'static str,
}
/// The manifest, one line per entry, sorted by the bytes of `path`.
pub fn render_entries(entries: &[Entry]) -> String {
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    let mut out = String::from("{\n  \"version\": 1,\n  \"files\": [\n");
    for (i, e) in sorted.iter().enumerate() {
        let comma = if i + 1 < sorted.len() { "," } else { "" };
        out.push_str(&format!(
            "    {{\"path\": \"{}\", \"sha256\": \"{}\", \"source\": \"{}\"}}{comma}\n",
            e.path, e.sha256, e.source
        ));
    }
    out.push_str("  ]\n}\n");
    out
}
/// The manifest of the generated files alone. Since task 1.11b `write_tree` also lists the kept
/// vault (`tree::kept_entries`), so only the tests use this.
#[cfg(test)]
pub fn render(files: &[GeneratedFile]) -> String {
    render_entries(&generator_entries(files))
}
/// The generated files as manifest entries, with source `"generator"`.
pub fn generator_entries(files: &[GeneratedFile]) -> Vec<Entry> {
    files
        .iter()
        .map(|f| Entry {
            path: f.path.clone(),
            sha256: sha256_hex(&f.bytes),
            source: "generator",
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha256_hex_matches_the_standard_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
    #[test]
    fn manifest_lists_files_in_path_order_one_per_line() {
        let files = [
            GeneratedFile {
                path: "b.txt".into(),
                bytes: b"abc".to_vec(),
            },
            GeneratedFile {
                path: "a/x.txt".into(),
                bytes: Vec::new(),
            },
        ];
        assert_eq!(
            render(&files),
            concat!(
                "{\n  \"version\": 1,\n  \"files\": [\n",
                "    {\"path\": \"a/x.txt\", \"sha256\": \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\", \"source\": \"generator\"},\n",
                "    {\"path\": \"b.txt\", \"sha256\": \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\", \"source\": \"generator\"}\n",
                "  ]\n}\n"
            )
        );
    }
}
