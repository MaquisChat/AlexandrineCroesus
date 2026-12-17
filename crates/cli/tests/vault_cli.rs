//! End-to-end tests of `croesus vault …` on invented vaults (docs/plans/stage-1-vault.md,
//! task 1.10). "The real header" is an invented vault or backup whose `vault.json` says
//! `"kind": "real"`: nothing opens it any more, but the rules are checked before anything is.

mod common;
use common::{P1, P2, no_program_starting, run, run_with};

use std::fs;
use std::path::{Path, PathBuf};

use croesus_core::vault::{
    self, EARLIER_COPIES_WARNING, KdfParams, Passphrase, RECOVERY_WARNING, VaultKind, VaultPaths,
    backup,
};
use time::OffsetDateTime;

/// The text of a path, as an argument.
fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// An invented vault at `dir`, made through the core at the hashing floor (the binary
/// calibrates, which is slower); its recovery key.
fn new_vault(dir: &Path) -> String {
    let _starting = no_program_starting();
    let (session, key) = vault::create_at(
        &VaultPaths::new(dir),
        &Passphrase::new(P1),
        VaultKind::Invented,
        KdfParams::FLOOR,
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    session.lock();
    key.to_display()
}

/// A backup of the vault at `dir` (passphrase `P1`) written through the core into `dest`; its
/// folder.
fn backup_of(dir: &Path, dest: &Path) -> PathBuf {
    let _starting = no_program_starting();
    let now = OffsetDateTime::now_utc();
    let session = vault::unlock_at(&VaultPaths::new(dir), &Passphrase::new(P1), now).unwrap();
    let info = backup::create(&session, dest, now).unwrap();
    session.lock();
    info.path
}

/// Gives the vault or backup in `folder` the real header.
fn make_real(folder: &Path) {
    let header = folder.join("vault.json");
    let text = fs::read_to_string(&header).unwrap();
    let edited = text.replace("\"kind\": \"invented\"", "\"kind\": \"real\"");
    assert_ne!(text, edited);
    fs::write(&header, edited).unwrap();
}

/// The text after `prefix` on the first line of `out` that starts with it.
fn after<'a>(out: &'a str, prefix: &str) -> &'a str {
    out.lines()
        .find_map(|l| l.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("no line starts with {prefix:?}"))
}

#[test]
fn create_verify_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    let c = run(
        &[
            "vault",
            "create",
            "--invented",
            "--passphrase-stdin",
            "--dir",
            d,
        ],
        &[P1],
    );
    assert!(c.ok());
    assert!(c.err.is_empty());
    assert_eq!(c.out.lines().next(), Some("vault created"));
    let key = c
        .out
        .lines()
        .find_map(|l| l.strip_prefix("recovery key: "))
        .unwrap();
    assert_eq!(key.len(), 77);
    let v = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", d],
        &[P1],
    );
    assert_eq!(v.out, "vault ok\ndocuments: 0\nkey generation: 1\n");
    assert!(
        run(
            &["vault", "test-recovery", "--passphrase-stdin", "--dir", d],
            &[key]
        )
        .out
        .starts_with("recovery key ok")
    );
    let w = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", d],
        &[P2],
    );
    assert_eq!((w.code, w.err.trim()), (1, "error: vault.wrong_passphrase"));
}

#[test]
fn generated_passphrase_is_printed_and_unlocks() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    let c = run(
        &[
            "vault",
            "create",
            "--invented",
            "--generate",
            "--passphrase-stdin",
            "--dir",
            d,
        ],
        &[],
    );
    assert!(c.ok(), "{}", c.err);
    let words = after(&c.out, "passphrase: ");
    assert_eq!(words.split(' ').count(), 6);
    let v = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", d],
        &[words],
    );
    assert!(v.ok(), "{}", v.err);
}

