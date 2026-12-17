mod accounts;
mod bank;
mod manifest;
mod names;
mod rates;
mod rng;
mod tree;
mod vault_fixture;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    // args_os: an argument that is not text is a usage error, not a crash, and is never echoed.
    // An empty folder name is refused: it would write into whatever folder the program runs in.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [flag, dir] if flag == "--out" && !dir.is_empty() => {
            tree::write_tree(Path::new(dir)).map_err(|e| e.to_string())
        }
        [command, flag, dir]
            if command == "vault-fixture" && flag == "--out" && !dir.is_empty() =>
        {
            vault_fixture::make(Path::new(dir))
        }
        _ => {
            eprintln!("usage: croesus-fixturegen [vault-fixture] --out <folder>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("croesus-fixturegen: {e}");
            ExitCode::FAILURE
        }
    }
}
