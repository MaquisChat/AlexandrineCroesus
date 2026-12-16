use std::process::{Command, Output};

fn croesus(arg: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_croesus"))
        .arg(arg)
        .output()
        .unwrap()
}

#[test]
fn version_flag_prints_version_and_commit() {
    let out = croesus("--version");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("croesus 0.0.0 ({})\n", croesus_core::build_info().commit)
    );
}

#[test]
fn commit_matches_the_checked_out_revision() {
    if std::env::var_os("CROESUS_COMMIT").is_some() {
        return; // the build was told its commit
    }
    let expected = match Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .output()
    {
        Ok(out) if out.status.success() => {
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        }
        _ => "unknown".to_string(),
    };
    assert_eq!(croesus_core::build_info().commit, expected);
}

#[test]
fn unknown_argument_exits_2_with_usage_on_stderr() {
    let out = croesus("--frobnicate");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.starts_with("error: unexpected argument '--frobnicate' found"));
    assert!(err.contains("Usage: croesus <COMMAND>"));
}

#[cfg(unix)]
#[test]
fn argument_that_is_not_text_exits_2_without_echoing_it() {
    use std::os::unix::ffi::OsStringExt;
    let out = Command::new(env!("CARGO_BIN_EXE_croesus"))
        .arg(std::ffi::OsString::from_vec(vec![b'-', b'-', 0xff, b'x']))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    // clap's own error for it, without the argument (task 1.10).
    assert_eq!(
        out.stderr,
        b"error: invalid UTF-8 was detected in one or more arguments\n\nFor more information, try '--help'.\n"
    );
}
