use std::{fs, path::Path, process::Command};

fn run(out: &Path) {
    assert!(
        Command::new(env!("CARGO_BIN_EXE_croesus-fixturegen"))
            .arg("--out")
            .arg(out)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn the_same_seed_gives_identical_bytes() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (a, b) = (base.join("fixtures-a"), base.join("fixtures-b"));
    for dir in [&a, &b] {
        let _ = fs::remove_dir_all(dir);
        run(dir);
    }
    for name in ["README.md", "manifest.json", "names/sample.txt"] {
        assert_eq!(
            fs::read(a.join(name)).unwrap(),
            fs::read(b.join(name)).unwrap(),
            "{name}"
        );
    }
    let manifest = fs::read_to_string(a.join("manifest.json")).unwrap();
    assert!(
        manifest.contains("\"path\": \"README.md\"")
            && manifest.contains("\"path\": \"names/sample.txt\"")
    );
    assert!(!manifest.contains("manifest.json"));
}

#[test]
fn wrong_arguments_exit_2() {
    assert_eq!(
        Command::new(env!("CARGO_BIN_EXE_croesus-fixturegen"))
            .status()
            .unwrap()
            .code(),
        Some(2)
    );
}
