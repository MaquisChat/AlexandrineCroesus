mod accounts;
mod manifest;
mod names;
mod rng;
mod tree;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    // args_os: an argument that is not text is a usage error, not a crash, and is never echoed.
    // An empty folder name is refused: it would write into whatever folder the program runs in.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag, dir] if flag == "--out" && !dir.is_empty() => {
            match tree::write_tree(&PathBuf::from(dir)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("croesus-fixturegen: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: croesus-fixturegen --out <folder>");
            ExitCode::from(2)
        }
    }
}
