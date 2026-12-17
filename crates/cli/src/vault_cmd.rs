//! `croesus vault …`: the vault commands, within docs/design.md section 9.7
//! (docs/plans/stage-1-vault.md, task 1.10).
//!
//! Secrets are never arguments. They are read in order (the present passphrase or the recovery
//! key, then the new passphrase) from the terminal, a hidden prompt for a passphrase and a
//! visible line for a recovery key, or, for an invented vault only, one per line of standard
//! input (`--passphrase-stdin`). Every rule about a real vault is checked before a secret is
//! read or anything is changed. Nothing printed holds an amount, a description or a secret
//! other than a new recovery key or a generated passphrase, which are printed once to be kept.

use std::fmt;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

use croesus_core::error::Error;
use croesus_core::settings;
use croesus_core::vault::backup::{self, Credential, Previous, RestoreReport};
use croesus_core::vault::rotate::{self, Rotated};
use croesus_core::vault::{
    self, HeaderSource, Passphrase, RECOVERY_WARNING, RecoveryKey, VaultKind, VaultPaths,
    VaultSession,
};
use time::OffsetDateTime;
use zeroize::Zeroizing;

/// What every command but `self-check` takes.
#[derive(clap::Args)]
pub struct Common {
    /// The vault's folder
    #[arg(long)]
    pub dir: PathBuf,
    /// Read each secret from a line of standard input (invented vaults only)
    #[arg(long)]
    pub passphrase_stdin: bool,
}

#[derive(clap::Subcommand)]
pub enum VaultCommand {
    /// Make a new vault in a folder that is missing or empty
    Create {
        #[command(flatten)]
        common: Common,
        /// An invented vault, for tests and development
        #[arg(long)]
        invented: bool,
        /// Generate a passphrase of six words instead of reading one
        #[arg(long)]
        generate: bool,
    },
    /// Check the database, its settings and every document
    Verify {
        #[command(flatten)]
        common: Common,
    },
    /// Choose a new passphrase (invented vaults only)
    ChangePassphrase {
        #[command(flatten)]
        common: Common,
        /// Generate a passphrase of six words instead of reading one
        #[arg(long)]
        generate: bool,
    },
    /// Open the vault with its recovery key, choose a new passphrase and take a new recovery key
    Recover {
        #[command(flatten)]
        common: Common,
        /// Generate a passphrase of six words instead of reading one
        #[arg(long)]
        generate: bool,
    },
    /// Check that a recovery key opens the vault (invented vaults only)
    TestRecovery {
        #[command(flatten)]
        common: Common,
    },
    /// Replace every key and encrypt everything again
    Rotate {
        #[command(flatten)]
        common: Common,
    },
    /// Write a verified backup into a folder
    Backup {
        #[command(flatten)]
        common: Common,
        /// The folder the backup goes into
        #[arg(long)]
        to: PathBuf,
    },
    /// Put a backup in place of the vault; a vault already there is kept beside it
    Restore {
        #[command(flatten)]
        common: Common,
        /// The backup's folder
        #[arg(long)]
        from: PathBuf,
        /// Open the backup with its recovery key; a new passphrase and recovery key follow
        #[arg(long)]
        recovery_key: bool,
        /// Generate the new passphrase instead of reading one
        #[arg(long, requires = "recovery_key")]
        generate: bool,
    },
    /// Checks of this program itself (debug builds only)
    #[cfg(debug_assertions)]
    SelfCheck(SelfCheck),
}

/// `croesus vault self-check --limits | --panic`.
#[cfg(debug_assertions)]
#[derive(clap::Args)]
#[group(required = true, multiple = false)]
pub struct SelfCheck {
    /// Print the core-file size limit
    #[arg(long)]
    limits: bool,
    /// Crash on purpose
    #[arg(long)]
    panic: bool,
}

