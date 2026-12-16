use crate::tree::GeneratedFile;
use sha2::{Digest, Sha256};
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn render(files: &[GeneratedFile]) -> String {
    let mut sorted: Vec<&GeneratedFile> = files.iter().collect();
    sorted.sort_by_key(|f| f.path);
    let mut out = String::from("{\n  \"version\": 1,\n  \"files\": [\n");
    for (i, f) in sorted.iter().enumerate() {
        let comma = if i + 1 < sorted.len() { "," } else { "" };
        out.push_str(&format!(
            "    {{\"path\": \"{}\", \"sha256\": \"{}\", \"source\": \"generator\"}}{comma}\n",
            f.path,
            sha256_hex(&f.bytes)
        ));
    }
    out.push_str("  ]\n}\n");
    out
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
                path: "b.txt",
                bytes: b"abc".to_vec(),
            },
            GeneratedFile {
                path: "a/x.txt",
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