#[test]
fn stdin_passphrase_is_refused_for_a_real_vault() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    assert_eq!(
        run(
            &["vault", "create", "--passphrase-stdin", "--dir", d],
            &[P1]
        )
        .err
        .trim(),
        "error: cli.passphrase_stdin_real_vault"
    );
    assert!(!Path::new(d).exists());

    let real = tmp.path().join("real");
    new_vault(&real);
    let b = tmp.path().join("b");
    let from = backup_of(&real, &b);
    // Still invented: the vault a restore would replace is the real one (task 1.10, note 0010).
    let invented = backup_of(&real, &tmp.path().join("b2"));
    make_real(&real);
    make_real(&from);
    let d2 = tmp.path().join("d2");
    let refused: [&[&str]; 6] = [
        &["vault", "verify", "--dir", s(&real)],
        &["vault", "rotate", "--dir", s(&real)],
        &["vault", "backup", "--dir", s(&real), "--to", s(&b)],
        &["vault", "recover", "--dir", s(&real)],
        &["vault", "restore", "--dir", s(&d2), "--from", s(&from)],
        &[
            "vault",
            "restore",
            "--dir",
            s(&real),
            "--from",
            s(&invented),
        ],
    ];
    for args in refused {
        let mut args = args.to_vec();
        args.push("--passphrase-stdin");
        let r = run(&args, &[P1, P2]);
        assert_eq!(
            (r.code, r.err.trim()),
            (1, "error: cli.passphrase_stdin_real_vault"),
            "{args:?}"
        );
    }
    assert!(!d2.exists());
}

#[test]
fn real_vault_limits() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    // Standard output is a pipe here.
    assert_eq!(
        run(&["vault", "create", "--dir", d], &[]).err.trim(),
        "error: cli.recovery_key_needs_terminal"
    );
    assert!(!dir.exists());

    let real = tmp.path().join("real");
    new_vault(&real);
    let b = tmp.path().join("b");
    let from = backup_of(&real, &b);
    make_real(&real);
    make_real(&from);
    for command in ["change-passphrase", "test-recovery"] {
        let r = run(&["vault", command, "--dir", s(&real)], &[]);
        assert_eq!(
            (r.code, r.err.trim()),
            (1, "error: cli.not_available_for_real_vault"),
            "{command}"
        );
    }
    // Standard output is a pipe in every run here, so rule 2 refuses whatever standard input
    // is; its half about standard input is pinned by the unit test of `vault_cmd::rules`.
    for command in ["recover", "rotate"] {
        let r = run(&["vault", command, "--dir", s(&real)], &[]);
        assert_eq!(
            (r.code, r.err.trim()),
            (1, "error: cli.recovery_key_needs_terminal"),
            "{command}"
        );
    }
    let d2 = tmp.path().join("d2");
    let r = run(
        &[
            "vault",
            "restore",
            "--recovery-key",
            "--dir",
            s(&d2),
            "--from",
            s(&from),
        ],
        &[],
    );
    assert_eq!(
        (r.code, r.err.trim()),
        (1, "error: cli.recovery_key_needs_terminal")
    );
    assert!(!d2.exists());
}

/// A swap cut short (create, restore, rotation) leaves the vault it was replacing in
/// `<dir>.old`, and the next unlock or restore moves it back before it tries a secret, so the
/// rules hold for the vault found there too (added by the review of tasks 1.10 to 1.11b).
/// Without that check a debug build is stopped only by the core's own guard
/// (`vault.real_vault_in_dev_build`), and a release build tries the line on the real vault.
#[test]
fn rules_hold_for_a_vault_left_beside_by_an_interrupted_swap() {
    let tmp = tempfile::tempdir().unwrap();
    let refused = |args: &[&str]| {
        let mut args = args.to_vec();
        args.push("--passphrase-stdin");
        let r = run(&args, &[P1, P2]);
        assert_eq!(
            (r.code, r.err.trim(), r.out.as_str()),
            (1, "error: cli.passphrase_stdin_real_vault", ""),
            "{args:?}"
        );
    };

    // Stopped after the old folder was renamed: no root, the real vault in v.old.
    let v = tmp.path().join("v");
    new_vault(&v);
    let invented = backup_of(&v, &tmp.path().join("b"));
    make_real(&v);
    let v_old = tmp.path().join("v.old");
    fs::rename(&v, &v_old).unwrap();
    refused(&["vault", "restore", "--dir", s(&v), "--from", s(&invented)]);
    refused(&[
        "vault",
        "restore",
        "--recovery-key",
        "--dir",
        s(&v),
        "--from",
        s(&invented),
    ]);
    // The other commands take the rules from the vault in v.old too, whose repair they would
    // start (security review, findings F13 and F20).
    refused(&["vault", "verify", "--dir", s(&v)]);
    refused(&["vault", "rotate", "--dir", s(&v)]);
    assert!(!v.exists());
    assert!(v_old.join("vault.json").exists());

    // Stopped after the new folder was put in place: an invented vault holding COMPLETE in
    // x, the real vault in x.old.
    let x = tmp.path().join("x");
    new_vault(&x);
    let other = tmp.path().join("other");
    new_vault(&other);
    make_real(&other);
    let x_old = tmp.path().join("x.old");
    fs::rename(&other, &x_old).unwrap();
    fs::write(x.join("COMPLETE"), b"").unwrap();
    let header = fs::read(x.join("vault.json")).unwrap();
    let to = tmp.path().join("b2");
    let commands: [&[&str]; 8] = [
        &["vault", "verify", "--dir", s(&x)],
        &["vault", "change-passphrase", "--dir", s(&x)],
        &["vault", "recover", "--dir", s(&x)],
        &["vault", "test-recovery", "--dir", s(&x)],
        &["vault", "rotate", "--dir", s(&x)],
        &["vault", "backup", "--dir", s(&x), "--to", s(&to)],
        &["vault", "restore", "--dir", s(&x), "--from", s(&invented)],
        &[
            "vault",
            "restore",
            "--recovery-key",
            "--dir",
            s(&x),
            "--from",
            s(&invented),
        ],
    ];
    for args in commands {
        refused(args);
    }
    assert_eq!(fs::read(x.join("vault.json")).unwrap(), header);
    assert!(x.join("COMPLETE").exists());
    assert!(x_old.join("vault.json").exists());
    assert!(!to.exists());
}

