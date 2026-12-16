//! `croesus`: the command-line tool over the core. Stage 0 knows only `--version`.
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
