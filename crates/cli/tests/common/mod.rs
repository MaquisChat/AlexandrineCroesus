//! Runs the real `croesus` binary for the end-to-end tests (`vault_cli.rs`, `vault_leak.rs`).
#![allow(dead_code)]

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};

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

/// Held while this test process starts a program, and while a test works on a vault in this
/// process. A program being started holds a copy of every open file of the test process until it
/// has started (closed then, as Rust opens every file close-on-exec). A vault lock that a test
/// closes in that moment stays held by the copy, so the next unlock gives `vault.in_use` (seen on
/// the Mac in run 49937831987, and on Linux with many test threads; note 0010, 2026-12-17).
static STARTING: Mutex<()> = Mutex::new(());

/// Waits until no program is being started by this process, and keeps others from starting until
/// the guard is dropped. Hold it around every vault operation a test runs in this process, and
/// never across a call to `run` or `run_with`, which take it themselves.
pub fn no_program_starting() -> MutexGuard<'static, ()> {
    STARTING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Starts `command` while no vault operation runs in this process (see `no_program_starting`).
pub fn spawn(command: &mut Command) -> std::process::Child {
    let _starting = no_program_starting();
    command.spawn().unwrap()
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
    let mut child = spawn(&mut command);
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