/// Every command that unlocks finishes the repair of a swap cut short between its two renames,
/// or of a repair cut short itself, where the vault is whole in `<dir>.old` and the root holds
/// none: the core's unlock moves it back before it tries the passphrase (security review,
/// findings F13 and F20; before, each answered `vault.not_found`).
#[cfg(debug_assertions)]
#[test]
fn a_vault_left_in_dir_old_is_put_back_by_the_next_command() {
    let tmp = tempfile::tempdir().unwrap();
    let verify = |dir: &Path| {
        let r = run(
            &["vault", "verify", "--passphrase-stdin", "--dir", s(dir)],
            &[P1],
        );
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", dir.display());
        assert_eq!(after(&r.out, "key generation: "), "1");
        for gone in [".old", ".rotating", ".trash"] {
            let mut sibling = dir.as_os_str().to_owned();
            sibling.push(gone);
            assert!(!Path::new(&sibling).exists(), "{gone}");
        }
    };

    // A rotation stopped after the root was renamed to v.old: no root, the rotated vault in
    // v.rotating.
    let v = tmp.path().join("v");
    new_vault(&v);
    {
        let _starting = no_program_starting();
        let now = OffsetDateTime::now_utc();
        let session = vault::unlock_at(&VaultPaths::new(&v), &Passphrase::new(P1), now).unwrap();
        vault::fault::arm("swap.old_renamed");
        let failed = vault::rotate::rotate(session, &Passphrase::new(P1), now).unwrap_err();
        assert_eq!(failed.error.code(), "test.injected_fault");
    }
    assert!(!v.exists());
    assert!(tmp.path().join("v.old").join("vault.json").exists());
    assert!(tmp.path().join("v.rotating").join("COMPLETE").exists());
    verify(&v);

    // A roll-back stopped after it emptied the root: an empty root beside w.old.
    let w = tmp.path().join("w");
    new_vault(&w);
    fs::rename(&w, tmp.path().join("w.old")).unwrap();
    fs::create_dir(&w).unwrap();
    verify(&w);

    // Stopped after that: w.old alone. `backup` and `rotate` finish the repair as well.
    for (dir, args) in [("x", vec!["backup", "--to", "bx"]), ("y", vec!["rotate"])] {
        let dir = tmp.path().join(dir);
        new_vault(&dir);
        let mut old = dir.as_os_str().to_owned();
        old.push(".old");
        fs::rename(&dir, &old).unwrap();
        let to = tmp.path().join("bx");
        let mut full = vec!["vault"];
        full.extend(args.iter().map(|a| if *a == "bx" { s(&to) } else { a }));
        full.extend(["--passphrase-stdin", "--dir", s(&dir)]);
        let r = run(&full, &[P1]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{full:?}");
        assert!(dir.join("vault.json").exists());
        assert!(!Path::new(&old).exists());
    }
}

#[test]
fn change_passphrase_prints_the_warning() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    new_vault(&dir);
    let c = run(
        &[
            "vault",
            "change-passphrase",
            "--passphrase-stdin",
            "--dir",
            d,
        ],
        &[P1, P2],
    );
    assert!(c.ok(), "{}", c.err);
    assert!(c.out.contains(EARLIER_COPIES_WARNING));
    assert_eq!(
        c.out,
        format!("passphrase changed\n{EARLIER_COPIES_WARNING}\n")
    );
    assert!(
        run(
            &["vault", "verify", "--passphrase-stdin", "--dir", d],
            &[P2]
        )
        .ok()
    );
    assert!(
        !run(
            &["vault", "verify", "--passphrase-stdin", "--dir", d],
            &[P1]
        )
        .ok()
    );
}

