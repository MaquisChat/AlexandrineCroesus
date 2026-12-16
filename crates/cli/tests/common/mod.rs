//! Runs the real `croesus` binary for the end-to-end tests (`vault_cli.rs`, `vault_leak.rs`).
#![allow(dead_code)]

use std::io::Write;
use std::process::{Command, Stdio};

pub const P1: &str = "invented fixture passphrase only";
pub const P2: &str = "second invented passphrase here";

/// How a run of the binary ended: its exit status and both output streams.
pub struct Run {
    /// The exit status, or -1 when a signal ended the process.
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Run {
    pub fn ok(&self) -> bool {
        self.code == 0
    }
}

/// `run_with` with nothing changed.
pub fn run(args: &[&str], stdin_lines: &[&str]) -> Run {
    run_with(|_| {}, args, stdin_lines)
}

/// Runs `croesus` with `args`, all three streams piped; `setup` may change the command first.
/// Each line of `stdin_lines` and a "\n" go to standard input, which is then closed.
pub fn run_with(setup: impl FnOnce(&mut Command), args: &[&str], stdin_lines: &[&str]) -> Run {
    let mut command = Command::new(env!("CARGO_BIN_EXE_croesus"));
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    setup(&mut command);
    let mut child = command.spawn().unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for line in stdin_lines {
            // A program that refuses before it reads has closed its end: that is not a failure.
            let _ = stdin.write_all(line.as_bytes());
            let _ = stdin.write_all(b"\n");
        }
    }
    let output = child.wait_with_output().unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}