/// Why a command stopped. `Display` is the code alone, or the core error's text.
#[derive(Debug)]
pub enum CliError {
    PassphraseStdinRealVault,
    RecoveryKeyNeedsTerminal,
    NotAvailableForRealVault,
    PassphrasesDiffer,
    InputEnded,
    NoTerminal,
    Core(Error),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::PassphraseStdinRealVault => f.write_str("cli.passphrase_stdin_real_vault"),
            CliError::RecoveryKeyNeedsTerminal => f.write_str("cli.recovery_key_needs_terminal"),
            CliError::NotAvailableForRealVault => f.write_str("cli.not_available_for_real_vault"),
            CliError::PassphrasesDiffer => f.write_str("cli.passphrases_differ"),
            CliError::InputEnded => f.write_str("cli.input_ended"),
            CliError::NoTerminal => f.write_str("cli.no_terminal"),
            CliError::Core(e) => fmt::Display::fmt(e, f),
        }
    }
}

impl From<Error> for CliError {
    fn from(e: Error) -> Self {
        CliError::Core(e)
    }
}

/// Room for a line of standard input before its buffer would grow, which would leave an
/// unwiped copy of the part already read.
const LINE_CAPACITY: usize = 1024;

/// Where secrets come from: lines of standard input, or the terminal.
pub struct Input {
    stdin_lines: bool,
}

impl Input {
    pub fn new(passphrase_stdin: bool) -> Self {
        Self {
            stdin_lines: passphrase_stdin,
        }
    }

    /// The present passphrase: a line of standard input, or the hidden prompt "Passphrase: ".
    fn passphrase(&mut self) -> Result<Passphrase, CliError> {
        let text = self.secret("Passphrase: ")?;
        Ok(Passphrase::new(&text))
    }

    /// A new passphrase: generated, one line of standard input, or the hidden prompts
    /// "New passphrase: " and "New passphrase again: ", which must agree.
    fn new_passphrase(&mut self, generate: bool) -> Result<Passphrase, CliError> {
        if generate {
            return Ok(Passphrase::generate()?);
        }
        let first = self.secret("New passphrase: ")?;
        if !self.stdin_lines {
            let again = self.secret("New passphrase again: ")?;
            if *first != *again {
                return Err(CliError::PassphrasesDiffer);
            }
        }
        Ok(Passphrase::new(&first))
    }

    /// A recovery key: a line of standard input; without `--passphrase-stdin` the text
    /// "Recovery key: " goes to standard error first and the line is typed visibly.
    fn recovery_key(&mut self) -> Result<RecoveryKey, CliError> {
        if !self.stdin_lines {
            let mut err = io::stderr().lock();
            // A prompt that cannot be shown does not stop the input.
            let _ = err.write_all(b"Recovery key: ").and_then(|()| err.flush());
        }
        let line = read_line()?;
        Ok(RecoveryKey::parse(&line)?)
    }

    /// A line of standard input, or what is typed at the hidden prompt `prompt`
    /// (`rpassword` writes the prompt to the terminal and reads from it).
    fn secret(&mut self, prompt: &str) -> Result<Zeroizing<String>, CliError> {
        if self.stdin_lines {
            return read_line();
        }
        rpassword::prompt_password(prompt)
            .map(Zeroizing::new)
            .map_err(|e| match e.kind() {
                io::ErrorKind::UnexpectedEof => CliError::InputEnded,
                _ => CliError::NoTerminal,
            })
    }
}

/// One line of standard input without its line end ("\n" or "\r\n"); nothing else is removed.
/// `InputEnded` when standard input ends before the line.
fn read_line() -> Result<Zeroizing<String>, CliError> {
    let mut line = Zeroizing::new(String::with_capacity(LINE_CAPACITY));
    let read = io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| Error::Io {
            op: "read_input",
            kind: e.kind(),
        })?;
    if read == 0 {
        return Err(CliError::InputEnded);
    }
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    Ok(line)
}

/// Writes `parts` and a line end to standard output, flushed. Each part is written as it is,
/// so a secret is not copied into a new string first.
fn say(parts: &[&str]) -> Result<(), CliError> {
    let mut out = io::stdout().lock();
    parts
        .iter()
        .try_for_each(|part| out.write_all(part.as_bytes()))
        .and_then(|()| out.write_all(b"\n"))
        .and_then(|()| out.flush())
        .map_err(|e| {
            CliError::Core(Error::Io {
                op: "write_output",
                kind: e.kind(),
            })
        })
}