#[test]
fn recover_then_old_passphrase_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    let key = new_vault(&dir);
    let c = run(
        &["vault", "recover", "--passphrase-stdin", "--dir", d],
        &[&key, P2],
    );
    assert!(c.ok(), "{}", c.err);
    assert_eq!(c.out.lines().next(), Some("vault recovered"));
    let new_key = after(&c.out, "recovery key: ");
    assert_eq!(new_key.len(), 77);
    assert_ne!(new_key, key);
    assert!(!c.out.lines().any(|l| l.starts_with("passphrase: ")));
    // Added by the stage 1 security review (findings F1 and F35): earlier copies still open
    // with the old passphrase and the key typed, and the owner is told.
    assert_eq!(c.out.lines().last(), Some(RECOVERY_WARNING));
    assert!(
        !run(
            &["vault", "verify", "--passphrase-stdin", "--dir", d],
            &[P1]
        )
        .ok()
    );
    assert!(
        run(
            &["vault", "verify", "--passphrase-stdin", "--dir", d],
            &[P2]
        )
        .ok()
    );
    let t = run(
        &["vault", "test-recovery", "--passphrase-stdin", "--dir", d],
        &[&key],
    );
    assert_eq!(
        (t.code, t.err.trim()),
        (1, "error: vault.wrong_recovery_key")
    );
}

#[test]
fn recover_with_a_generated_passphrase_prints_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    let key = new_vault(&dir);
    let c = run(
        &[
            "vault",
            "recover",
            "--generate",
            "--passphrase-stdin",
            "--dir",
            d,
        ],
        &[&key],
    );
    assert!(c.ok(), "{}", c.err);
    let lines: Vec<&str> = c.out.lines().collect();
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[0], "vault recovered");
    let words = lines[1].strip_prefix("passphrase: ").unwrap();
    assert_eq!(words.split(' ').count(), 6);
    let new_key = lines[2].strip_prefix("recovery key: ").unwrap();
    assert_eq!(new_key.len(), 77);
    assert_ne!(new_key, key);
    assert_eq!(lines[3], RECOVERY_WARNING);
    let v = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", d],
        &[words],
    );
    assert!(v.ok(), "{}", v.err);
}

#[test]
fn mistyped_recovery_key_names_the_group() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let key = new_vault(&dir);
    let mut chars: Vec<char> = key.chars().collect();
    chars[7] = if chars[7] == 'A' { 'B' } else { 'A' };
    let typo: String = chars.into_iter().collect();
    let t = run(
        &[
            "vault",
            "test-recovery",
            "--passphrase-stdin",
            "--dir",
            s(&dir),
        ],
        &[&typo],
    );
    assert_eq!(
        (t.code, t.err.trim()),
        (1, "error: vault.recovery_key_groups groups=2")
    );
}

#[test]
fn rotate_prints_new_recovery_key_and_old_backups() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    let b = tmp.path().join("b");
    let key = new_vault(&dir);
    let k = run(
        &[
            "vault",
            "backup",
            "--passphrase-stdin",
            "--dir",
            d,
            "--to",
            s(&b),
        ],
        &[P1],
    );
    assert!(k.ok(), "{}", k.err);
    let written = after(&k.out, "backup written: ");
    assert!(written.starts_with(&format!("{}/Croesus-backup-", s(&b))));

    let r = run(
        &["vault", "rotate", "--passphrase-stdin", "--dir", d],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[0], "keys rotated");
    assert_eq!(lines[1], "key generation: 2");
    let new_key = lines[2].strip_prefix("recovery key: ").unwrap();
    assert_eq!(new_key.len(), 77);
    assert_ne!(new_key, key);
    assert_eq!(lines[3], format!("delete old backup: {written}"));
}

