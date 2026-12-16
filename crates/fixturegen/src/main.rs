mod accounts;
mod manifest;
mod names;
mod rng;
mod tree;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, dir] if flag == "--out" => match tree::write_tree(&PathBuf::from(dir)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("croesus-fixturegen: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: croesus-fixturegen --out <folder>");
            ExitCode::from(2)
        }
    }
}