/// What `restore --recovery-key` prints when the recovery that follows the restore fails: the
/// key typed still opens the restored vault until `croesus vault recover` has run (added by the
/// stage 1 security review, finding F23).
const RECOVERY_NOT_FINISHED: &str = "recovery not finished: the vault is restored, but the recovery key you typed still opens it and its passphrase is the backup's; to set a new passphrase and recovery key, run croesus vault recover";

/// What `rotate` prints when the vault folder holds a file or folder that is not the vault's
/// own: the rotation would have discarded it with the old folder, so it is refused before
/// anything is changed, and the owner moves such files out first. The error that follows names
/// no file, since the names are the owner's (added by the stage 1 security review, finding
/// F18).
const OTHER_FILES_IN_VAULT_FOLDER: &str = "keys not rotated: the vault folder holds files that are not the vault's own; move them out of the vault folder, then run croesus vault rotate again";

/// "recovery key: <77 characters>".
fn say_recovery_key(key: &RecoveryKey) -> Result<(), CliError> {
    let display = Zeroizing::new(key.to_display());
    say(&["recovery key: ", &display])
}

/// "passphrase: <six words>", only for a generated passphrase.
fn say_generated(passphrase: &Passphrase) -> Result<(), CliError> {
    match passphrase.reveal_generated() {
        Some(words) => say(&["passphrase: ", words]),
        None => Ok(()),
    }
}

/// What a command does, for the rules about a real vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Create,
    /// Unlock with the passphrase and nothing more: `verify`, `backup`, `open_vault`.
    Open,
    ChangePassphrase,
    Recover,
    TestRecovery,
    Rotate,
    RestoreWithPassphrase,
    RestoreWithRecoveryKey,
}

/// Which of the two streams rule 2 looks at is a terminal.
#[derive(Debug, Clone, Copy)]
struct Terminals {
    stdin: bool,
    stdout: bool,
}

/// `rules` with the terminals of this process (`std::io::IsTerminal`), and `dev_build` true in
/// a debug build.
fn check_rules(action: Action, kind: VaultKind, passphrase_stdin: bool) -> Result<(), CliError> {
    let terminals = Terminals {
        stdin: io::stdin().is_terminal(),
        stdout: io::stdout().is_terminal(),
    };
    rules(
        action,
        kind,
        passphrase_stdin,
        terminals,
        cfg!(debug_assertions),
    )
}

/// The rules of docs/design.md section 9.7 for a vault of `kind`, in this order:
/// 1. `--passphrase-stdin` with a vault that is not invented (`create` without `--invented`
///    makes a real one): `PassphraseStdinRealVault`;
/// 2. on a real vault, an action that prints a new recovery key (`create`, `recover`,
///    `rotate`, `restore --recovery-key`) while standard output is not a terminal, or one that
///    reads a recovery key (`recover`, `restore --recovery-key`) while standard input is not a
///    terminal: `RecoveryKeyNeedsTerminal`;
/// 3. `change-passphrase` or `test-recovery` on a real vault: `NotAvailableForRealVault`;
/// 4. in a debug build (`dev_build`), any other action on a real vault:
///    `vault.real_vault_in_dev_build`, so that a debug build asks for no secret of a real vault
///    (security review, finding F22). It comes last, so that rules 1 to 3 answer as in a
///    release build, which is what the tests of the binary check.
///
/// It reads nothing itself, so that each half of rule 2 can be tested without a terminal.
fn rules(
    action: Action,
    kind: VaultKind,
    passphrase_stdin: bool,
    terminals: Terminals,
    dev_build: bool,
) -> Result<(), CliError> {
    if kind == VaultKind::Invented {
        return Ok(());
    }
    if passphrase_stdin {
        return Err(CliError::PassphraseStdinRealVault);
    }
    let prints_recovery_key = matches!(
        action,
        Action::Create | Action::Recover | Action::Rotate | Action::RestoreWithRecoveryKey
    );
    let reads_recovery_key = matches!(action, Action::Recover | Action::RestoreWithRecoveryKey);
    if (prints_recovery_key && !terminals.stdout) || (reads_recovery_key && !terminals.stdin) {
        return Err(CliError::RecoveryKeyNeedsTerminal);
    }
    if matches!(action, Action::ChangePassphrase | Action::TestRecovery) {
        return Err(CliError::NotAvailableForRealVault);
    }
    if dev_build {
        return Err(CliError::Core(Error::RealVaultInDevBuild));
    }
    Ok(())
}