/// A vault folder a restore set aside still opens with the passphrase and recovery key it had,
/// and rotation names it among the copies to delete (security review, findings F15 and F28).
#[test]
fn rotate_names_a_vault_folder_a_restore_set_aside() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    new_vault(&dir);
    let backup = backup_of(&dir, &tmp.path().join("b"));
    let c = run(
        &[
            "vault",
            "change-passphrase",
            "--passphrase-stdin",
            "--dir",
            d,
        ],
        &[P1, P2],
    );
    assert!(c.ok(), "{}", c.err);
    let r = run(
        &[
            "vault",
            "restore",
            "--passphrase-stdin",
            "--dir",
            d,
            "--from",
            s(&backup),
        ],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);
    let set_aside = after(&r.out, "previous vault set aside: ").to_owned();

    let r = run(
        &["vault", "rotate", "--passphrase-stdin", "--dir", d],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);
    assert!(
        r.out
            .lines()
            .any(|line| line == format!("delete old copy: {set_aside}")),
        "{}",
        r.out
    );
}

/// The destination of a first backup is stored before the backup is written, so that the
/// vault the backup restores still knows it, and rotation lists that backup (security review,
/// finding F28).
#[test]
fn rotate_after_restoring_a_first_backup_lists_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    new_vault(&dir);
    let k = run(
        &[
            "vault",
            "backup",
            "--passphrase-stdin",
            "--dir",
            d,
            "--to",
            s(&tmp.path().join("b")),
        ],
        &[P1],
    );
    assert!(k.ok(), "{}", k.err);
    let written = after(&k.out, "backup written: ").to_owned();
    let r = run(
        &[
            "vault",
            "restore",
            "--passphrase-stdin",
            "--dir",
            d,
            "--from",
            &written,
        ],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);

    let r = run(
        &["vault", "rotate", "--passphrase-stdin", "--dir", d],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);
    assert!(
        r.out
            .lines()
            .any(|line| line == format!("delete old backup: {written}")),
        "{}",
        r.out
    );
}

/// `rotate` on a vault folder that holds a file of the owner's is refused before anything in it
/// is changed: the code alone on standard error, a plain line saying what to do on standard
/// output, exit status 1, and the file kept. Before, the rotation exited 0 and the file was gone
/// from every folder (stage 1 security review, finding F18, reopened).
#[test]
fn rotate_refuses_a_vault_folder_holding_other_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    let key = new_vault(&dir);
    let notes = dir.join("notes.txt");
    fs::write(&notes, b"invented notes").unwrap();
    let header = fs::read(dir.join("vault.json")).unwrap();
    let r = run(
        &["vault", "rotate", "--passphrase-stdin", "--dir", d],
        &[P1],
    );
    assert_eq!(
        (r.code, r.err.as_str(), r.out.as_str()),
        (
            1,
            "error: vault.folder_holds_other_files\n",
            "keys not rotated: the vault folder holds files that are not the vault's own; move them out of the vault folder, then run croesus vault rotate again\n"
        )
    );
    assert_eq!(fs::read(&notes).unwrap(), b"invented notes");
    assert_eq!(fs::read(dir.join("vault.json")).unwrap(), header);
    for suffix in [".rotating", ".old", ".trash"] {
        assert!(!tmp.path().join(format!("v{suffix}")).exists(), "{suffix}");
    }
    let t = run(
        &["vault", "test-recovery", "--passphrase-stdin", "--dir", d],
        &[&key],
    );
    assert_eq!(
        (t.code, t.out.as_str()),
        (0, "recovery key ok\n"),
        "{}",
        t.err
    );

    // Moved out of the vault folder, the file no longer stops the rotation.
    fs::rename(&notes, tmp.path().join("notes.txt")).unwrap();
    let r = run(
        &["vault", "rotate", "--passphrase-stdin", "--dir", d],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);
    assert_eq!(r.out.lines().nth(1), Some("key generation: 2"), "{}", r.out);
}

