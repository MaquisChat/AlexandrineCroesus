# 0002 — Workspace layout and the first lock file

- **Date:** 2026-12-16
- **Stage and task:** 0.1a (and 0.2, see the dated line at the end)
- **Status:** decided

## What was decided

- The Rust workspace uses resolver 3, edition 2024, version `0.0.0` for every
  crate, `publish = false`, no `license` field, and `unsafe_code = "deny"` for
  the whole workspace. Any place that needs `unsafe` must carry a visible
  `#[allow(unsafe_code)]` with a one-line reason. `crates/app` (stage 0 task
  0.4) is a member but not a default member, so `cargo test` never builds the
  window toolkit.
- `croesus --version` is parsed by hand. An argument-parsing library arrives
  with the first real subcommands in stage 1.
- The build commit: `CROESUS_COMMIT` if set and not blank, then
  `git rev-parse --short=12 HEAD`, then `unknown`. The build script reruns
  when `<git dir>/HEAD` or `<git dir>/logs/HEAD` changes (`HEAD` alone does not
  change on an ordinary commit). The value reaches the code as
  `CROESUS_BUILD_COMMIT`.

## Why

One flag does not justify about fifteen extra locked packages in the first
lock. `deny` rather than `forbid` for unsafe code, because stage 1 needs a
small number of operating-system calls (memory size, switching off memory
dumps) and `forbid` cannot be overridden locally.

## What else was considered

- `forbid` for unsafe code: blocks stage 1's few system calls.
- Reading the commit at run time: the app must show the commit it was built
  from, not the one in whatever folder it runs from.

## What changes because of it

The first `Cargo.lock` holds only the two workspace crates and no package from
crates.io.

## 2026-12-16, task 0.2: build-machine scripts

- `scripts/setup-linux.sh` installs the Ubuntu packages and the two audit
  tools (prebuilt, checked against their SHA-256 before use). It was run twice
  on Ubuntu 24.04, and once more with the audit tools removed so the download
  path ran; all three runs succeeded.
- `scripts/setup-mac.sh` has not been run on a Mac. Task 0.8 runs it on
  GitHub's Mac machine for the first time.
- The container (`.devcontainer/`) uses Microsoft's stock Ubuntu 24.04 image
  and two stock features, then runs `scripts/setup-linux.sh`. It is named by
  tag for now; task 0.7 brings it up on GitHub's Linux machine, runs `just ci`
  inside it, and replaces each tag with the digest it used.