/// `<root>.old`: where a swap that was cut short (create, restore, rotation) leaves the vault
/// it was replacing. The core's repair, which runs at the next unlock or restore before any
/// secret is tried, moves it back into place, so a secret read for the root may reach it. The
/// name is the core's (`swap::OLD`, the folder its debug-build guard also reads), and the root
/// is kept by `VaultPaths` without a trailing separator, as the core appends to it.
fn left_by_a_swap(paths: &VaultPaths) -> VaultPaths {
    let mut old = paths.root().as_os_str().to_owned();
    old.push(".old");
    VaultPaths::new(PathBuf::from(old))
}

/// The rules for `action` once more, for the vault in `<root>.old` when `vault::peek` reads
/// one there. A header that does not load opens with no secret, so it is passed over.
fn check_left_by_a_swap(
    paths: &VaultPaths,
    action: Action,
    passphrase_stdin: bool,
) -> Result<(), CliError> {
    match vault::peek(&left_by_a_swap(paths)) {
        Ok(found) => check_rules(action, found.kind, passphrase_stdin),
        Err(_) => Ok(()),
    }
}

/// The paths of `--dir`, as typed, once the rules for `action` allow the kind the header there
/// states (`vault::peek`) and the kind of a vault an interrupted swap left in `<root>.old`.
/// When the root holds no vault but `<root>.old` does (a swap or its repair cut short between
/// two renames), the rules for that vault decide alone and the command goes on: the core's
/// unlock moves the vault back before it tries the secret (security review, findings F13 and
/// F20). Otherwise `vault::peek`'s error is returned when it reads no vault.
fn checked_paths(common: &Common, action: Action) -> Result<VaultPaths, CliError> {
    let paths = VaultPaths::new(&common.dir);
    match vault::peek(&paths) {
        Ok(found) => check_rules(action, found.kind, common.passphrase_stdin)?,
        Err(Error::NotFound) if vault::peek(&left_by_a_swap(&paths)).is_ok() => {}
        Err(e) => return Err(e.into()),
    }
    check_left_by_a_swap(&paths, action, common.passphrase_stdin)?;
    Ok(paths)
}

/// Opens the vault of `--dir` with its passphrase: `vault::peek`, the rules for a command that
/// only unlocks, the passphrase read from `input`, `vault::unlock`.
pub fn open_vault(common: &Common, input: &mut Input) -> Result<VaultSession, CliError> {
    let paths = checked_paths(common, Action::Open)?;
    unlock(&paths, input).map(|(session, _)| session)
}

/// Reads the passphrase and unlocks; the passphrase is handed back for a command that needs
/// it again.
fn unlock(paths: &VaultPaths, input: &mut Input) -> Result<(VaultSession, Passphrase), CliError> {
    let passphrase = input.passphrase()?;
    let session = vault::unlock(paths, &passphrase)?;
    Ok((session, passphrase))
}

/// Runs one `croesus vault` command.
pub fn run(command: VaultCommand) -> Result<(), CliError> {
    match command {
        VaultCommand::Create {
            common,
            invented,
            generate,
        } => create(&common, invented, generate),
        VaultCommand::Verify { common } => verify(&common),
        VaultCommand::ChangePassphrase { common, generate } => change_passphrase(&common, generate),
        VaultCommand::Recover { common, generate } => recover(&common, generate),
        VaultCommand::TestRecovery { common } => test_recovery(&common),
        VaultCommand::Rotate { common } => rotate_keys(&common),
        VaultCommand::Backup { common, to } => write_backup(&common, &to),
        VaultCommand::Restore {
            common,
            from,
            recovery_key,
            generate,
        } => restore(&common, &from, recovery_key, generate),
        #[cfg(debug_assertions)]
        VaultCommand::SelfCheck(check) => self_check(&check),
    }
}