/// `rotate` through a folder that is a symbolic link is refused before anything is read or
/// changed. Before, the swap renamed the link itself, emptied the folder it points to, failed
/// after the commit with `io.failed op=remove_dir`, printed no recovery key, and every later
/// command failed the same way (security review, findings F19 and F26).
#[cfg(unix)]
#[test]
fn rotate_through_a_link_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("elsewhere").join("target");
    std::fs::create_dir(tmp.path().join("elsewhere")).unwrap();
    new_vault(&target);
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let header = fs::read(target.join("vault.json")).unwrap();
    let r = run(
        &["vault", "rotate", "--passphrase-stdin", "--dir", s(&link)],
        &[P1],
    );
    assert_eq!(
        (r.code, r.err.trim(), r.out.as_str()),
        (1, "error: vault.folder_unusable reason=link", "")
    );
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read(target.join("vault.json")).unwrap(), header);
    let v = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", s(&target)],
        &[P1],
    );
    assert!(v.ok(), "{}", v.err);
    assert!(v.out.contains("key generation: 1"), "{}", v.out);
}

/// `--dir .` run inside the vault's folder is refused before anything is read or changed.
/// Before, the swap's names were made inside the vault (`..swap.lock`, `..rotating`,
/// `..snapshots`), and rotate and restore failed with `io.failed op=rename kind=ResourceBusy`
/// (security review, findings F25 and F30).
#[test]
fn a_folder_given_as_dot_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    new_vault(&dir);
    let from = backup_of(&dir, &tmp.path().join("b"));
    let names = || {
        let mut found: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        found.sort();
        found
    };
    let before = names();
    let commands: [&[&str]; 3] = [
        &["vault", "verify", "--passphrase-stdin", "--dir", "."],
        &["vault", "rotate", "--passphrase-stdin", "--dir", "."],
        &[
            "vault",
            "restore",
            "--passphrase-stdin",
            "--dir",
            ".",
            "--from",
            s(&from),
        ],
    ];
    for args in commands {
        let r = run_with(
            |c| {
                c.current_dir(&dir);
            },
            args,
            &[P1],
        );
        assert_eq!(
            (r.code, r.err.trim(), r.out.as_str()),
            (1, "error: vault.folder_unusable reason=name", ""),
            "{args:?}"
        );
        assert_eq!(names(), before, "{args:?}");
    }
}

#[test]
fn backup_then_restore_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d2 = tmp.path().join("d2");
    let b = tmp.path().join("b");
    new_vault(&dir);
    let k = run(
        &[
            "vault",
            "backup",
            "--passphrase-stdin",
            "--dir",
            s(&dir),
            "--to",
            s(&b),
        ],
        &[P1],
    );
    assert!(k.ok(), "{}", k.err);
    assert_eq!(k.out.lines().count(), 1);
    let written = after(&k.out, "backup written: ");
    let r = run(
        &[
            "vault",
            "restore",
            "--passphrase-stdin",
            "--dir",
            s(&d2),
            "--from",
            written,
        ],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);
    assert_eq!(r.out, "vault restored\n");
    let v = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", s(&d2)],
        &[P1],
    );
    assert_eq!(v.out, "vault ok\ndocuments: 0\nkey generation: 1\n");
}

// Added by the review of tasks 1.1b to 1.9 (problem 19).
#[test]
fn restore_with_the_recovery_key_recovers() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d2 = tmp.path().join("d2");
    let d3 = tmp.path().join("d3");
    let b = tmp.path().join("b");
    let key = new_vault(&dir);
    let k = run(
        &[
            "vault",
            "backup",
            "--passphrase-stdin",
            "--dir",
            s(&dir),
            "--to",
            s(&b),
        ],
        &[P1],
    );
    assert!(k.ok(), "{}", k.err);
    let written = after(&k.out, "backup written: ");

    let restore = |into: &Path, lines: &[&str]| {
        run(
            &[
                "vault",
                "restore",
                "--dir",
                s(into),
                "--from",
                written,
                "--recovery-key",
                "--passphrase-stdin",
            ],
            lines,
        )
    };
    let r = restore(&d2, &[&key, P2]);
    assert!(r.ok(), "{}", r.err);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[0], "vault restored");
    assert_eq!(lines[1], "vault recovered");
    let new_key = lines[2].strip_prefix("recovery key: ").unwrap();
    assert_eq!(new_key.len(), 77);
    assert_ne!(new_key, key);
    // Added by the stage 1 security review (findings F1 and F35): the backup restored still
    // opens with the key typed, and the owner is told.
    assert_eq!(lines[3], RECOVERY_WARNING);
    let verify = |p: &str| {
        run(
            &["vault", "verify", "--passphrase-stdin", "--dir", s(&d2)],
            &[p],
        )
    };
    assert!(verify(P2).ok());
    assert!(!verify(P1).ok());
    let t = run(
        &[
            "vault",
            "test-recovery",
            "--passphrase-stdin",
            "--dir",
            s(&d2),
        ],
        &[&key],
    );
    assert_eq!(
        (t.code, t.err.trim()),
        (1, "error: vault.wrong_recovery_key")
    );

    let weak = restore(&d3, &[&key, "olive kettle dragon"]);
    assert_eq!(
        (weak.code, weak.err.trim()),
        (1, "error: vault.passphrase_too_weak")
    );
    assert!(!d3.exists());
}

