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
    // A fixed line, never the argument (stage 1 security review, findings F10 and F34).
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "error: cli.usage kind=UnknownArgument\n\nUsage: croesus <COMMAND>\n\n\
         For more information, try '--help'.\n"
    );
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
    // The fixed line of every usage error, without the argument (task 1.10; stage 1 security
    // review, findings F10 and F34).
    assert_eq!(
        out.stderr,
        b"error: cli.usage kind=InvalidUtf8\n\nUsage: croesus <COMMAND>\n\nFor more information, try '--help'.\n"
    );
}

/// An argument typed in the wrong place may be a passphrase or a recovery key (`--recovery-key`
/// is a switch and takes none): no usage error repeats anything typed, only a fixed line and
/// the usage made from the definitions (stage 1 security review, findings F10 and F34).
#[test]
fn a_usage_error_repeats_nothing_typed() {
    for args in [
        &[
            "vault",
            "verify",
            "--dir",
            "invented-dir",
            "invented secret words",
        ][..],
        &[
            "vault",
            "verify",
            "--dir",
            "invented-dir",
            "--passphrase-stdin=invented-secret",
        ],
        &[
            "vault",
            "restore",
            "--dir",
            "invented-dir",
            "--from",
            "invented-backup",
            "--recovery-key",
            "INVENTEDKEYSTANDIN-AAAA",
        ],
        &["vault", "invented-secret"],
        &["--invented-secret"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_croesus"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(err.starts_with("error: cli.usage kind="), "{args:?}: {err}");
        assert!(err.contains("Usage: croesus"), "{args:?}: {err}");
        assert!(!err.to_lowercase().contains("invented"), "{args:?}: {err}");
    }
}