/// `create`: the rules, the new passphrase, its strength (before calibration, which takes
/// seconds), `vault::calibrate`, `vault::create`.
fn create(common: &Common, invented: bool, generate: bool) -> Result<(), CliError> {
    let kind = if invented {
        VaultKind::Invented
    } else {
        VaultKind::Real
    };
    check_rules(Action::Create, kind, common.passphrase_stdin)?;
    let passphrase = Input::new(common.passphrase_stdin).new_passphrase(generate)?;
    passphrase.check_strength()?;
    let kdf = vault::calibrate()?;
    let (session, key) = vault::create(&VaultPaths::new(&common.dir), &passphrase, kind, kdf)?;
    session.lock();
    say(&["vault created"])?;
    say_generated(&passphrase)?;
    say_recovery_key(&key)
}

/// `verify`: `VaultSession::verify` on the unlocked vault.
fn verify(common: &Common) -> Result<(), CliError> {
    let session = open_vault(common, &mut Input::new(common.passphrase_stdin))?;
    let report = session.verify();
    session.lock();
    let report = report?;
    say(&["vault ok"])?;
    say(&["documents: ", &report.documents.to_string()])?;
    say(&["key generation: ", &report.key_generation.to_string()])?;
    if report.header_source == HeaderSource::Previous {
        say(&["header: previous copy used"])?;
    }
    Ok(())
}

/// `change-passphrase`: unlock, the new passphrase, `reauth` with the passphrase just typed,
/// `VaultSession::change_passphrase`.
fn change_passphrase(common: &Common, generate: bool) -> Result<(), CliError> {
    let paths = checked_paths(common, Action::ChangePassphrase)?;
    let mut input = Input::new(common.passphrase_stdin);
    let (mut session, present) = unlock(&paths, &mut input)?;
    let new = input.new_passphrase(generate)?;
    let changed = session
        .reauth(&present)
        .and_then(|reauth| session.change_passphrase(&reauth, &new, OffsetDateTime::now_utc()));
    session.lock();
    let changed = changed?;
    say(&["passphrase changed"])?;
    say_generated(&new)?;
    say(&[changed.warning])
}

/// `recover`: the recovery key (parsed at once, so a mistyped group is named before anything
/// else is asked), the new passphrase, `vault::recover`.
fn recover(common: &Common, generate: bool) -> Result<(), CliError> {
    let paths = checked_paths(common, Action::Recover)?;
    let mut input = Input::new(common.passphrase_stdin);
    let key = input.recovery_key()?;
    let new = input.new_passphrase(generate)?;
    finish_recovery(&paths, &key, &new)
}

/// `vault::recover`, then "vault recovered", the generated passphrase, the new recovery key and
/// `RECOVERY_WARNING`: earlier copies still open with the old passphrase and the key typed
/// (added by the stage 1 security review, findings F1 and F35).
fn finish_recovery(
    paths: &VaultPaths,
    key: &RecoveryKey,
    new: &Passphrase,
) -> Result<(), CliError> {
    let (session, new_key) = vault::recover(paths, key, new)?;
    session.lock();
    say(&["vault recovered"])?;
    say_generated(new)?;
    say_recovery_key(&new_key)?;
    say(&[RECOVERY_WARNING])
}

/// `test-recovery`: `vault::test_recovery_key`, which takes no lock and writes nothing.
fn test_recovery(common: &Common) -> Result<(), CliError> {
    let paths = checked_paths(common, Action::TestRecovery)?;
    let key = Input::new(common.passphrase_stdin).recovery_key()?;
    vault::test_recovery_key(&paths, &key)?;
    say(&["recovery key ok"])
}

/// `rotate`: unlock, then `rotate::rotate` with the same passphrase. On failure the session it
/// hands back, if any, is dropped, which locks the vault; a vault folder holding other files
/// (`vault.folder_holds_other_files`) prints `OTHER_FILES_IN_VAULT_FOLDER` before the error.
/// Each older copy the report lists is printed as "delete old backup: <path>" for a backup and
/// "delete old copy: <path>" for the others (an unfinished backup, a vault folder a restore set
/// aside, a whole copy).
fn rotate_keys(common: &Common) -> Result<(), CliError> {
    let paths = checked_paths(common, Action::Rotate)?;
    let (session, passphrase) = unlock(&paths, &mut Input::new(common.passphrase_stdin))?;
    let rotated = rotate::rotate(session, &passphrase, OffsetDateTime::now_utc());
    let Rotated {
        session,
        recovery_key,
        report,
    } = match rotated {
        Ok(rotated) => rotated,
        Err(failed) => {
            if matches!(failed.error, Error::FolderHoldsOtherFiles) {
                say(&[OTHER_FILES_IN_VAULT_FOLDER])?;
            }
            return Err(CliError::Core(failed.error));
        }
    };
    session.lock();
    say(&["keys rotated"])?;
    say(&["key generation: ", &report.new_generation.to_string()])?;
    say_recovery_key(&recovery_key)?;
    for stale in &report.stale_backups {
        let what = match stale.kind {
            backup::CopyKind::Backup => "delete old backup: ",
            _ => "delete old copy: ",
        };
        say(&[what, &stale.path.display().to_string()])?;
    }
    Ok(())
}

