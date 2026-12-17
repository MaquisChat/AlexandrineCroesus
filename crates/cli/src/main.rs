//! `croesus`: the command-line tool over the core, for tests and recovery (docs/design.md
//! section 9.7). `croesus --version` answers as in stage 0; everything else goes through `clap`.
use std::io::Write;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};

mod vault_cmd;

#[derive(clap::Parser)]
#[command(
    name = "croesus",
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Create, check, back up, restore and rotate a vault
    #[command(subcommand)]
    Vault(vault_cmd::VaultCommand),
}

fn main() -> ExitCode {
    // A crash prints where in the code it happened and nothing else: its message could hold
    // data (docs/design.md section 9.3).
    std::panic::set_hook(Box::new(|info| {
        let mut err = std::io::stderr().lock();
        let _ = match info.location() {
            Some(at) => writeln!(err, "internal error at {}:{}", at.file(), at.line()),
            None => writeln!(err, "internal error"),
        };
    }));
    if let Err(e) = croesus_core::vault::harden_process() {
        let _ = writeln!(std::io::stderr(), "error: {e}");
        return ExitCode::FAILURE;
    }

    // args_os: an argument that is not text is a usage error, not a crash, and is never echoed.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if let [flag] = args.as_slice()
        && flag == "--version"
    {
        let info = croesus_core::build_info();
        println!("croesus {} ({})", info.version, info.commit);
        return ExitCode::SUCCESS;
    }
    // clap would echo such an argument with its bytes replaced; its own error for it does not.
    let parsed = if args.iter().any(|arg| arg.to_str().is_none()) {
        Err(clap::Error::new(clap::error::ErrorKind::InvalidUtf8).with_cmd(&Cli::command()))
    } else {
        Cli::try_parse()
    };
    let cli = match parsed {
        Ok(cli) => cli,
        Err(e) => {
            print_parse_error(&e);
            return ExitCode::from(u8::try_from(e.exit_code()).unwrap_or(2));
        }
    };
    let result = match cli.command {
        Command::Vault(command) => vault_cmd::run(command),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "error: {e}");
            ExitCode::from(1)
        }
    }
}

/// Prints an error from reading the arguments without anything that was typed: an argument in
/// the wrong place may be a passphrase or a recovery key (stage 1 security review, findings F10
/// and F34). Help is printed as `clap` writes it, from the definitions. Every other error is a
/// fixed line with `clap`'s name for the kind of error, then the usage of the command it
/// concerns, which `clap` makes from the definitions, never from what was typed.
fn print_parse_error(e: &clap::Error) {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    match e.kind() {
        ErrorKind::DisplayHelp
        | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        | ErrorKind::DisplayVersion => {
            let _ = e.print();
        }
        kind => {
            let usage = match e.get(ContextKind::Usage) {
                Some(ContextValue::StyledStr(usage)) => usage.to_string(),
                _ => Cli::command().render_usage().to_string(),
            };
            let _ = write!(
                std::io::stderr(),
                "error: cli.usage kind={kind:?}\n\n{}\n\nFor more information, try '--help'.\n",
                usage.trim_end()
            );
        }
    }
}