// Added by the stage 1 security review (finding F23): when the recovery after a restore with
// the recovery key failed, only the error was printed, although the key typed still opened the
// restored vault and `croesus vault recover` had still to be run.
#[test]
fn a_recovery_that_fails_after_a_restore_says_it_is_not_finished() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d2 = tmp.path().join("d2");
    let key = new_vault(&dir);
    // A backup whose database says no migration has been applied, over tables that exist: the
    // restore accepts it, and the upgrade inside `recover` then fails.
    let written = {
        let _starting = no_program_starting();
        let now = OffsetDateTime::now_utc();
        let session = vault::unlock_at(&VaultPaths::new(&dir), &Passphrase::new(P1), now).unwrap();
        session
            .conn()
            .execute_batch("PRAGMA user_version = 0")
            .unwrap();
        let info = backup::create(&session, &tmp.path().join("b"), now).unwrap();
        session.lock();
        info.path
    };
    let r = run(
        &[
            "vault",
            "restore",
            "--dir",
            s(&d2),
            "--from",
            s(&written),
            "--recovery-key",
            "--passphrase-stdin",
        ],
        &[&key, P2],
    );
    assert_eq!(r.code, 1, "{}", r.err);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], "vault restored");
    assert!(
        lines[1].starts_with("recovery not finished: ")
            && lines[1].ends_with("run croesus vault recover"),
        "{lines:?}"
    );
    assert!(r.err.starts_with("error: "), "{}", r.err);
    let t = run(
        &[
            "vault",
            "test-recovery",
            "--passphrase-stdin",
            "--dir",
            s(&d2),
        ],
        &[&key],
    );
    assert!(t.out.starts_with("recovery key ok"), "{}", t.err);
}

#[test]
fn relative_dir_works() {
    let tmp = tempfile::tempdir().unwrap();
    let at = tmp.path().to_path_buf();
    for command in ["create", "rotate", "verify"] {
        let mut args = vec!["vault", command, "--passphrase-stdin", "--dir", "v"];
        if command == "create" {
            args.push("--invented");
        }
        let r = run_with(
            |c| {
                c.current_dir(&at);
            },
            &args,
            &[P1],
        );
        assert!(r.ok(), "{command}: {}", r.err);
    }
    assert!(tmp.path().join("v").join("vault.json").exists());
}

/// `backup --to` typed as a relative path is stored made absolute, so that a run started in
/// another folder finds the same backups (task 1.10, note 0010).
#[test]
fn a_relative_backup_destination_is_stored_absolute() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let elsewhere = root.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    new_vault(&root.join("v"));
    let k = run_with(
        |c| {
            c.current_dir(&root);
        },
        &[
            "vault",
            "backup",
            "--passphrase-stdin",
            "--dir",
            "v",
            "--to",
            "b",
        ],
        &[P1],
    );
    assert!(k.ok(), "{}", k.err);
    let written = root.join(after(&k.out, "backup written: "));
    let r = run_with(
        |c| {
            c.current_dir(&elsewhere);
        },
        &["vault", "rotate", "--passphrase-stdin", "--dir", "../v"],
        &[P1],
    );
    assert!(r.ok(), "{}", r.err);
    let listed = after(&r.out, "delete old backup: ");
    assert_eq!(
        fs::canonicalize(listed).unwrap(),
        fs::canonicalize(&written).unwrap()
    );
}