/// `backup`: `to` (made absolute against the present folder, so that it means the same folder
/// to a later run started elsewhere) stored as the backup destination, then `backup::create`
/// into `to`. The destination is stored first so that the backup's own copy of the database
/// holds it: a vault restored from it then still knows where its backups are, and rotation
/// lists them (security review, finding F28).
fn write_backup(common: &Common, to: &Path) -> Result<(), CliError> {
    let session = open_vault(common, &mut Input::new(common.passphrase_stdin))?;
    let written = std::path::absolute(to)
        .map_err(|e| Error::Io {
            op: "path",
            kind: e.kind(),
        })
        .and_then(|destination| settings::set_backup_destination(session.conn(), &destination))
        .and_then(|()| backup::create(&session, to, OffsetDateTime::now_utc()));
    session.lock();
    say(&["backup written: ", &written?.path.display().to_string()])
}

/// `restore`. The rules hold for the kind the backup states (`backup::describe_backup`) and,
/// when the folder already holds a vault, for its kind too: the same passphrase or recovery
/// key opens both. They hold as well for a vault an interrupted swap left in `<root>.old`,
/// which the restore's repair moves back before it tries the secret on it (added by the review
/// of tasks 1.10 to 1.11b). Every secret is read, and a new passphrase checked, before
/// anything is restored. With the recovery key, `vault::recover` follows with the same key,
/// so that the key typed opens nothing in the vault folder afterwards (docs/design.md section
/// 9.2); the backup restored and the copy of the vault that was there still open with it, which
/// `RECOVERY_WARNING` says (security review, findings F1 and F35). If it fails, the vault is
/// restored, `RECOVERY_NOT_FINISHED` is printed before the error (added by the stage 1 security
/// review, finding F23), and `croesus vault recover` finishes the change.
fn restore(
    common: &Common,
    from: &Path,
    recovery_key: bool,
    generate: bool,
) -> Result<(), CliError> {
    let action = if recovery_key {
        Action::RestoreWithRecoveryKey
    } else {
        Action::RestoreWithPassphrase
    };
    check_rules(
        action,
        backup::describe_backup(from)?.kind,
        common.passphrase_stdin,
    )?;
    let paths = VaultPaths::new(&common.dir);
    if let Ok(present) = vault::peek(&paths) {
        check_rules(action, present.kind, common.passphrase_stdin)?;
    }
    check_left_by_a_swap(&paths, action, common.passphrase_stdin)?;
    let mut input = Input::new(common.passphrase_stdin);
    if recovery_key {
        let key = input.recovery_key()?;
        let new = input.new_passphrase(generate)?;
        new.check_strength()?;
        let report = backup::restore(
            from,
            &paths,
            Credential::RecoveryKey(&key),
            OffsetDateTime::now_utc(),
        )?;
        say_restored(&report)?;
        if report.needs_recover
            && let Err(e) = finish_recovery(&paths, &key, &new)
        {
            say(&[RECOVERY_NOT_FINISHED])?;
            return Err(e);
        }
        Ok(())
    } else {
        let passphrase = input.passphrase()?;
        let report = backup::restore(
            from,
            &paths,
            Credential::Passphrase(&passphrase),
            OffsetDateTime::now_utc(),
        )?;
        say_restored(&report)
    }
}

