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

#[cfg(unix)]
#[test]
fn argument_that_is_not_text_exits_2_without_echoing_it() {
    use std::os::unix::ffi::OsStringExt;
    let out = Command::new(env!("CARGO_BIN_EXE_croesus-fixturegen"))
        .arg(std::ffi::OsString::from_vec(vec![b'-', b'-', 0xff, b'x']))
        .arg("folder")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        out.stderr,
        b"usage: croesus-fixturegen [vault-fixture] --out <folder>\n"
    );
}

#[test]
fn empty_out_folder_exits_2_and_writes_nothing() {
    let here = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fixtures-empty-out");
    let _ = fs::remove_dir_all(&here);
    fs::create_dir_all(&here).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_croesus-fixturegen"))
        .args(["--out", ""])
        .current_dir(&here)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        out.stderr,
        b"usage: croesus-fixturegen [vault-fixture] --out <folder>\n"
    );
    assert_eq!(fs::read_dir(&here).unwrap().count(), 0);
}
