//! `croesus`: the command-line tool over the core. Stage 0 knows only `--version`.
use std::process::ExitCode;

fn main() -> ExitCode {
    // args_os: an argument that is not text is a usage error, not a crash, and is never echoed.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--version" => {
            let info = croesus_core::build_info();
            println!("croesus {} ({})", info.version, info.commit);
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: croesus --version");
            ExitCode::from(2)
        }
    }
}