/// "vault restored", then where the vault that was there went.
fn say_restored(report: &RestoreReport) -> Result<(), CliError> {
    say(&["vault restored"])?;
    match &report.previous {
        Previous::None => Ok(()),
        Previous::BackedUp(path) => {
            say(&["previous vault backed up: ", &path.display().to_string()])
        }
        Previous::SetAside(path) => {
            say(&["previous vault set aside: ", &path.display().to_string()])
        }
    }
}

/// `self-check --limits`: the core-file size limit, or "none"; `--panic`: a crash whose message
/// holds a marker, which the panic hook must not print.
#[cfg(debug_assertions)]
fn self_check(check: &SelfCheck) -> Result<(), CliError> {
    if check.limits {
        return match vault::core_dump_limit() {
            Some(limit) => say(&[&limit.to_string()]),
            None => say(&["none"]),
        };
    }
    panic!("self-check CANARY-7QX2M9KA");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code a rule check answers with, or "ok".
    fn answer(result: Result<(), CliError>) -> String {
        match result {
            Ok(()) => "ok".to_owned(),
            Err(e) => e.to_string(),
        }
    }

    /// A debug build refuses a real vault before it reads a secret for it, whatever the
    /// terminals: the core's own refusal came only after the passphrase or recovery key had
    /// been asked for (added by the stage 1 security review, finding F22).
    #[cfg(debug_assertions)]
    #[test]
    fn a_debug_build_refuses_a_real_vault_before_any_secret_is_read() {
        for action in [Action::Open, Action::RestoreWithPassphrase] {
            assert_eq!(
                answer(check_rules(action, VaultKind::Real, false)),
                "vault.real_vault_in_dev_build",
                "{action:?}"
            );
            assert_eq!(
                answer(check_rules(action, VaultKind::Invented, false)),
                "ok",
                "{action:?}"
            );
        }
    }

    /// Every test that runs the binary has both streams on pipes, where the half of rule 2
    /// about standard output already refuses; so the rules are decided from the two terminal
    /// flags, and each half is pinned here (added by the review of tasks 1.10 to 1.11b).
    #[test]
    fn each_rule_for_a_real_vault_holds_whatever_the_terminals() {
        const OK: &str = "ok";
        const TERMINAL: &str = "cli.recovery_key_needs_terminal";
        const NOT: &str = "cli.not_available_for_real_vault";
        let states = [
            Terminals {
                stdin: true,
                stdout: true,
            },
            Terminals {
                stdin: true,
                stdout: false,
            },
            Terminals {
                stdin: false,
                stdout: true,
            },
            Terminals {
                stdin: false,
                stdout: false,
            },
        ];
        // The answer for a real vault without --passphrase-stdin, in the order of `states`, in
        // a release build; a debug build answers DEV where this says OK (finding F22).
        const DEV: &str = "vault.real_vault_in_dev_build";
        let table = [
            (Action::Create, [OK, TERMINAL, OK, TERMINAL]),
            (Action::Open, [OK, OK, OK, OK]),
            (Action::ChangePassphrase, [NOT, NOT, NOT, NOT]),
            (Action::Recover, [OK, TERMINAL, TERMINAL, TERMINAL]),
            (Action::TestRecovery, [NOT, NOT, NOT, NOT]),
            (Action::Rotate, [OK, TERMINAL, OK, TERMINAL]),
            (Action::RestoreWithPassphrase, [OK, OK, OK, OK]),
            (
                Action::RestoreWithRecoveryKey,
                [OK, TERMINAL, TERMINAL, TERMINAL],
            ),
        ];
        for (action, answers) in table {
            for (terminals, release) in states.into_iter().zip(answers) {
                for dev_build in [false, true] {
                    let want = if dev_build && release == OK {
                        DEV
                    } else {
                        release
                    };
                    let at = |kind, passphrase_stdin| {
                        answer(rules(action, kind, passphrase_stdin, terminals, dev_build))
                    };
                    let case = format!("{action:?} {terminals:?} dev_build={dev_build}");
                    assert_eq!(at(VaultKind::Real, false), want, "{case}");
                    assert_eq!(
                        at(VaultKind::Real, true),
                        "cli.passphrase_stdin_real_vault",
                        "{case}"
                    );
                    assert_eq!(at(VaultKind::Invented, false), OK, "{case}");
                    assert_eq!(at(VaultKind::Invented, true), OK, "{case}");
                }
            }
        }
    }
}
