# 0003 — The 14-day rule, enforced on both lock files

- **Date:** 2026-12-16
- **Stage and task:** 0.1b
- **Status:** decided

## What was decided

The rule "a new version is adopted only after it has been public for 14 days"
covers every version in `Cargo.lock` and `ui/pnpm-lock.yaml`, including
dependencies of dependencies, not only the ones named by hand.

`scripts/check-lock-age.sh` enforces it. It reads each locked version's
publication time from the crates.io index (`pubtime`) and from the npm
registry (`time`), and fails on any version published after "now minus 14
days". For a crate that is too young it prints the `cargo update --precise`
command that moves it back to the newest version that is old enough.

An exception is a line in `docs/decisions/young-versions.txt`
(`<cargo|npm> <package> <version> <NNNN>`) that points at an existing note
`docs/decisions/NNNN-*.md`. Exceptions are for security fixes only.

`just guards` runs `scripts/test-guards.sh` first, so a guard that has stopped
working fails the push. The variables `CROESUS_AGE_CUTOFF`,
`CROESUS_INDEX_DIR` and `CROESUS_NPM_DIR` exist only so the self-test can feed
the guard invented packages. `just guards` removes them before the real run,
and the guard announces it when one is set. Never set one to get a pass.

## Why

Most of a lock file is indirect dependencies; checking only the direct ones
would leave most of the code unchecked. pnpm's own `minimum-release-age`
setting acts only when it resolves versions, so a lock written with that
setting switched off would install without complaint; the guard reads the lock
itself.

## What else was considered

- Cargo's own publish-time option: still unstable in Rust 1.97.
- Checking direct dependencies only: leaves most of the lock unchecked.

## What changes because of it

`just guards` needs to reach `index.crates.io` and `registry.npmjs.org`. Both
are package registries and allowed on the build machine.