#[test]
fn input_that_ends_early_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    new_vault(&dir);
    let v = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", s(&dir)],
        &[],
    );
    assert_eq!(
        (v.code, v.err.trim(), v.out.as_str()),
        (1, "error: cli.input_ended", "")
    );
}

#[test]
fn second_process_gets_in_use() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    new_vault(&dir);
    let held = {
        let _starting = no_program_starting();
        vault::unlock_at(
            &VaultPaths::new(&dir),
            &Passphrase::new(P1),
            OffsetDateTime::now_utc(),
        )
        .unwrap()
    };
    let stale = dir.join("vault.json.new");
    fs::write(&stale, b"left by the holder").unwrap();
    let v = run(
        &["vault", "verify", "--passphrase-stdin", "--dir", s(&dir)],
        &[P1],
    );
    assert_eq!((v.code, v.err.trim()), (1, "error: vault.in_use"));
    assert_eq!(fs::read(&stale).unwrap(), b"left by the holder");
    let _starting = no_program_starting();
    held.lock();
}

#[test]
fn output_never_contains_a_marker_or_a_typed_passphrase() {
    const MARKER: &str = "CANARY-7QX2M9KA";
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("v");
    let d = s(&dir);
    let b = tmp.path().join("b");
    let now = OffsetDateTime::now_utc();
    let starting = no_program_starting();
    let (session, _) = vault::create_at(
        &VaultPaths::new(&dir),
        &Passphrase::new(P1),
        VaultKind::Invented,
        KdfParams::FLOOR,
        now,
    )
    .unwrap();
    session
        .conn()
        .execute(
            "INSERT INTO settings (key, value) VALUES ('marker', ?1)",
            [MARKER],
        )
        .unwrap();
    session
        .documents()
        .put(format!("invented receipt {MARKER}").as_bytes(), now)
        .unwrap();
    session.lock();
    drop(starting);

    let runs = [
        run(
            &["vault", "verify", "--passphrase-stdin", "--dir", d],
            &[P1],
        ),
        run(
            &[
                "vault",
                "backup",
                "--passphrase-stdin",
                "--dir",
                d,
                "--to",
                s(&b),
            ],
            &[P1],
        ),
        run(
            &["vault", "rotate", "--passphrase-stdin", "--dir", d],
            &[P1],
        ),
    ];
    for r in runs {
        assert!(r.ok(), "{}", r.err);
        for stream in [&r.out, &r.err] {
            assert!(!stream.contains("CANARY"));
            assert!(!stream.contains(P1));
        }
    }
}

// `self-check` exists in debug builds only, as these three tests.
#[cfg(all(unix, debug_assertions))]
#[test]
fn memory_dumps_are_off() {
    // The binary itself, after its own start-up.
    assert_eq!(run(&["vault", "self-check", "--limits"], &[]).out, "0\n");
}

/// Where the soft limit is already 0 (as on the cloud machine), `memory_dumps_are_off` passes
/// without `harden_process`. Here a shell first raises the soft limit to the hard one, prints
/// it, and starts the binary in its place.
#[cfg(all(unix, debug_assertions))]
#[test]
fn memory_dumps_are_off_when_the_start_allows_them() {
    let out = std::process::Command::new("sh")
        .args([
            "-c",
            "ulimit -c \"$(ulimit -H -c)\" && ulimit -c && exec \"$0\" vault self-check --limits",
            env!("CARGO_BIN_EXE_croesus"),
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let (raised, inside) = text.split_once('\n').unwrap();
    assert_eq!(inside, "0\n", "started with the limit at {raised}");
}

#[cfg(debug_assertions)]
#[test]
fn a_crash_prints_only_a_code_location() {
    let c = run(&["vault", "self-check", "--panic"], &[]);
    assert!(!c.ok());
    assert!(c.out.is_empty());
    let line = c.err.strip_suffix('\n').unwrap();
    assert!(!line.contains('\n'));
    assert!(!line.contains("CANARY"));
    let place = line.strip_prefix("internal error at ").unwrap();
    let (file, number) = place.rsplit_once(':').unwrap();
    assert!(file.ends_with(".rs"));
    assert!(number.parse::<u32>().is_ok());
}
