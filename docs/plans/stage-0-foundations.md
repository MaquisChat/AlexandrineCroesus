# Stage 0 — Foundations: implementation plan

> **For whoever builds this, human or AI, in any tool.** Work through the tasks in order, one at a time. Steps use checkbox (`- [ ]`) syntax; tick each as you finish it, and tick the matching box in `docs/plan.md` when a task is done. Read `AGENTS.md` first.

**Goal:** Give the repository a locked workspace, one set of `just` entry points, build-machine scripts, guards that are proved to fail, an invented-data generator, checks on every push, and an empty Croesus window that opens on the owner's Mac.
**Architecture:** A Cargo workspace holds `croesus-core` (so far it knows only its version and the commit it was built from), `croesus-cli`, `croesus-fixturegen` and the bare Tauri shell `croesus-app`; `ui/` is a one-page React bundle that the shell shows under a strict content policy with no commands. Shell scripts under `scripts/` enforce the repository's rules and are themselves tested against planted violations in a throwaway repository. Three workflows run it: Linux on every push, a Mac build started by hand, and a hand-started check that the container description works.
**Tech Stack:** Rust 1.97.0 (rustfmt, clippy); Node 22 / pnpm 10.28.0; `just` 1.21 or newer, using only 1.21 features; `tauri` =2.13.0 / `tauri-build` =2.8.0; `@tauri-apps/cli` 2.13.0; `sha2` =0.11.1; `cargo-deny` 0.22.0 / `cargo-audit` 0.23.0; `react`, `react-dom` 19.3.1; `vite` 8.4.0 / `@vitejs/plugin-react` 6.3.0; `typescript` 7.0.2; `vitest` 5.1.2 / `jsdom` 27.4.0 / `@testing-library/react` 16.3.3. Not in section 4, each with its version chosen under the 14-day rule, with a decision note: `@types/react` 19.3.3 and `@types/react-dom` 19.3.0 (type definitions the TypeScript check needs); GitHub's `actions/checkout` v7.0.1, `actions/setup-node` v7.1.0 and `actions/upload-artifact` v7.0.2 (workflow steps, pinned by full revision); the npm package `@devcontainers/cli` (opens the container in task 0.7; on 2026-12-11 the newest version old enough was 0.91.0).
**Spec:** `docs/design.md` sections 9.8, 9.9, 10, 13, the parts of 14 about checks, and check 3 in section 15; `docs/plan.md` section 7, stage 0.

**What was tried while writing this plan.** On 2026-12-11, on Ubuntu 24.04, the whole stage was built once in a throwaway folder outside the repository: workspace, both binaries, the interface, the shell (built, started on a virtual display, page seen), the guards with their self-test, `cargo deny`, `cargo audit` and the generator. After a review the guards were rebuilt the same day in a second throwaway copy: the self-test in this plan (70 cases) passes, every case added after the review was seen to fail when its rule was taken out of the guard, and `just ci` passes in the state the repository has just before task 0.4. With the app's 400 crates in the lock the 14-day guard cannot pass before 2026-12-16T16:29:14Z, so that last state was checked with the guard's cutoff set by hand to that moment: the lock was pinned back as task 0.4 describes, the app built on it and the smoke run passed. Texts marked "ran" come from those copies. Nothing was run on a Mac, in a container, or on GitHub; those parts say "unconfirmed" and tasks 0.7 and 0.8 confirm them.

## Global Constraints

- Never put real financial data, real exports, real reports or real keys into the repository, a cloud session, a test file, a prompt or a log (design 9.9). The repository is **public**.
- Build and test only against invented data and the services' test modes.
- No telemetry, crash reporting, updater, remote fonts, images or scripts.
- The app opens no network connection until the owner switches on a feature that needs one. Allowed hosts, compiled in: `beta-bridge.simplefin.org`, `api.enablebanking.com`, `www.ecb.europa.eu`. The list is empty until stage 4.
- Only `core::net` may open a connection.
- Error messages and logs carry codes, field names and internal row numbers. They never carry amounts, descriptions, merchants, account numbers or secrets.
- Exact versions are committed. Installs refuse to change them. Package install scripts are off. Build steps are pinned to exact revisions.
- A new version is adopted only after it has been public for 14 days, except a security fix, which is adopted at once with a note.
- Any change to locked versions, the host list, interface permissions, the vault or network modules, or the build workflows needs a dated note in `docs/decisions/`. The automated checks fail without one.
- `just` targets are the only way anything is run.
- The interface must avoid browser-engine-specific features: it is tested in one engine on Linux and runs in another on the Mac.
- The owner is not a programmer. Anything said to them is in plain language.
- Never ask the owner to paste real data into a session. Use the layout-sample tool and the safe diagnostic (design 9.9).
- Do not create a pull request unless the owner asks for one.

Everything else in docs/plan.md section 1 also applies.

## Review Focus

No item in `docs/plan.md` section 6 names this stage. These are the stage's own, most likely first.

1. **The downloaded app does not open on the owner's Mac.** A build for the wrong chip, a bundle macOS calls damaged, or an approval step that is not where the instructions say. Expected: the workflow fails before publishing if the bundle lacks either chip's code, is not signed at all, or does not start; the owner's report is recorded either way and a refusal leads to the two fallbacks, not to a workaround. Pinned by task 0.8, workflow steps `Check the bundle` and `Start it once`, and the owner's answers to the message in step 6.
2. **A version younger than 14 days arrives through a dependency of a dependency.** Only direct dependencies are pinned by hand; a fresh lock on 2026-12-11 held 44 younger crate versions, and an interface lock written with pnpm's own age rule switched off installs without complaint. Expected: `just guards` fails on either lock file and names each version, with the command that pins a crate back; an exception without its decision note does not count; a variable in the environment cannot switch the rule off. Pinned by task 0.1b, cases `age-too-young`, `age-ui-too-young`, `age-exception-without-its-note`, `age-version-missing-from-index`, and by the `guards` recipe there, which removes the test variables.
3. **A real export dropped into the tree with an awkward name.** Upper-case extension, spaces and accents in the name, a phone photo, or a file not yet committed. Expected: the guard fails on each, and in a clone where `just setup` has run the commit itself is refused, so the file never reaches the public repository. Pinned by task 0.5a, cases `real-data-uppercase-extension`, `real-data-accented-name-with-spaces`, `real-data-committed-photo`, `real-data-csv-at-root`, `real-data-hook-refuses-the-commit`.
4. **A sensitive change hidden by the shape of a push.** The lock file changed in the first of several commits; the first push of a new branch, where GitHub gives an all-zero "before" (the usual case when a session starts its own branch); a replaced branch, whose "before" no longer exists; a file moved out of a watched folder; a change not yet committed. Expected: the decision-note guard looks at everything since the branch left the default branch and still fails; when it cannot tell where to start it fails instead of looking at less. Pinned by task 0.5b, cases `decision-earlier-commit-of-a-push`, `decision-new-branch-earlier-commit`, `decision-unknown-base-earlier-commit`, `decision-unknown-base-and-no-default-branch`, `decision-file-moved-out-of-vault`, `decision-uncommitted-lock-change`.
5. **A networking library that exists only in the Mac build.** The lock file lists crates for every platform, so checking it either misses or over-reports. Expected: a banned crate reached only on a Mac target fails; one reached only on Windows passes. Pinned by task 0.5c, cases `net-banned-crate-for-the-mac-only`, `net-banned-crate-for-windows-only-is-ignored`.

## File Structure

| File | Responsibility |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Workspace members, shared package fields, pinned dependency versions, lints; the lock |
| `rust-toolchain.toml`, `.gitignore` | Rust 1.97.0 with rustfmt and clippy; build-output folders kept out of git |
| `justfile` | Every entry point. Grows task by task; each task says which target it adds |
| `crates/core/Cargo.toml`, `crates/core/build.rs`, `crates/core/src/lib.rs` | `croesus-core`: `version`, `BuildInfo`, `build_info`; the build commit |
| `crates/cli/Cargo.toml`, `crates/cli/src/main.rs`, `crates/cli/tests/version.rs` | Binary `croesus`: `--version` |
| `scripts/test-guards.sh` | Proves each guard on a throwaway repository with one planted violation at a time |
| `scripts/check-lock-age.sh`, `docs/decisions/young-versions.txt` | The 14-day rule on `Cargo.lock` and `ui/pnpm-lock.yaml`; its list of noted exceptions |
| `scripts/check-pins.sh` | Every dependency pinned to one exact version; the interface's install settings not loosened |
| `scripts/setup-linux.sh`, `scripts/setup-mac.sh` | Prepare a build machine (the Mac one unrun until task 0.8) |
| `.devcontainer/devcontainer.json`, `.devcontainer/README.md` | The Linux build machine as a container (written in 0.2, opened and pinned in 0.7) |
| `ui/package.json`, `ui/pnpm-lock.yaml`, `ui/.npmrc` | Interface dependencies at exact versions; install scripts off; 14-day rule |
| `ui/vite.config.ts`, `ui/tsconfig.json`, `ui/index.html` | Build, test and type-check settings; the page |
| `ui/src/main.tsx`, `ui/src/App.tsx`, `ui/src/App.test.tsx` | The empty-shell page and its component test |
| `scripts/check-ui-bundle.sh` | No outside address in the built bundle beyond five inert strings |
| `crates/app/Cargo.toml`, `crates/app/build.rs`, `crates/app/src/main.rs` | `croesus-app`: the bare window |
| `crates/app/tauri.conf.json`, `crates/app/capabilities/main.json` | Window, content policy, bundle settings; the empty permission list |
| `crates/app/icons/icon.png`, `scripts/make-placeholder-icon.mjs` | Placeholder icon and the script that drew it |
| `scripts/check-no-real-data.sh`, `scripts/hooks/pre-commit` | No bank-file types outside `fixtures/`; `fixtures/` agrees with its manifest; the same check before every commit |
| `scripts/check-decision-note.sh` | Sensitive files change only with a decision note |
| `scripts/check-net-boundary.sh` | No networking library in the shipped crates; socket code only in `crates/core/src/net/` |
| `deny.toml` | Advisories, licence list, banned crates, crate sources |
| `crates/fixturegen/Cargo.toml`, `crates/fixturegen/src/{main,rng,names,accounts,manifest,tree}.rs`, `crates/fixturegen/tests/determinism.rs` | `croesus-fixturegen` |
| `fixtures/README.md`, `fixtures/manifest.json`, `fixtures/names/sample.txt` | Written by the generator, never by hand |
| `.github/workflows/ci.yml`, `.github/workflows/mac-build.yml`, `.github/workflows/devcontainer.yml` | Checks on every push; the Mac build on demand; the container check on demand |
| `docs/decisions/0002-…` to `0009-…` | One note per task that locks versions or touches a sensitive file |
| `docs/plan.md`, `README.md`, `docs/progress.md`, `docs/plans/stage-1-vault.md` (modify) | Boxes, the `just lock-report` and `just smoke-app` rows, section 4 statuses; status line; progress entries; what stage 1 may assume |
| `AGENTS.md`, `docs/decisions/README.md` (modify) | One sentence naming the guards; the section "Young versions" and one more watched file |

**Used by every task.**
- **Order.** The tasks below are written in the order to do them: 0.1a, 0.1b, 0.2, 0.3, 0.5a, 0.5b, 0.6, 0.5d, 0.7, then 0.4, 0.5c, 0.8, 0.9. This is not the roadmap's numeric order: task 0.4 has to wait for a date (next point) and nothing placed before it needs the app, so the guards, the generator and the checks on every push are in place first (D20).
- **The one date gate.** Task 0.4 puts about 400 crates into `Cargo.lock`, and one of them cannot pass the 14-day guard before **2026-12-16T16:29:14Z** (the task says which). Do not begin 0.4 before then: nothing of it can be committed while `just guards` fails. If you reach 0.4 early, stop there: append a progress entry that names the date, commit, push. Everything before 0.4 can be finished and pushed without waiting.
- **Running things.** Steps use `just` targets or plain `cargo`, `pnpm` and `git` commands. Three things cannot go through `just`: `bash scripts/setup-linux.sh` and `bash scripts/setup-mac.sh` (they install `just`), and `gh api` calls that read or start workflow runs.
- **Formatting.** Code blocks here are written compactly. Run `just fmt` before `just lint`.
- **Before each commit** run `just ci` (from task 0.1a on; it grows as targets are added). Commit messages are short and plain and name no tool. Push after each task.
- **Decision notes** use the format in `docs/decisions/README.md` and are numbered in the order they are created. Numbers below assume `0002` is the next free number; if it is not, shift them all. `docs/decisions/` must never hold anything about the owner. From task 0.5b on, a task that changes a watched file (a lock file, `ui/.npmrc`, `rust-toolchain.toml`, `deny.toml`, a workflow, the app's settings) creates or extends its note **before** the first `just guards`: the title, the date and one line are enough, and the commit step finishes it. Until then `check-decision-note.sh` fails, as it should.
- **Test variables.** `CROESUS_AGE_CUTOFF`, `CROESUS_INDEX_DIR` and `CROESUS_NPM_DIR` exist so that `scripts/test-guards.sh` can feed the age guard invented packages. `just guards` removes them before the real run and the guard announces them when set. Never set one to get a pass (`AGENTS.md`, rule 7).
- **Hosts.** Nothing here fetches from anywhere except package registries (crates.io, the npm registry, Ubuntu's package archive), github.com and, on GitHub's own machines in task 0.7, the two container registries named there.

---

### Task 0.1a: Workspace, core, command-line tool and entry points
**Files:**
- Create: `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.gitignore`, `justfile`, `crates/core/Cargo.toml`, `crates/core/build.rs`, `crates/core/src/lib.rs`, `crates/cli/Cargo.toml`, `crates/cli/src/main.rs`, `docs/decisions/0002-workspace-and-first-lock.md`
- Test: `crates/core/src/lib.rs` (unit tests), `crates/cli/tests/version.rs`

**Interfaces:**
- Consumes: nothing.
- Produces: in `croesus_core`: `pub fn version() -> &'static str`; `pub struct BuildInfo { pub version: &'static str, pub commit: &'static str }`; `pub fn build_info() -> BuildInfo`. Binary `croesus`: `croesus --version` prints `croesus <version> (<commit>)` and a newline, exit 0; any other arguments print `usage: croesus --version` to standard error, exit 2. Build-time environment variable `CROESUS_COMMIT`. `just` targets `setup`, `test`, `lint`, `fmt`, `build`, `dev`, `e2e`, `ci` (this task adds them).

- [x] **Step 1: Write the failing test.** The tests need manifests to compile against, so create those first.
```toml
# Cargo.toml
[workspace]
resolver = "3"
members = ["crates/core", "crates/cli"]
default-members = ["crates/core", "crates/cli"]

[workspace.package]
version = "0.0.0"
edition = "2024"
rust-version = "1.97"
publish = false

[workspace.dependencies]
croesus-core = { path = "crates/core" }

[workspace.lints.rust]
unsafe_code = "deny"
```
`rust-toolchain.toml` has one table, `[toolchain]`, with `channel = "1.97.0"`, `components = ["rustfmt", "clippy"]` and `profile = "minimal"`. `crates/core/Cargo.toml` has `[package]` with `name = "croesus-core"`, the four lines `version.workspace = true`, `edition.workspace = true`, `rust-version.workspace = true`, `publish.workspace = true`, and `build = "build.rs"`; then `[lints]` with `workspace = true`. `crates/cli/Cargo.toml` is the same with `name = "croesus-cli"` and no `build` line, plus `[[bin]]` with `name = "croesus"` and `path = "src/main.rs"`, and `[dependencies]` with `croesus-core = { workspace = true }`. `.gitignore` holds four lines: `/target/`, `/ui/node_modules/`, `/ui/dist/`, `/crates/app/gen/`. For now `crates/core/build.rs` and `crates/cli/src/main.rs` each hold `fn main() {}`. No crate has a `license` field. Then the tests:
```rust
// crates/core/src/lib.rs
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_is_the_workspace_version() { assert_eq!(version(), "0.0.0"); }
    #[test]
    fn build_info_carries_the_version_and_a_commit() {
        let info = build_info();
        assert_eq!(info.version, "0.0.0");
        assert!(!info.commit.is_empty());
        assert!(!info.commit.contains(char::is_whitespace));
    }
}
```
```rust
// crates/cli/tests/version.rs
use std::process::{Command, Output};
fn croesus(arg: &str) -> Output { Command::new(env!("CARGO_BIN_EXE_croesus")).arg(arg).output().unwrap() }
#[test]
fn version_flag_prints_version_and_commit() {
    let out = croesus("--version");
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("croesus 0.0.0 ({})\n", croesus_core::build_info().commit));
}
#[test]
fn commit_matches_the_checked_out_revision() {
    if std::env::var_os("CROESUS_COMMIT").is_some() { return; } // the build was told its commit
    let expected = match Command::new("git").args(["rev-parse", "--short=12", "HEAD"]).output() {
        Ok(out) if out.status.success() => String::from_utf8(out.stdout).unwrap().trim().to_string(),
        _ => "unknown".to_string(),
    };
    assert_eq!(croesus_core::build_info().commit, expected);
}
#[test]
fn unknown_argument_exits_2_with_usage_on_stderr() {
    let out = croesus("--frobnicate");
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert_eq!(String::from_utf8(out.stderr).unwrap(), "usage: croesus --version\n");
}
```
The `justfile` (ran under `just` 1.21.0):
```just
# Croesus entry points. These targets are the only way anything is run.
# Written for just 1.21: use no feature newer than that.

set shell := ["bash", "-euo", "pipefail", "-c"]
# List the targets.
default:
    @just --list
# Install locked dependencies. Changes no lock file.
setup:
    cargo fetch --locked
# Rust tests for core, cli and fixturegen; interface unit tests.
test:
    cargo test --locked
# Format check, clippy with warnings as errors, TypeScript type check.
lint:
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
# Format everything.
fmt:
    cargo fmt --all
# Build the interface bundle and the command-line tool.
build:
    cargo build --locked --release --package croesus-cli
# Run the app in development mode against a fresh invented vault.
dev:
    @echo "arrives in stage 3"
# Browser tests against the test server.
e2e:
    @echo "arrives in stage 3"
# What runs on every push.
ci: lint test
```
Last, run `cargo generate-lockfile` once. It writes a `Cargo.lock` that lists only the two workspace crates.
- [x] **Step 2: Run it and see it fail** — `just test`. Expected: it does not compile; `error[E0425]: cannot find function `version` in this scope` (and the same for `build_info`).
- [x] **Step 3: Implement `version`, `BuildInfo` and `build_info` in `crates/core/src/lib.rs`, the build script in `crates/core/build.rs`, and the flag in `crates/cli/src/main.rs`.** `version` returns `env!("CARGO_PKG_VERSION")`; `build_info` reads `env!("CROESUS_BUILD_COMMIT")`, which the build script sets. `main` matches `std::env::args().skip(1)` by hand and returns `std::process::ExitCode`; no argument-parsing library yet. The tests do not fix when the build script reruns, so follow these rules exactly:
  1. Print `cargo:rerun-if-env-changed=CROESUS_COMMIT`.
  2. Run `git rev-parse --absolute-git-dir`. If it succeeds with output `<dir>`, print `cargo:rerun-if-changed=<dir>/HEAD` and `cargo:rerun-if-changed=<dir>/logs/HEAD` (the second file changes on every commit; the first only when the branch changes).
  3. The commit is `CROESUS_COMMIT` if it is set and not blank; otherwise the trimmed output of `git rev-parse --short=12 HEAD` if that succeeds and is not empty; otherwise `unknown`.
  4. Print `cargo:rustc-env=CROESUS_BUILD_COMMIT=<commit>`.
- [x] **Step 4: Run it and see it pass** — `just test` (5 tests pass), `just lint`, `just setup`, `just build`, `just dev` (prints `arrives in stage 3`). Then `cargo run --locked --quiet --package croesus-cli -- --version` prints `croesus 0.0.0 (` + 12 hex digits + `)`, and `CROESUS_COMMIT=abc123 cargo run --locked --quiet --package croesus-cli -- --version` prints `croesus 0.0.0 (abc123)`. (Ran: after a new commit the printed commit changes without a clean build; in a copy of the tree with no `.git` it prints `unknown`.)
- [x] **Step 5: Commit.** Write `docs/decisions/0002-workspace-and-first-lock.md` from decisions D1 to D3 at the end of this plan; it states that the first `Cargo.lock` holds no registry package. Then `git add Cargo.toml Cargo.lock rust-toolchain.toml .gitignore justfile crates/core crates/cli docs/decisions/0002-workspace-and-first-lock.md` and `git commit -m "Add workspace, build commit, croesus --version and just targets"`.

### Task 0.1b: The 14-day rule as a guard, and the guard self-test

> **Done. The committed script is the reference.** The guards were hardened after the stage 0 review (note 0006, last section); where this text and `scripts/check-lock-age.sh` disagree, the script is right. The `just guards` cases are its specification.

The roadmap gives the rule no mechanism (see Problems, 1). It has to exist before task 0.3 and 0.4 write the first real lock files, so it is built here.

**Files:**
- Create: `scripts/test-guards.sh`, `scripts/check-lock-age.sh`, `docs/decisions/young-versions.txt`, `docs/decisions/0003-fourteen-day-rule.md`
- Modify: `justfile` (adds `guards`; `ci` becomes `lint test guards`), `docs/plan.md` (tick 0.1)

**Interfaces:**
- Consumes: `Cargo.lock`; the crates.io index at `https://index.crates.io/<path>`, one JSON line per version with the fields `vers`, `yanked` and `pubtime`.
- Produces: `scripts/check-lock-age.sh` (no arguments; exit 0 or 1; test hooks `CROESUS_AGE_CUTOFF` and `CROESUS_INDEX_DIR`). `scripts/test-guards.sh` with the helpers `fresh_repo`, `git_q`, `expect_pass NAME SCRIPT [ARGS]`, `expect_fail NAME SCRIPT [ARGS]`, which later tasks extend. `docs/decisions/young-versions.txt`: lines of `<cargo|npm> <package> <version> <NNNN>`. Target `just guards`.

- [x] **Step 1: Write the failing test** — `scripts/test-guards.sh` (ran). Later tasks add their cases above the last two lines.
```bash
#!/usr/bin/env bash
# Proves every guard: each must pass on a clean throwaway repository and fail (exit status 1) on one planted violation.
set -euo pipefail
export LC_ALL=C
here="$(cd "$(dirname "$0")" && pwd)"
RUSTUP_TOOLCHAIN="$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$here/../rust-toolchain.toml")"; export RUSTUP_TOOLCHAIN
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
repo="$work/repo"
failures=0
git_q() { git -C "$repo" -c user.name=guard-test -c user.email=guard-test@example.invalid "$@" >/dev/null; }
fresh_repo() {  # three empty crates, a built page, one fixture with its manifest, two commits
  rm -rf "$repo"; mkdir -p "$repo"; git -C "$repo" init -q
  mkdir -p "$repo/docs/decisions" "$repo/ui/dist" "$repo/fixtures/names"
  for c in core cli app; do
    mkdir -p "$repo/crates/$c/src"
    printf '[package]\nname = "croesus-%s"\nversion = "0.0.0"\nedition = "2024"\n' "$c" > "$repo/crates/$c/Cargo.toml"
    echo 'pub fn nothing() {}' > "$repo/crates/$c/src/lib.rs"
  done
  printf '[workspace]\nresolver = "3"\nmembers = ["crates/core", "crates/cli", "crates/app"]\n' > "$repo/Cargo.toml"
  (cd "$repo" && cargo generate-lockfile --offline -q)
  echo '<!doctype html><title>Croesus</title><svg xmlns="http://www.w3.org/2000/svg"></svg>' > "$repo/ui/dist/index.html"
  printf 'ui/dist/\ntarget/\n' > "$repo/.gitignore"
  printf 'invented\n' > "$repo/fixtures/names/sample.txt"
  sum="$(sha256sum "$repo/fixtures/names/sample.txt" | cut -d' ' -f1)"
  printf '{\n  "version": 1,\n  "files": [\n    {"path": "names/sample.txt", "sha256": "%s", "source": "generator"}\n  ]\n}\n' "$sum" > "$repo/fixtures/manifest.json"
  echo '# Decisions' > "$repo/docs/decisions/README.md"
  git_q add -A; git_q commit -qm base
  echo second > "$repo/NOTES.md"; git_q add -A; git_q commit -qm second
}
run_guard() { ( cd "$repo" && CARGO_NET_OFFLINE=true bash "$here/$1" "${@:2}" ) >"$work/out" 2>&1; }
expect_pass() { local name="$1"; shift; if run_guard "$@"; then echo "ok   $name"; else echo "FAIL $name (guard failed, expected it to pass)"; sed 's/^/     /' "$work/out"; failures=$((failures+1)); fi; }
expect_fail() { local name="$1" status=0; shift; run_guard "$@" || status=$?; if [ "$status" -eq 1 ]; then echo "ok   $name"; else echo "FAIL $name (exit status $status, expected 1)"; sed 's/^/     /' "$work/out"; failures=$((failures+1)); fi; }
# --- check-lock-age.sh: an invented crate "madeup", 1.0.0 old enough and 1.0.1 too young for the cutoff
lock_with() { printf '\n[[package]]\nname = "madeup"\nversion = "%s"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "00"\n' "$1" >> "$repo/Cargo.lock"; }
index="$work/index"; mkdir -p "$index/ma/de"
printf '{"name":"madeup","vers":"1.0.0","deps":[],"cksum":"00","features":{},"yanked":false,"pubtime":"2026-01-01T00:00:00Z"}\n{"name":"madeup","vers":"1.0.1","deps":[],"cksum":"00","features":{},"yanked":false,"pubtime":"2026-06-10T00:00:00Z"}\n' > "$index/ma/de/madeup"
export CROESUS_INDEX_DIR="$index" CROESUS_AGE_CUTOFF="2026-06-01T00:00:00Z"
fresh_repo; expect_pass age-no-registry-packages check-lock-age.sh
fresh_repo; lock_with 1.0.0; expect_pass age-old-enough check-lock-age.sh
fresh_repo; lock_with 1.0.1; expect_fail age-too-young check-lock-age.sh
fresh_repo; lock_with 1.0.1; echo 'cargo madeup 1.0.1 0002' > "$repo/docs/decisions/young-versions.txt"; echo why > "$repo/docs/decisions/0002-young.md"; expect_pass age-too-young-but-excepted check-lock-age.sh
fresh_repo; lock_with 1.0.1; echo 'cargo madeup 1.0.1 0007' > "$repo/docs/decisions/young-versions.txt"; expect_fail age-exception-without-its-note check-lock-age.sh
fresh_repo; lock_with 9.9.9; expect_fail age-version-missing-from-index check-lock-age.sh
unset CROESUS_INDEX_DIR CROESUS_AGE_CUTOFF

if [ "$failures" -ne 0 ]; then echo "test-guards: $failures case(s) failed" >&2; exit 1; fi
echo "test-guards: every guard passes on a clean tree and fails on its planted violation"
```
Add to the `justfile`, and change the last line to `ci: lint test guards`:
```just
# Prove the guards, then run every scripts/check-*.sh on this tree.
guards:
    #!/usr/bin/env bash
    set -uo pipefail
    bash scripts/test-guards.sh || exit 1
    failed=0
    for guard in scripts/check-*.sh; do
        echo "== $guard"
        bash "$guard" || failed=1
    done
    exit "$failed"
```
- [x] **Step 2: Run it and see it fail** — `just guards`. Expected: six `FAIL age-…` lines (the script does not exist, so the status is 127) and `test-guards: 6 case(s) failed`.
- [x] **Step 3: Implement `scripts/check-lock-age.sh`** (no arguments; `set -euo pipefail`; `LC_ALL=C`; every message on standard error and starting `check-lock-age: `).
  1. No `Cargo.lock` in the current folder: `check-lock-age: no Cargo.lock here`, exit 1.
  2. The cutoff is `$CROESUS_AGE_CUTOFF` if set, otherwise `date -u -d '14 days ago' +%Y-%m-%dT%H:%M:%SZ`.
  3. From `Cargo.lock` take the name and version of every `[[package]]` whose `source` line is exactly `registry+https://github.com/rust-lang/crates.io-index`. If there is none, exit 0.
  4. A crate's index file: with `n` the name in lower case, the path is `1/n` for a one-letter name, `2/n` for two, `3/<first letter>/n` for three, otherwise `<letters 1–2>/<letters 3–4>/n`. Read it from `$CROESUS_INDEX_DIR/<path>` when that variable is set. Otherwise download every needed file in one call, `curl --fail --silent --show-error --create-dirs --parallel --parallel-max 16 --config <list>`, from `https://index.crates.io/<path>` into a temporary folder that is removed on exit.
  5. Skip a locked version when `docs/decisions/young-versions.txt` has a line `cargo NAME VERSION NNNN` (`npm` for the interface's lock) whose `NNNN` matches an existing file `docs/decisions/NNNN-*.md`.
  6. Otherwise find the index line containing `"vers":"<version>"` and read its `"pubtime":"…"` value. None found: `check-lock-age: no publication time found for NAME VERSION`, and fail.
  7. If the publication time sorts after the cutoff (plain string comparison; both are UTC in the same form): `check-lock-age: NAME VERSION was published PUBTIME, after the cutoff CUTOFF`, and fail. Under it print one of `  try: cargo update -p NAME@VERSION --precise OLDER` (followed, when there are more, by `  if cargo refuses, in turn: …` with up to five more) or `  no older version qualifies`. The suggestions are the versions in the index file that are not yanked, have no `-` in them and were published at or before the cutoff, highest first by `sort -V`; they are not limited to one series, so cargo may refuse some. (Corrected after the stage 0 review to match the committed script, which is the reference.)
  8. Exit 1 if anything failed, otherwise 0.
  9. `docs/decisions/young-versions.txt` starts with two comment lines: `# Versions taken before they were 14 days old because they fix a security problem.` and `# One per line: <cargo|npm> <package> <version> <number of the decision note that explains it>`.
- [x] **Step 4: Run it and see it pass** — `just guards`: six `ok   age-…` lines, the closing `test-guards:` line, `== scripts/check-lock-age.sh`, exit 0. (Ran: on a lock with 405 registry packages the real check takes about nine seconds.)
- [x] **Step 5: Commit.** Write `docs/decisions/0003-fourteen-day-rule.md` from decision D4. Tick 0.1 in `docs/plan.md`. Then `git add scripts/test-guards.sh scripts/check-lock-age.sh justfile docs/decisions/young-versions.txt docs/decisions/0003-fourteen-day-rule.md docs/plan.md` and `git commit -m "Add the 14-day guard on locked crate versions and the guard self-test"`.

### Task 0.2: Build-machine scripts
**Files:**
- Create: `scripts/setup-linux.sh`, `scripts/setup-mac.sh`, `.devcontainer/devcontainer.json`, `.devcontainer/README.md`
- Modify: `docs/decisions/0002-workspace-and-first-lock.md` (one dated line), `docs/plan.md` (tick 0.2)

**Interfaces:**
- Consumes: `rust-toolchain.toml` (rustup installs the pinned toolchain from it the first time `cargo` runs in the repository).
- Produces: `bash scripts/setup-linux.sh` (Ubuntu 24.04; expects rustup, Node 22 and pnpm; installs the system packages, `cargo-deny` 0.22.0 and `cargo-audit` 0.23.0); `bash scripts/setup-mac.sh` (expects Apple's command-line developer tools, rustup, Node 22 and Homebrew).

- [x] **Step 1: Write the check.** No automated test fits a machine-setup script. The check is the roadmap's: run it twice in a row on Ubuntu 24.04, then ask the tools for their versions.
- [x] **Step 2: Run it and see it fail** — `bash scripts/setup-linux.sh`. Expected: `bash: scripts/setup-linux.sh: No such file or directory`.
- [x] **Step 3: Write `scripts/setup-linux.sh` with exactly this text.** Each command was run on Ubuntu 24.04 on 2026-12-11. The script as one piece was run only with `apt-get` replaced by a stand-in (first run installs both tools, second run reports them present, a missing `rustup` stops it with the message). Your two runs in step 4 are its first real ones.
```bash
#!/usr/bin/env bash
# Prepares an Ubuntu 24.04 machine to build and test Croesus.
# Every command in this file was run on Ubuntu 24.04 on 2026-12-11 and worked.
# Add nothing here that has not been run and seen to work. Safe to run twice.
# It does not install Rust, Node or pnpm: it stops with a message if one is missing.
set -euo pipefail
need() { command -v "$1" >/dev/null 2>&1 || { echo "setup-linux: $1 is missing. $2" >&2; exit 1; }; }
need rustup "Install Rust with rustup, then run this again."
need node "Install Node 22, then run this again."
need pnpm "Install pnpm 10.28.0 (npm install --global pnpm@10.28.0), then run this again."
case "$(node --version)" in v22.*) ;; *) echo "setup-linux: Node 22 is needed; this machine has $(node --version)." >&2; exit 1 ;; esac
if [ "$(id -u)" -eq 0 ]; then SUDO=""; else SUDO="sudo"; fi
$SUDO apt-get update
$SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev \
  libssl-dev pkg-config build-essential xvfb webkit2gtk-driver tesseract-ocr tesseract-ocr-fra \
  file curl just
install_tool() {  # name, version, address, SHA-256, path of the program inside the archive
  local name="$1" version="$2" url="$3" sha="$4" inside="$5" tmp
  if [ -x "/usr/local/bin/$name" ] && "/usr/local/bin/$name" --version 2>/dev/null | grep -q " $version\$"; then
    echo "setup-linux: $name $version is already installed"
    return
  fi
  tmp="$(mktemp -d)"
  curl --fail --silent --show-error --location --output "$tmp/archive" "$url"
  echo "$sha  $tmp/archive" | sha256sum --check --quiet
  tar -xzf "$tmp/archive" -C "$tmp"
  $SUDO install -m 0755 "$tmp/$inside" "/usr/local/bin/$name"
  rm -rf "$tmp"
  echo "setup-linux: installed $name $version"
}
install_tool cargo-deny 0.22.0 \
  "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.0/cargo-deny-0.22.0-x86_64-unknown-linux-musl.tar.gz" \
  98c56e6a408bfa5c3c60744b6015aaa6aa08f743fdeb88386d06fca035bb1786 \
  cargo-deny-0.22.0-x86_64-unknown-linux-musl/cargo-deny
install_tool cargo-audit 0.23.0 \
  "https://github.com/rustsec/rustsec/releases/download/cargo-audit%2Fv0.23.0/cargo-audit-x86_64-unknown-linux-musl-v0.23.0.tgz" \
  4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811 \
  cargo-audit-x86_64-unknown-linux-musl-v0.23.0/cargo-audit
echo "setup-linux: done"
```
- [x] **Step 4: Run it and see it pass** — `bash scripts/setup-linux.sh` twice. The second run prints `setup-linux: cargo-deny 0.22.0 is already installed`, `setup-linux: cargo-audit 0.23.0 is already installed` and `setup-linux: done`. Then `cargo deny --version` prints `cargo-deny 0.22.0`, `cargo audit --version` prints `cargo-audit-audit 0.23.0` (that doubled name is what 0.23.0 prints), and `just --version` prints 1.21.0 or newer. If a line of the script fails on your machine, correct the script and its date comment in this commit and say what changed in the progress log.
- [x] **Step 5: Write `scripts/setup-mac.sh` with this text.** It has not been run on any Mac; the header says so and stays until task 0.8 has run it. (Ran on Linux only: `rustup toolchain install` with no argument installs the toolchain named in `rust-toolchain.toml`, with rustup 1.28.2; `npm install --global pnpm@10.28.0` gives pnpm 10.28.0.)
```bash
#!/usr/bin/env bash
# NOT YET RUN ON A MAC. Written on Linux; docs/plans/stage-0-foundations.md task 0.8 runs it for the
# first time on GitHub's Mac build machine and corrects it. Remove this notice only after it has run cleanly.
# Prepares a Mac to build Croesus. Expects Apple's command-line developer tools, rustup, Node 22 and Homebrew.
set -euo pipefail
[ "$(uname -s)" = "Darwin" ] || { echo "setup-mac: this script is for macOS." >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "setup-mac: Apple's command-line developer tools are missing. Run: xcode-select --install" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "setup-mac: $1 is missing. $2" >&2; exit 1; }; }
need rustup "Install Rust with rustup, then run this again."
need node "Install Node 22, then run this again."
case "$(node --version)" in v22.*) ;; *) echo "setup-mac: Node 22 is needed; this machine has $(node --version)." >&2; exit 1 ;; esac
if [ "$(pnpm --version 2>/dev/null || true)" != "10.28.0" ]; then npm install --global pnpm@10.28.0; fi
command -v just >/dev/null 2>&1 || brew install just
rustup toolchain install
rustup target add aarch64-apple-darwin x86_64-apple-darwin
echo "setup-mac: done"
```
- [x] **Step 6: Write `.devcontainer/devcontainer.json` and `.devcontainer/README.md`.** The machine this plan was written on has no container runtime, so this file is unconfirmed. The README says, in plain words: not yet opened in a container; opening it pulls the base image from Microsoft's container registry and two features from GitHub's; the image and features are named by tag, and whoever first opens it replaces each tag with its digest, runs `just ci` inside, and records the result in a decision note and the progress log. The option names were read in the features' source on github.com on 2026-12-11 (`rust` 1.6.1, `node` 2.1.2). If you have a container runtime, open the folder in the container and run `just ci` there before committing.
```json
{
  "name": "Croesus build machine (Ubuntu 24.04)",
  "image": "mcr.microsoft.com/devcontainers/base:ubuntu-24.04",
  "features": {
    "ghcr.io/devcontainers/features/rust:1": { "version": "1.97.0", "profile": "minimal", "components": "rustfmt,clippy" },
    "ghcr.io/devcontainers/features/node:2": { "version": "22", "pnpmVersion": "10.28.0" }
  },
  "postCreateCommand": "bash scripts/setup-linux.sh && just setup"
}
```
- [x] **Step 7: Commit.** Add decision D18 to note 0002 as a dated line. Tick 0.2 in `docs/plan.md`. Then `git add scripts/setup-linux.sh scripts/setup-mac.sh .devcontainer docs/decisions docs/plan.md` and `git commit -m "Add build-machine scripts and the container description"`.

### Task 0.3: Interface skeleton and the bundle check
**Files:**
- Create: `ui/package.json`, `ui/pnpm-lock.yaml`, `ui/.npmrc`, `ui/vite.config.ts`, `ui/tsconfig.json`, `ui/index.html`, `ui/src/main.tsx`, `ui/src/App.tsx`, `scripts/check-ui-bundle.sh`, `docs/decisions/0004-interface-lock.md`
- Modify: `justfile`, `scripts/test-guards.sh`, `docs/plan.md` (tick 0.3)
- Test: `ui/src/App.test.tsx`

**Interfaces:**
- Consumes: `just guards` and the harness helpers (0.1b).
- Produces: `export function App()` in `ui/src/App.tsx`; package scripts `build`, `test`, `typecheck`; the bundle in `ui/dist/`; `scripts/check-ui-bundle.sh` (no arguments; exit 0 or 1); private target `ui-build`.

- [x] **Step 1: Write the failing test.** Settings first (all ran). `ui/package.json`:
```json
{
  "name": "croesus-ui",
  "private": true,
  "version": "0.0.0",
  "type": "module",
  "packageManager": "pnpm@10.28.0",
  "scripts": { "build": "tsc --noEmit && vite build", "test": "vitest run", "typecheck": "tsc --noEmit" },
  "dependencies": { "react": "19.3.1", "react-dom": "19.3.1" },
  "devDependencies": {
    "@testing-library/react": "16.3.3", "@types/react": "19.3.3", "@types/react-dom": "19.3.0", "@vitejs/plugin-react": "6.3.0",
    "jsdom": "27.4.0", "typescript": "7.0.2", "vite": "8.4.0", "vitest": "5.1.2"
  }
}
```
`ui/.npmrc` holds two lines, `ignore-scripts=true` and `minimum-release-age=20160` (14 days in minutes; pnpm then refuses any version younger than that, direct or not). Then `ui/vite.config.ts` and `ui/tsconfig.json`:
```ts
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";
export default defineConfig({
  plugins: [react()],
  build: { outDir: "dist" },
  test: { environment: "jsdom", globals: true },
});
```
```json
{
  "compilerOptions": {
    "target": "ES2022", "module": "ESNext", "moduleResolution": "bundler", "jsx": "react-jsx",
    "strict": true, "noEmit": true, "skipLibCheck": true, "types": ["vitest/globals"]
  },
  "include": ["src", "vite.config.ts"]
}
```
`ui/index.html` is `<!doctype html>`, `<html lang="en">`, a head with `<meta charset="utf-8" />` and `<title>Croesus</title>`, and a body with `<div id="root"></div>` and `<script type="module" src="/src/main.tsx"></script>`: no inline script, no inline style. `ui/src/main.tsx` imports `createRoot` from `react-dom/client` and `App` from `./App` and renders `<App />` into `#root`. The test:
```tsx
// ui/src/App.test.tsx
import { render, screen } from "@testing-library/react";
import { App } from "./App";
test("shows the app name and the empty-shell line", () => {
  render(<App />);
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Croesus");
  expect(screen.getByText("Empty shell.").tagName).toBe("P");
});
```
Run `pnpm --dir ui install` once; it writes `ui/pnpm-lock.yaml`. In the `justfile`: add `pnpm --dir ui install --frozen-lockfile` to `setup`, `pnpm --dir ui run test` to `test`, `pnpm --dir ui run typecheck` to `lint`; change the headers to `build: ui-build` and `guards: ui-build`; and add at the end a recipe `ui-build:` under the attribute line `[private]`, whose one command is `pnpm --dir ui run build`. Add to `scripts/test-guards.sh`:
```bash
# --- check-ui-bundle.sh
fresh_repo; expect_pass bundle-inert-strings-only check-ui-bundle.sh
fresh_repo; echo 'fetch("https://telemetry.example.invalid/v1")' > "$repo/ui/dist/app.js"; expect_fail bundle-outside-address check-ui-bundle.sh
fresh_repo; rm -rf "$repo/ui/dist"; expect_fail bundle-not-built check-ui-bundle.sh
```
- [x] **Step 2: Run it and see it fail** — `just test`: the Rust tests pass, then vitest stops with `Failed to resolve import "./App" from "src/App.test.tsx"`.
- [x] **Step 3: Implement `export function App()` in `ui/src/App.tsx` and `scripts/check-ui-bundle.sh`.** `App` returns a `<main>` holding `<h1>Croesus</h1>` and `<p>Empty shell.</p>`. The script (`set -euo pipefail`, `LC_ALL=C`):
  1. `ui/dist/index.html` missing: `check-ui-bundle: ui/dist/index.html is missing; build the interface first`, exit 1.
  2. Collect `grep -rhoaE "(https?|wss?|ftp)://[A-Za-z0-9._~:/?#@!\$&'()*+,;=%-]*" ui/dist | sort -u`.
  3. Every string found must be exactly one of `http://www.w3.org/1998/Math/MathML`, `http://www.w3.org/1999/xlink`, `http://www.w3.org/2000/svg`, `http://www.w3.org/XML/1998/namespace`, `https://react.dev/errors/`. Otherwise print `check-ui-bundle: outside addresses in ui/dist:` and the others, two spaces in, on standard error; exit 1.
- [x] **Step 4: Run it and see it pass** — `just test` (one component test), `just build` (writes `ui/dist/`), `just lint`, `just guards` (three `ok   bundle-…` lines; `== scripts/check-ui-bundle.sh` passes), `just setup` (the frozen install changes nothing). `pnpm --dir ui config get ignore-scripts` prints `true`. (Ran on 2026-12-11: the bundle held exactly the five strings.)
- [x] **Step 5: Commit.** Write `docs/decisions/0004-interface-lock.md`: each direct package with its version and publication date as the npm registry shows it that day, the two `.npmrc` settings and why, and decision D5. Tick 0.3. Then `git add ui/package.json ui/pnpm-lock.yaml ui/.npmrc ui/vite.config.ts ui/tsconfig.json ui/index.html ui/src scripts/check-ui-bundle.sh scripts/test-guards.sh justfile docs/decisions/0004-interface-lock.md docs/plan.md` and `git commit -m "Add the interface skeleton and the bundle check"`.

### Task 0.5a: Guard against real data

> **Done. The committed script is the reference.** The guards were hardened after the stage 0 review (note 0006, last section); where this text and `scripts/check-no-real-data.sh` disagree, the script is right. The `just guards` cases are its specification.

**Files:**
- Create: `scripts/check-no-real-data.sh`
- Modify: `scripts/test-guards.sh`

**Interfaces:**
- Consumes: the harness helpers (0.1b).
- Produces: `scripts/check-no-real-data.sh` (no arguments; exit 0 or 1). It fixes the form of `fixtures/manifest.json` that task 0.6 must write: the files are listed one per line, in path order, each line four spaces in.
```json
{
  "version": 1,
  "files": [
    {"path": "README.md", "sha256": "<64 lower-case hex digits>", "source": "generator"},
    {"path": "names/sample.txt", "sha256": "<64 lower-case hex digits>", "source": "generator"}
  ]
}
```
- [x] **Step 1: Write the failing test** — add to `scripts/test-guards.sh` (ran):
```bash
# --- check-no-real-data.sh
fresh_repo; expect_pass real-data-clean-tree check-no-real-data.sh
fresh_repo; echo x > "$repo/statement.csv"; expect_fail real-data-csv-at-root check-no-real-data.sh
fresh_repo; echo x > "$repo/docs/EXPORT.CSV"; expect_fail real-data-uppercase-extension check-no-real-data.sh
fresh_repo; echo x > "$repo/Relevé de compte.pdf"; expect_fail real-data-accented-name-with-spaces check-no-real-data.sh
fresh_repo; echo x > "$repo/IMG_0412.HEIC"; git_q add -A; git_q commit -qm photo; expect_fail real-data-committed-photo check-no-real-data.sh
fresh_repo; mkdir -p "$repo/docs/notes"; echo x > "$repo/docs/notes/shot.png"; expect_fail real-data-png-outside-allowed-folders check-no-real-data.sh
fresh_repo; mkdir -p "$repo/crates/app/icons" "$repo/docs/screens"; echo x > "$repo/crates/app/icons/icon.png"; echo x > "$repo/docs/screens/overview.png"; expect_pass real-data-png-in-allowed-folders check-no-real-data.sh
fresh_repo; echo x > "$repo/fixtures/names/extra.csv"; expect_fail real-data-fixture-not-in-manifest check-no-real-data.sh
fresh_repo; echo changed >> "$repo/fixtures/names/sample.txt"; expect_fail real-data-fixture-checksum-differs check-no-real-data.sh
fresh_repo; rm "$repo/fixtures/names/sample.txt"; git_q add -A; git_q commit -qm gone; expect_fail real-data-manifest-entry-without-file check-no-real-data.sh
fresh_repo; rm "$repo/fixtures/manifest.json"; expect_fail real-data-fixtures-without-manifest check-no-real-data.sh
```
- [x] **Step 2: Run it and see it fail** — `just guards`. Expected: eleven `FAIL real-data-…` lines and `test-guards: 11 case(s) failed`.
- [x] **Step 3: Implement `scripts/check-no-real-data.sh`** (`set -euo pipefail`, `LC_ALL=C`; every message on standard error and starting `check-no-real-data: `).
  1. Look at every path from `git ls-files -z --cached --others --exclude-standard`, read NUL-separated: tracked files, and untracked files that are not ignored.
  2. Skip paths under `fixtures/`. Take the text after the last `.` of the file name, lower-cased with `tr '[:upper:]' '[:lower:]'`.
  3. `csv`, `ofx`, `qfx`, `qif`, `pdf`, `eml`, `mbox`, `xls`, `xlsx`, `heic`, `jpg`, `jpeg`: `file type .EXT is not allowed outside fixtures/: PATH`.
  4. `png` anywhere but under `crates/app/icons/` or `docs/screens/`: `pictures are allowed only under crates/app/icons/ and docs/screens/: PATH`.
  5. When `fixtures/` exists and `fixtures/manifest.json` does not: `fixtures/ exists but fixtures/manifest.json does not`.
  6. Otherwise read the manifest's pairs with `sed -n 's/^    {"path": "\([^"]*\)", "sha256": "\([0-9a-f]\{64\}\)", "source": "[^"]*"},\{0,1\}$/\2  \1/p'`. For every file git lists under `fixtures/` except `manifest.json`, the line `<its sha256sum>  <its path below fixtures/>` must be among the pairs: `not in fixtures/manifest.json, or its SHA-256 differs: PATH`. A listed file git knows but that is gone from disk: `tracked but missing: PATH`. Every pair's file must exist: `listed in fixtures/manifest.json but missing: fixtures/PATH`.
  7. Exit 1 if anything was reported, otherwise 0.
- [x] **Step 4: Run it and see it pass** — `just guards`: eleven `ok   real-data-…` lines; `== scripts/check-no-real-data.sh` passes on the repository.
- [x] **Step 5: Commit** — `git add scripts/check-no-real-data.sh scripts/test-guards.sh` and `git commit -m "Add the guard against bank-file types and unlisted fixtures"`.

### Task 0.5b: Guard on locked versions and sensitive files

> **Done. The committed script is the reference.** The guards were hardened after the stage 0 review (note 0006, last section); where this text and `scripts/check-decision-note.sh` disagree, the script is right. The `just guards` cases are its specification.

**Files:**
- Create: `scripts/check-decision-note.sh`
- Modify: `scripts/test-guards.sh`

**Interfaces:**
- Consumes: the harness helpers (0.1b).
- Produces: `scripts/check-decision-note.sh [<base-revision>]` (exit 0 or 1). The base is the argument, else `$CROESUS_BASE`, else `HEAD~1`. Task 0.7 sets `CROESUS_BASE` to the push's "before" revision.

- [x] **Step 1: Write the failing test** — add to `scripts/test-guards.sh` (ran):
```bash
# --- check-decision-note.sh
fresh_repo; echo x > "$repo/notes.md"; git_q add -A; git_q commit -qm plain; expect_pass decision-ordinary-change check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm lock; expect_fail decision-lock-file-without-note check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; expect_fail decision-uncommitted-lock-change check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; echo note > "$repo/docs/decisions/0002-test.md"; git_q add -A; git_q commit -qm both; expect_pass decision-lock-file-with-note check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; echo more >> "$repo/docs/decisions/README.md"; git_q add -A; git_q commit -qm readme; expect_fail decision-readme-is-not-a-note check-decision-note.sh
for f in ui/pnpm-lock.yaml rust-toolchain.toml deny.toml .github/workflows/ci.yml crates/app/tauri.conf.json crates/app/capabilities/main.json crates/core/src/vault/keys.rs crates/core/src/net/hosts.rs; do
  fresh_repo; mkdir -p "$repo/$(dirname "$f")"; echo x > "$repo/$f"; git_q add -A; git_q commit -qm s; expect_fail "decision-sensitive:$f" check-decision-note.sh
done
fresh_repo; base="$(git -C "$repo" rev-parse HEAD)"; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm one; echo y > "$repo/a.txt"; git_q add -A; git_q commit -qm two; expect_fail decision-earlier-commit-of-a-push check-decision-note.sh "$base"
fresh_repo; base="$(git -C "$repo" rev-parse HEAD)"; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm one; echo n > "$repo/docs/decisions/0002-test.md"; git_q add -A; git_q commit -qm two; expect_pass decision-note-in-a-later-commit-of-the-push check-decision-note.sh "$base"
fresh_repo; mkdir -p "$repo/crates/core/src/vault"; echo x > "$repo/crates/core/src/vault/keys.rs"; git_q add -A; git_q commit -qm v; git_q mv "$repo/crates/core/src/vault/keys.rs" "$repo/crates/core/src/keys.rs"; git_q commit -qm moved; expect_fail decision-file-moved-out-of-vault check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm lock; expect_fail decision-new-branch-zero-base check-decision-note.sh 0000000000000000000000000000000000000000
fresh_repo; rm -rf "$repo/.git"; git -C "$repo" init -q; git_q add -A; git_q commit -qm only; expect_pass decision-first-commit-has-nothing-to-compare check-decision-note.sh
```
- [x] **Step 2: Run it and see it fail** — `just guards`. Expected: eighteen `FAIL decision-…` lines and `test-guards: 18 case(s) failed`.
- [x] **Step 3: Implement `scripts/check-decision-note.sh`** (`set -euo pipefail`, `LC_ALL=C`).
  1. If `git rev-parse -q --verify "<base>^{commit}"` fails (GitHub's all-zero "before" on a new branch, or a revision that is not in the checkout): when `HEAD~1` exists, print `check-decision-note: base revision 'BASE' is not in this checkout; comparing with HEAD~1` on standard error and use it; when it does not, print `check-decision-note: no earlier revision to compare with` and exit 0.
  2. Changed paths: `git diff --name-only --no-renames <base> --` together with `git ls-files --others --exclude-standard`. This compares the base with the working tree, so committed and uncommitted changes both count, and a moved file counts under its old path and its new one.
  3. Sensitive paths are the changed paths that match `^(Cargo\.lock|ui/pnpm-lock\.yaml|rust-toolchain\.toml|deny\.toml|\.github/workflows/.+|crates/app/tauri\.conf\.json|crates/app/capabilities/.+|crates/core/src/vault/.+|crates/core/src/net/.+)$`. None: exit 0.
  4. Notes are the paths from `git diff --name-only --no-renames --diff-filter=AM <base> -- docs/decisions` together with untracked files under `docs/decisions`, kept only if they match `^docs/decisions/[0-9]{4}-[^/]+\.md$`. At least one: exit 0.
  5. Otherwise print on standard error `check-decision-note: these changed since BASE and no note docs/decisions/NNNN-short-name.md was added or changed:` and the sensitive paths, two spaces in; exit 1.
- [x] **Step 4: Run it and see it pass** — `just guards`: eighteen `ok   decision-…` lines; `== scripts/check-decision-note.sh` passes on the repository.
- [x] **Step 5: Commit** — `git add scripts/check-decision-note.sh scripts/test-guards.sh` and `git commit -m "Add the guard that ties locked versions and sensitive files to a decision note"`.

### Task 0.6: Invented-data generator
**Files:**
- Create: `crates/fixturegen/Cargo.toml`, `crates/fixturegen/src/main.rs`, `rng.rs`, `names.rs`, `accounts.rs`, `manifest.rs`, `tree.rs` (all under `crates/fixturegen/src/`), `fixtures/README.md`, `fixtures/manifest.json`, `fixtures/names/sample.txt` (the three written by the generator), `docs/decisions/0007-fixture-generator.md`
- Modify: `Cargo.toml` (add `"crates/fixturegen"` to `members` and `default-members`; add `sha2 = "=0.11.1"` to `[workspace.dependencies]`), `Cargo.lock`, `justfile` (adds `fixtures`, `fixtures-check`; `ci` gains `fixtures-check`), `docs/plan.md` (tick 0.6)
- Test: unit tests in each module; `crates/fixturegen/tests/determinism.rs`

**Interfaces:**
- Consumes: `sha2` =0.11.1 (`Sha256::digest`); the manifest form fixed in 0.5a.
- Produces: binary `croesus-fixturegen --out <folder>` (creates the folder; any other arguments print `usage: croesus-fixturegen --out <folder>` to standard error, exit 2). Modules:
  - `rng.rs`: `pub struct SplitMix64`; `pub fn new(seed: u64) -> Self`; `pub fn next_u64(&mut self) -> u64`; `pub fn below(&mut self, n: u64) -> u64`; `pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T`; `pub fn digits(&mut self, count: usize) -> String`; and the free items `pub const SEED: u64 = 0x0043_524F_4553_5553;` (the letters `CROESUS`), `pub fn fnv1a64(bytes: &[u8]) -> u64`, `pub fn stream(label: &str) -> SplitMix64`, `pub fn canary(rng: &mut SplitMix64) -> String`.
  - `names.rs`: `pub enum Country { Us, Fr }`; `pub fn people(c: Country) -> &'static [&'static str]`; `pub fn banks(c: Country) -> &'static [&'static str]`; `pub fn merchants(c: Country) -> &'static [&'static str]`. `accounts.rs`: `pub const US_ROUTING_NUMBER: &str = "000000000";` `pub fn us_account_number(rng: &mut SplitMix64) -> String`; `pub fn fr_iban(rng: &mut SplitMix64) -> String`; `pub fn card_ending(rng: &mut SplitMix64) -> String`.
  - `manifest.rs`: `pub fn sha256_hex(bytes: &[u8]) -> String`; `pub fn render(files: &[GeneratedFile]) -> String`. `tree.rs`: `pub struct GeneratedFile { pub path: &'static str, pub bytes: Vec<u8> }`; `pub fn generate() -> Vec<GeneratedFile>` (in path order, without the manifest); `pub fn write_tree(out: &std::path::Path) -> std::io::Result<()>` (writes every file, then `manifest.json`).

- [x] **Step 1: Write the failing test.** `crates/fixturegen/Cargo.toml` has the shared `[package]` lines with `name = "croesus-fixturegen"`, `[dependencies] sha2 = { workspace = true }` and the `[lints]` table. `main.rs` declares the five modules and has an empty `main`. Each group below goes in the named file inside `#[cfg(test)] mod tests { use super::*; … }`. (Ran on 2026-12-11: these tests, exactly as written, pass against a throwaway implementation, and clippy with warnings as errors is clean.)
```rust
// rng.rs
#[test] fn splitmix64_matches_the_published_vectors() {
    let mut a = SplitMix64::new(0);
    assert_eq!([a.next_u64(), a.next_u64(), a.next_u64()], [0xE220A8397B1DCDAF, 0x6E789E6AA1B965F4, 0x06C45D188009454F]);
    let mut b = SplitMix64::new(1234567);
    assert_eq!([b.next_u64(), b.next_u64(), b.next_u64()], [6457827717110365317, 3203168211198807973, 9817491932198370423]);
}
#[test] fn below_takes_the_high_half_of_the_product() {
    let mut r = SplitMix64::new(0);
    assert_eq!((0..8).map(|_| r.below(36)).collect::<Vec<_>>(), [31, 15, 0, 34, 3, 11, 6, 27]);
    let mut r = SplitMix64::new(0);
    assert_eq!((0..5).map(|_| r.below(10)).collect::<Vec<_>>(), [8, 4, 0, 9, 1]);
    assert_eq!(SplitMix64::new(0).digits(5), "84091");
}
#[test] fn fnv1a64_matches_the_standard_vectors() {
    assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
    assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
    assert_eq!(fnv1a64(b"names/sample.txt"), 0x3cba715f6e19a384);
}
#[test] fn every_file_has_its_own_stream() { assert_eq!(stream("names/sample.txt").next_u64(), 0xE0EEA60244BC8B4C); }
#[test] fn canary_is_the_prefix_and_eight_capitals_or_digits() {
    let mut r = SplitMix64::new(0);
    assert_eq!(canary(&mut r), "CANARY-5PA8DLG1");
    assert_eq!(canary(&mut r), "CANARY-I8O1STZS");
}
// accounts.rs
#[test] fn account_numbers_are_harmless_ones() {
    assert_eq!(US_ROUTING_NUMBER, "000000000");
    assert_eq!(us_account_number(&mut SplitMix64::new(0)), "8409131729");
    assert_eq!(fr_iban(&mut SplitMix64::new(0)), "FR0084091317293755754728869");
    assert_eq!(card_ending(&mut SplitMix64::new(0)), "0008");
}
// names.rs
#[test] fn name_tables_have_the_stated_sizes_and_no_duplicates() {
    for c in [Country::Us, Country::Fr] {
        for (table, size) in [(people(c), 8), (banks(c), 4), (merchants(c), 8)] {
            assert_eq!(table.len(), size);
            let unique: std::collections::BTreeSet<_> = table.iter().collect();
            assert_eq!(unique.len(), size);
            assert!(table.iter().all(|n| !n.contains('\t') && !n.contains('\n')));
        }
    }
}
// manifest.rs
#[test] fn sha256_hex_matches_the_standard_vector() {
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}
#[test] fn manifest_lists_files_in_path_order_one_per_line() {
    let files = [GeneratedFile { path: "b.txt", bytes: b"abc".to_vec() }, GeneratedFile { path: "a/x.txt", bytes: Vec::new() }];
    assert_eq!(render(&files), concat!(
        "{\n  \"version\": 1,\n  \"files\": [\n",
        "    {\"path\": \"a/x.txt\", \"sha256\": \"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\", \"source\": \"generator\"},\n",
        "    {\"path\": \"b.txt\", \"sha256\": \"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\", \"source\": \"generator\"}\n",
        "  ]\n}\n"));
}
// tree.rs
const SAMPLE_SHA256: &str = "e56309f618f7a18216f2ddc7d7d6da3410b49eedc279a19f8e2c9fa0f05e36d7";
fn sample() -> String { String::from_utf8(generate().into_iter().find(|f| f.path == "names/sample.txt").unwrap().bytes).unwrap() }
#[test] fn sample_starts_with_the_recorded_rows() {
    let text = sample(); let mut lines = text.lines();
    assert_eq!(lines.next(), Some("country\tperson\tbank\tmerchant\taccount\tcard\tmarker"));
    assert_eq!(lines.next(), Some("US\tCalvin Thistlemore\tLarkmoor Federal Bank\tThistledown Hardware\t000000000 8904191220\t0001\tCANARY-5E9AFUSV"));
    assert_eq!(lines.next(), Some("FR\tMaëlys Tournebride\tBanque Fontclair\tÉpicerie Vauclos\tFR0097372407807290624109193\t0001\tCANARY-YDY0ST46"));
    assert_eq!(text.lines().count(), 13);
}
#[test] fn sample_hash_is_the_recorded_one() { assert_eq!(crate::manifest::sha256_hex(sample().as_bytes()), SAMPLE_SHA256); }
#[test] fn generated_files_are_in_path_order() {
    assert_eq!(generate().iter().map(|f| f.path).collect::<Vec<_>>(), ["README.md", "names/sample.txt"]);
}
```
```rust
// crates/fixturegen/tests/determinism.rs
use std::{fs, path::Path, process::Command};
fn run(out: &Path) { assert!(Command::new(env!("CARGO_BIN_EXE_croesus-fixturegen")).arg("--out").arg(out).status().unwrap().success()); }
#[test]
fn the_same_seed_gives_identical_bytes() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (a, b) = (base.join("fixtures-a"), base.join("fixtures-b"));
    for dir in [&a, &b] { let _ = fs::remove_dir_all(dir); run(dir); }
    for name in ["README.md", "manifest.json", "names/sample.txt"] {
        assert_eq!(fs::read(a.join(name)).unwrap(), fs::read(b.join(name)).unwrap(), "{name}");
    }
    let manifest = fs::read_to_string(a.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"path\": \"README.md\"") && manifest.contains("\"path\": \"names/sample.txt\""));
    assert!(!manifest.contains("manifest.json"));
}
#[test]
fn wrong_arguments_exit_2() { assert_eq!(Command::new(env!("CARGO_BIN_EXE_croesus-fixturegen")).status().unwrap().code(), Some(2)); }
```
Add to the `justfile`, and change the last target to `ci: lint test guards audit fixtures-check` (leave out `audit` if 0.5d is still waiting for 0.4):
```just
# Regenerate fixtures/ from the fixed seed.
fixtures:
    cargo run --locked --quiet --package croesus-fixturegen -- --out fixtures
# Regenerate into a temporary folder and compare with fixtures/.
fixtures-check:
    #!/usr/bin/env bash
    set -euo pipefail
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    cargo run --locked --quiet --package croesus-fixturegen -- --out "$tmp"
    diff -r "$tmp" fixtures
```
Run `cargo fetch` once without `--locked` so `sha2` and what it needs enter `Cargo.lock`, then `just guards` and pin back anything it names, as in 0.4 step 4.
- [x] **Step 2: Run it and see it fail** — `just test`. Expected: it does not compile, because the tests name `SplitMix64`, `fnv1a64`, `generate` and the rest, which do not exist yet (errors E0425 and E0433).
- [x] **Step 3: Implement the modules listed under Interfaces.** The generator uses no clock, no system randomness and no library except `sha2`; the manifest is written as text, not through a JSON library. The algorithms, which the tests pin but do not explain:
```rust
// rng.rs — all arithmetic wraps
// next_u64:  state += 0x9E3779B97F4A7C15; z = state;
//            z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9; z = (z ^ (z >> 27)) * 0x94D049BB133111EB; return z ^ (z >> 31)
// below(n):  ((next_u64 as u128 * n as u128) >> 64) as u64
// pick:      items[below(items.len())]          digits(count): count times, the digit below(10)
// fnv1a64:   h = 0xcbf29ce484222325; for each byte: h ^= byte; h *= 0x100000001b3
// stream(label) = SplitMix64::new(SEED ^ fnv1a64(label bytes)), the label being the file's path below fixtures/
// canary:    "CANARY-" then 8 characters, each "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"[below(36)]
// accounts.rs: us_account_number = digits(10); fr_iban = "FR00" + digits(23); card_ending = "000" + digits(1)
```
The name tables, in this order (invented for this plan; not checked against any register of real names):
```text
US people:    Marisol Quentaro | Dexter Hallowby | Imogen Tarkwell | Rufus Elmendane | Odessa Brightwater | Leland Farrowgate | Nadia Oxenhollow | Calvin Thistlemore
FR people:    Capucine Ardouval | Théodore Malinvert | Océane Brisemont | Lucien Favrelac | Maëlys Tournebride | Gaspard Quenneville | Solène Vauperche | Anselme Rochebrume
US banks:     Larkmoor Federal Bank | Quillhaven Savings Bank | Tessemer Credit Union | Brindlecross Bank & Trust
FR banks:     Banque Fontclair | Crédit du Val-Hérisson | Caisse Rivebelle | Banque Ostrevent
US merchants: Pindlewick Grocers | Brassfern Coffee Co. | Okaloo Rideshare | Thistledown Hardware | Marrowgate Pharmacy #212 | Sundapple Market | Kettlebrook Gas & Go | Wrenfield Books
FR merchants: Boulangerie Tournepierre | Épicerie Vauclos | Pharmacie des Trois Saules | Librairie Mirebrume | Garage Pontcassé | Café de l'Écluse Verte | Fromagerie Montaubrac | Marché Saint-Orphise
```
`names/sample.txt`: the header line in the test, then 12 rows drawn from `stream("names/sample.txt")`. Row `i` (from 0) is a US row when `i` is even and a French row when odd. Each row draws, in this order: person, bank, merchant (each with `pick` from that country's table), account (US: `000000000`, a space, `us_account_number`; France: `fr_iban`), `card_ending`, `canary`. Fields are joined by tabs; every line ends with a line feed; the file is UTF-8 with each accented letter as one code point. `fixtures/README.md` is this text exactly:
```markdown
# Fixtures

Everything in this folder is invented. No file here came from a real bank, card issuer, shop, credit bureau or person.

- `croesus-fixturegen` writes every file here from a fixed seed (`just fixtures`). Do not edit a file by hand: `just fixtures-check` regenerates the folder and fails on any difference.
- `manifest.json` lists every file with its SHA-256 and where it came from.
- People, banks and merchants come from made-up name tables. Any resemblance to a real person or business is a coincidence.
- Account numbers are harmless on purpose: every IBAN starts `FR00`, check digits no real IBAN can have (they run from 02 to 98); the US routing number is always `000000000` and the account numbers behind it are random digits; card endings run only from `0000` to `0009`.
- Strings that start `CANARY-` are markers. Tests search disks, logs and error messages for them to prove that nothing leaks in plain form.
```
One more test sits in `tree.rs`: `readme_ends_with_exactly_one_line_feed` (the README's bytes end with `plain form.` and a single line feed). `write_tree` overwrites and never deletes; a stale file in `fixtures/` is caught by `just fixtures-check` and by the manifest check.
`SAMPLE_SHA256` is the value a throwaway run of these tables gave on 2026-12-11. If your first run gives another value while `sample_starts_with_the_recorded_rows` passes, a later table entry differs from this plan (look first at accented letters); find and fix it. Record a different value only if you can show the difference is in this plan's text, and say so in the note.
- [x] **Step 4: Run it and see it pass** — `just test`; `just fixtures` (writes the three files); `just fixtures-check` (no output, exit 0); `just guards` (`check-no-real-data.sh` now checks the real manifest). Then change one character in `fixtures/names/sample.txt`: `just fixtures-check` and `just guards` must both fail; `just fixtures` puts it right. `just ci` passes.
- [x] **Step 5: Commit.** Write `docs/decisions/0007-fixture-generator.md`: decision D16 and every package the lock gained, with version and publication date. Tick 0.6. Then `git add Cargo.toml Cargo.lock crates/fixturegen fixtures justfile docs/decisions/0007-fixture-generator.md docs/plan.md` and `git commit -m "Add the invented-data generator, its name tables, markers and manifest"`.

### Task 0.5d: Dependency audit
**Files:**
- Create: `deny.toml`, `docs/decisions/0006-guards-and-audit-policy.md`
- Modify: `justfile` (adds `audit`, also to `ci`), `scripts/test-guards.sh`, `docs/plan.md` (tick 0.5)

**Interfaces:**
- Consumes: `cargo-deny` 0.22.0 and `cargo-audit` 0.23.0 (0.2); `plant_crate` (0.5c).
- Produces: `deny.toml`; target `just audit`; harness helper `expect_status NAME STATUS COMMAND…`.

- [x] **Step 1: Write the check.** Add to the `justfile`:
```just
# Known vulnerabilities, licences, banned crates, crate sources.
audit:
    cargo deny --locked check
    cargo audit
```
and to `scripts/test-guards.sh` (ran):
```bash
# --- deny.toml: the ban list that `just audit` enforces
expect_status() { local name="$1" want="$2" status=0; shift 2; ( cd "$repo" && CARGO_NET_OFFLINE=true "$@" ) >"$work/out" 2>&1 || status=$?; if [ "$status" -eq "$want" ]; then echo "ok   $name"; else echo "FAIL $name (exit status $status, expected $want)"; sed 's/^/     /' "$work/out"; failures=$((failures+1)); fi; }
fresh_repo; cp "$here/../deny.toml" "$repo/"; expect_status audit-no-banned-crate 0 cargo deny --locked --offline check bans
fresh_repo; cp "$here/../deny.toml" "$repo/"; plant_crate ureq cli dependencies; expect_status audit-banned-crate-is-refused 2 cargo deny --locked --offline check bans
```
- [x] **Step 2: Run it and see it fail** — `just audit`. Expected: with no `deny.toml`, cargo-deny uses its defaults, under which no licence is allowed; the last line is `advisories ok, bans ok, licenses FAILED, sources ok`. `just guards` stops at `cp: cannot stat` for `deny.toml`.
- [x] **Step 3: Write `deny.toml`** (ran: all four checks pass with this text on the 2026-12-11 lock).
```toml
# What `just audit` enforces. Changing this file needs a note in docs/decisions/.
[graph]
targets = ["x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-apple-darwin"]
[advisories]
yanked = "deny"
ignore = []
[licenses]
allow = ["MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-3-Clause", "MPL-2.0", "Unicode-3.0", "Zlib"]
confidence-threshold = 0.93
[licenses.private]
ignore = true
[bans]
multiple-versions = "allow"
wildcards = "deny"
allow-wildcard-paths = true
deny = [
    { crate = "reqwest", reason = "only core::net may open a connection; stage 4 adds the one client with a decision note" },
    { crate = "hyper", reason = "networking library outside core::net" },
    { crate = "ureq", reason = "networking library outside core::net" },
    { crate = "curl", reason = "networking library outside core::net" },
    { crate = "isahc", reason = "networking library outside core::net" },
    { crate = "attohttpc", reason = "networking library outside core::net" },
    { crate = "surf", reason = "networking library outside core::net" },
    { crate = "minreq", reason = "networking library outside core::net" },
    { crate = "tungstenite", reason = "networking library outside core::net" },
    { crate = "native-tls", reason = "networking library outside core::net" },
]
[sources]
unknown-registry = "deny"
unknown-git = "deny"
allow-registry = ["https://github.com/rust-lang/crates.io-index"]
allow-git = []
```
The licence list must be what your lock needs and nothing more. Run `cargo deny --locked list` to see which crates use which licence; remove from `allow` any licence cargo-deny reports as an `unmatched license allowance`; add one only after reading what it permits, and name it in the note with the crates that need it. Do not add a licence that restricts use or requires publishing this project's source without asking the owner first.
- [x] **Step 4: Run it and see it pass** — `just audit`: `advisories ok, bans ok, licenses ok, sources ok`, then `cargo audit` exits 0. It may list warnings such as an unmaintained crate (on 2026-12-11: one, in a crate no target of ours compiles); warnings do not fail it. Copy each warning into the progress log. `just guards`: two `ok   audit-…` lines. Add `audit` after `guards` in the `justfile`'s `ci` line and run `just ci`.
- [x] **Step 5: Commit.** Write `docs/decisions/0006-guards-and-audit-policy.md`: decisions D12 to D15, and each allowed licence with the crates that need it. Tick 0.5 once 0.5c is also done. Then `git add deny.toml justfile scripts/test-guards.sh docs/decisions/0006-guards-and-audit-policy.md docs/plan.md` and `git commit -m "Add the dependency audit: advisories, licences, banned crates, sources"`.

### Task 0.7: Checks on every push
**Files:**
- Create: `.github/workflows/ci.yml`, `docs/decisions/0008-ci-workflow.md`
- Modify: `docs/plan.md` (tick 0.7)

**Interfaces:**
- Consumes: `scripts/setup-linux.sh`, `just setup`, `just ci`; `CROESUS_BASE` (0.5b).
- Produces: workflow `ci`, run on every push.

- [x] **Step 1: Write the check.** The check is the result of the run on GitHub, read with `gh api "repos/MaquisChat/AlexandrineCroesus/actions/runs?branch=<branch>&per_page=1" --jq '.workflow_runs[0] | {name, head_sha, status, conclusion, html_url}'`.
- [x] **Step 2: Run it and see it fail** — run that command now. Expected: `workflow_runs` is empty, so every field is `null`.
- [x] **Step 3: Write `.github/workflows/ci.yml`.** First confirm the revision: `git ls-remote https://github.com/actions/checkout refs/tags/v7.0.1` must print `3d3c42e5aac5ba805825da76410c181273ba90b1` (read on 2026-12-11; the tagged commit is dated 2026-07-17). If it prints anything else, the tag has moved: stop, record it, and ask the owner before using either value. This text has not run on GitHub yet. GitHub's `ubuntu-24.04` machine (its published list, read 2026-12-10) has Node 22, npm and rustup but neither pnpm nor `just`; the script installs `just`. `fetch-depth: 0` gives the decision-note guard the whole history.
```yaml
name: ci
on: push
permissions:
  contents: read
jobs:
  ci:
    runs-on: ubuntu-24.04
    timeout-minutes: 45
    env:
      CROESUS_BASE: ${{ github.event.before }}
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with: { fetch-depth: 0, persist-credentials: false }
      - name: Install pnpm
        run: npm install --global pnpm@10.28.0
      - name: Prepare the machine
        run: bash scripts/setup-linux.sh
      - name: Install locked dependencies
        run: just setup
      - name: Run the checks
        run: just ci
```
As built (note 0008), the workflow also sets `CROESUS_DEFAULT_BRANCH: ${{ github.event.repository.default_branch }}` so the first push of a new branch has a base, and runs `rustup toolchain install` (falling back to the channel named in `rust-toolchain.toml`) before pnpm. A second, hand-started workflow, `.github/workflows/devcontainer.yml`, builds `.devcontainer/` with `@devcontainers/cli` 0.91.0 and runs `just ci` inside it.
- [x] **Step 4: Run it and see it pass locally** — `just ci`.
- [x] **Step 5: Commit and push.** Write `docs/decisions/0008-ci-workflow.md`: decision D17, the action, its tag, revision and date, and what on the machine the workflow relies on. Tick 0.7. Then `git add .github/workflows/ci.yml docs/decisions/0008-ci-workflow.md docs/plan.md` and `git commit -m "Run the checks on every push"`, then `git push`.
- [x] **Step 6: Read the result.** Repeat the command from step 1 until `status` is `completed`; `conclusion` must be `success` and `head_sha` your commit. If it failed, `gh api repos/MaquisChat/AlexandrineCroesus/actions/runs/<id>/jobs --jq '.jobs[].steps[] | select(.conclusion == "failure") | .name'` names the step. If the log cannot be read from your machine, ask the owner to open `html_url` and copy the failing step's last lines; they hold no private data. Fix, add a dated line to note 0008 saying what the first run showed, push, and read again. If `npm install --global` is refused for lack of rights, put `sudo` before it.

### Task 0.4: Bare app shell
**Not before 2026-12-16T16:29:14Z.** `tauri` 2.13.0 was published 2026-11-28T13:31:05Z and `@tauri-apps/cli` 2.13.0 at 2026-11-28T15:00:48Z (read from the registries on 2026-12-11), but the shell's graph also needs `pin-project-lite` 0.2.19, published 2026-12-02T16:29:14Z, so the whole lock passes the 14-day guard only from 2026-12-16T16:29:14Z (step 4). Done on 2026-12-16 (note 0005).

**Files:**
- Create: `crates/app/Cargo.toml`, `crates/app/build.rs`, `crates/app/src/main.rs`, `crates/app/tauri.conf.json`, `crates/app/capabilities/main.json`, `crates/app/icons/icon.png`, `scripts/make-placeholder-icon.mjs`, `docs/decisions/0005-app-shell-lock.md`
- Modify: `Cargo.toml`, `Cargo.lock`, `ui/package.json`, `ui/pnpm-lock.yaml`, `justfile`, `docs/plan.md` (tick 0.4; new row in 5.2; statuses in section 4), `deny.toml` (the licences the shell's graph uses), `docs/decisions/young-versions.txt` (the `serde_json` security fix), `docs/decisions/0006-guards-and-audit-policy.md` (licence list)

**Interfaces:**
- Consumes: `ui/dist/` (0.3); `just guards` (0.1b).
- Produces: binary `croesus-app` (product name `Croesus`, bundle identifier `local.croesus.desktop`), which prints `croesus-app: page loaded <address>` on standard output each time a page finishes loading; targets `just build-app` and `just smoke-app` (this task adds both; `smoke-app` is new to `docs/plan.md` 5.2).

- [x] **Step 1: Write the failing test.** The test is a smoke run. Add to the `justfile`, and change the `lint` header to `lint: ui-build` (clippy now compiles the shell, which embeds `ui/dist/`):
```just
# Build the window app for this machine (a .app bundle on a Mac).
build-app: ui-build
    TAURI_APP_PATH=crates/app ui/node_modules/.bin/tauri build {{ if os() == "macos" { "--target universal-apple-darwin --bundles app" } else { "" } }} -- --locked
# Start the built app on a virtual display; it must stay up ten seconds and load the bundled page (Linux).
smoke-app:
    #!/usr/bin/env bash
    set -uo pipefail
    out="$(mktemp)"
    xvfb-run -a timeout 10 target/release/croesus-app > "$out"
    status=$?
    if [ "$status" -ne 124 ]; then
        echo "smoke-app: the app stopped early with status $status" >&2
        exit 1
    fi
    if ! grep -qx 'croesus-app: page loaded tauri://localhost/' "$out"; then
        echo "smoke-app: the bundled page did not load" >&2
        exit 1
    fi
    echo "smoke-app: the window stayed up for ten seconds and loaded the bundled page"
```
- [x] **Step 2: Run it and see it fail** — `just smoke-app`. Expected: `smoke-app: the app stopped early with status 127`.
- [x] **Step 3: Write the crate and its settings** (all ran on Linux; the `macOS` block and the Mac half of `build-app` are unconfirmed until task 0.8). In the root `Cargo.toml` add `"crates/app"` to `members` only, and `tauri = "=2.13.0"` and `tauri-build = "=2.8.0"` to `[workspace.dependencies]`. `crates/app/Cargo.toml` has the same `[package]` lines as core with `name = "croesus-app"`, `[build-dependencies] tauri-build = { workspace = true }`, `[dependencies] tauri = { workspace = true }` (default features) and the `[lints]` table. `crates/app/build.rs` calls `tauri_build::build()`. `crates/app/tauri.conf.json`:
```json
{
  "productName": "Croesus",
  "identifier": "local.croesus.desktop",
  "build": { "frontendDist": "../../ui/dist" },
  "app": {
    "withGlobalTauri": false,
    "windows": [{ "label": "main", "title": "Croesus", "width": 1100, "height": 760 }],
    "security": { "csp": "default-src 'self'", "capabilities": ["main"] }
  },
  "bundle": {
    "active": false,
    "targets": ["app"],
    "icon": ["icons/icon.png"],
    "macOS": { "signingIdentity": "-", "minimumSystemVersion": "11.0" }
  }
}
```
`crates/app/capabilities/main.json` holds four fields: `"identifier": "main"`, `"description": "The main window may call nothing. Stage 3 lists its commands here one by one."`, `"windows": ["main"]`, `"permissions": []`.
```rust
// crates/app/src/main.rs — no commands, no plug-ins
use tauri::webview::PageLoadEvent;
fn main() {
    tauri::Builder::default()
        .on_page_load(|_webview, payload| {
            if payload.event() == PageLoadEvent::Finished {
                println!("croesus-app: page loaded {}", payload.url());
            }
        })
        .run(tauri::generate_context!())
        .expect("the window could not be started");
}
```
The icon: `scripts/make-placeholder-icon.mjs` takes the output path as its one argument and writes a PNG of 512 × 512 pixels, 8-bit RGBA (header bytes after the two sizes: 8, 6, 0, 0, 0), every pixel `1F 3A 5F FF`, each row preceded by filter byte 0, one data block made with `deflateSync(raw, { level: 9 })`, block checksums from `crc32`, both imported from `node:zlib`. Run it once with `pnpm --dir ui exec node ../scripts/make-placeholder-icon.mjs ../crates/app/icons/icon.png` and commit the picture (ran: 1,821 bytes; the build fails without an RGBA icon).
- [x] **Step 4: Lock the versions.**
  1. Add `"@tauri-apps/cli": "2.13.0"` to `devDependencies` in `ui/package.json` and run `pnpm --dir ui install`. Before the date above pnpm refuses with `ERR_PNPM_NO_MATURE_MATCHING_VERSION` (ran). The package has no install script; its program arrives as an optional package for the machine's own system.
  2. Run `cargo fetch` once without `--locked`. It adds about 400 packages to `Cargo.lock` at their newest versions.
  3. Run `just guards`. For every `try:` line, run the printed `cargo update -p NAME@VERSION --precise OLDER`. Repeat until no `try:` line is left. (Ran with a cutoff of 2026-11-28T14:00:00Z: 33 versions moved back this way; crates released together, such as `serde`, `serde_core` and `serde_derive`, move together.)
  4. A line `no older version qualifies`, or cargo refusing every suggested version, means waiting. On 2026-12-11 there were two cases: `windows-link` and `windows-sys` 0.101.0 (published 2026-11-30T18:04:42Z), and `pin-project-lite` 0.2.19 (published 2026-12-02T16:29:14Z; every 0.2 version from 0.2.7 on before it is withdrawn, and it is in the graph on all three targets). So `just guards` cannot pass before **2026-12-16T16:29:14Z** unless one of them is a security fix. Check the advisory database (`cargo audit` reads it from github.com/rustsec/advisory-db). If no published advisory is fixed by that exact version, do not write an exception: wait, and work on 0.5a, 0.5b and 0.6 meanwhile.
- [x] **Step 5: Run it and see it pass** — `just build-app` (about two minutes cold; the program is `target/release/croesus-app`), then `just smoke-app` prints `smoke-app: the window stayed up for ten seconds and loaded the bundled page`. `just lint`, `just test` and `just guards` pass. (Ran: a screenshot of the virtual display showed "Croesus" and "Empty shell." under this content policy.)
- [x] **Step 6: Commit.** Write `docs/decisions/0005-app-shell-lock.md`: decisions D6 to D10; `tauri`, `tauri-build` and `@tauri-apps/cli` with their publication dates; how many packages each lock file gained; every version moved back in step 4 with the version skipped and its publication date; anything waited for; and that nothing added touches keys or the network. In `docs/plan.md` add the row `just smoke-app` — "Starts the built app on a virtual display for ten seconds and checks that the bundled page loaded (Linux)" to section 5.2, set the `@tauri-apps/cli` row in section 4 to the date you ran it, and tick 0.4. Then `git add Cargo.toml Cargo.lock crates/app ui/package.json ui/pnpm-lock.yaml scripts/make-placeholder-icon.mjs justfile docs/decisions/0005-app-shell-lock.md docs/plan.md` and `git commit -m "Add the bare app shell with a strict content policy and no commands"`.

### Task 0.5c: Guard on the network boundary

> **Done. The committed script is the reference.** The guards were hardened after the stage 0 review (note 0006, last section); where this text and `scripts/check-net-boundary.sh` disagree, the script is right. The `just guards` cases are its specification.

Needs task 0.4: the guard asks cargo about `croesus-app`.

**Files:**
- Create: `scripts/check-net-boundary.sh`
- Modify: `scripts/test-guards.sh`

**Interfaces:**
- Consumes: the harness helpers (0.1b); the three workspace crates `croesus-core`, `croesus-cli`, `croesus-app`.
- Produces: `scripts/check-net-boundary.sh` (no arguments; exit 0 or 1); harness helper `plant_crate NAME core|cli|app TABLE`, where `TABLE` is a manifest table name such as `dependencies`.

- [x] **Step 1: Write the failing test** — add to `scripts/test-guards.sh` (ran):
```bash
# --- check-net-boundary.sh
plant_crate() {  # an empty local crate called $1, added to crates/$2 under the manifest table $3
  mkdir -p "$repo/vendor/$1/src"; printf '[package]\nname = "%s"\nversion = "0.0.0"\nedition = "2024"\n' "$1" > "$repo/vendor/$1/Cargo.toml"; : > "$repo/vendor/$1/src/lib.rs"
  printf '\n[%s]\n%s = { path = "../../vendor/%s" }\n' "$3" "$1" "$1" >> "$repo/crates/$2/Cargo.toml"; (cd "$repo" && cargo generate-lockfile --offline -q)
}
fresh_repo; expect_pass net-clean-tree check-net-boundary.sh
fresh_repo; plant_crate ureq cli dependencies; expect_fail net-banned-crate-in-graph check-net-boundary.sh
fresh_repo; plant_crate hyper app "target.'cfg(target_os = \"macos\")'.dependencies"; expect_fail net-banned-crate-for-the-mac-only check-net-boundary.sh
fresh_repo; plant_crate reqwest app "target.'cfg(windows)'.dependencies"; expect_pass net-banned-crate-for-windows-only-is-ignored check-net-boundary.sh
fresh_repo; plant_crate curl cli build-dependencies; expect_fail net-banned-crate-in-a-build-script check-net-boundary.sh
fresh_repo; plant_crate tauri core dependencies; expect_fail net-core-depends-on-the-window-toolkit check-net-boundary.sh
fresh_repo; plant_crate tauri app dependencies; expect_pass net-app-may-use-the-window-toolkit check-net-boundary.sh
fresh_repo; echo 'use std::net::TcpStream;' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-socket-code-outside-core-net check-net-boundary.sh
fresh_repo; mkdir -p "$repo/crates/core/src/net"; echo 'use std::net::TcpStream;' > "$repo/crates/core/src/net/client.rs"; expect_pass net-socket-code-inside-core-net check-net-boundary.sh
```
- [x] **Step 2: Run it and see it fail** — `just guards`. Expected: nine `FAIL net-…` lines and `test-guards: 9 case(s) failed`.
- [x] **Step 3: Implement `scripts/check-net-boundary.sh`** (`set -euo pipefail`, `LC_ALL=C`; messages on standard error).
  1. For each target of `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin` and each package of `croesus-core`, `croesus-cli`, `croesus-app`, list the crate names from `cargo tree --locked --package PACKAGE --target TARGET --prefix none --format '{p}'` (the first word of each line, made unique). This follows build dependencies and leaves out other systems, and works without the Mac targets installed.
  2. A name that is exactly `reqwest`, `hyper`, `ureq`, `curl`, `isahc`, `attohttpc`, `surf`, `minreq`, `tungstenite` or `native-tls`: `check-net-boundary: CRATE is in the dependency graph of PACKAGE for TARGET`.
  3. For `croesus-core` and `croesus-cli` only, a name that is exactly `tauri`, `tauri-build`, `wry` or `tao`: `check-net-boundary: PACKAGE depends on the window toolkit (CRATE) for TARGET`.
  4. Lines from `grep -rnE 'std::net|TcpStream|UdpSocket|tokio::net' --include='*.rs' crates/*/src` whose path does not start with `crates/core/src/net/`: `check-net-boundary: socket code outside crates/core/src/net/:` and the lines, two spaces in.
  5. Exit 1 if anything was reported, otherwise 0. Do not add `openssl-sys` or `tokio` to the list: the database library needs the first on Linux, and the shell brings the second without any network use. `http` holds types only.
As built (note 0006), the harness has twelve `net-` cases (also a nested import, socket code through `socket2` or a Unix socket, and socket code in a build script), and the search pattern adds `async_std::net`, `mio::net`, `socket2`, `TcpListener`, the three Unix socket types and `net::(Tcp|Udp|Unix)`, over `crates/*/src/` and `crates/*/build.rs`.
- [x] **Step 4: Run it and see it pass** — `just guards`: twelve `ok   net-…` lines; `== scripts/check-net-boundary.sh` passes on the repository. (Ran: the bare shell's graph holds none of the ten names on any of the three targets.)
- [x] **Step 5: Commit** — `git add scripts/check-net-boundary.sh scripts/test-guards.sh` and `git commit -m "Add the guard that keeps networking libraries and socket code out"`.

### Task 0.8: Mac build of the bare app [owner]
Everything Mac-specific here is **unconfirmed until the first run**: the runner name, `scripts/setup-mac.sh`, the Mac half of `just build-app`, the bundle path, ad-hoc signing, whether a window can start on the build machine, and the page address there. The repository is public, so Mac build time is free; if it has been made private, do check 17 in `docs/plan.md` section 8 first.

**Files:**
- Create: `.github/workflows/mac-build.yml`, `docs/decisions/0009-mac-build.md`
- Modify: `scripts/setup-mac.sh` (remove the notice once it has run; any correction), `justfile` and `crates/app/tauri.conf.json` (only if the first run shows a fault), `docs/progress.md`, `docs/plan.md` (tick 0.8)

**Interfaces:**
- Consumes: `scripts/setup-mac.sh` (0.2), `just setup`, `just test`, `just build-app` (0.4).
- Produces: workflow `mac-build`, started by hand or by a tag starting `v`; an artefact `Croesus-mac-<commit>` holding `Croesus-<12 hex digits>.zip` and its `.sha256` file.

- [x] **Step 1: Write the check.** Automated: the run's result, read with `gh api "repos/MaquisChat/AlexandrineCroesus/actions/runs?event=workflow_dispatch&per_page=1" --jq '.workflow_runs[0] | {id, head_sha, status, conclusion, html_url}'`. By hand: the owner's answers to the message in step 7.
- [x] **Step 2: Run it and see it fail** — run that command now. Expected: every field is `null`.
- [x] **Step 3: Write `.github/workflows/mac-build.yml`.** Confirm both revisions as in 0.7: `git ls-remote https://github.com/actions/setup-node refs/tags/v7.1.0` must print `949feb2413d6458794dcd2491c4babbbce0c15c1` and `git ls-remote https://github.com/actions/upload-artifact refs/tags/v7.0.2` must print `cf430e030ddbb5b0abf93d22962f4752f3646cd9` (both tagged commits are dated 2026-10-07; `setup-node` v7.2.0 is dated 2026-12-01 and too young before 2026-12-16). `macos-26` is a named machine, not "latest" (GitHub's list, read 2026-12-10: Apple chip, Node 24 by default with 22 available, Homebrew, rustup, Apple's command-line tools, no pnpm, no `just`). What was read in the Tauri 2.13.0 command-line source and not run: `--target universal-apple-darwin` builds both chips and joins them; `--bundles app` bundles although `bundle.active` is false; `signingIdentity` `-` signs without a certificate.
```yaml
# UNCONFIRMED UNTIL THE FIRST RUN: nothing below had run on a Mac when this file was written.
name: mac-build
on:
  workflow_dispatch:
  push:
    tags: ["v*"]
permissions:
  contents: read
jobs:
  build:
    runs-on: macos-26
    timeout-minutes: 60
    env:
      APP: target/universal-apple-darwin/release/bundle/macos/Croesus.app
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with: { persist-credentials: false }
      - uses: actions/setup-node@949feb2413d6458794dcd2491c4babbbce0c15c1 # v7.1.0
        with: { node-version: "22" }
      - name: Prepare the machine
        run: bash scripts/setup-mac.sh
      - name: Install locked dependencies
        run: just setup
      - name: Test
        run: just test
      - name: Build the app
        run: just build-app
      - name: Check the bundle
        run: |
          test -d "$APP"
          archs="$(lipo -archs "$APP"/Contents/MacOS/*)"
          echo "built for: $archs"
          case "$archs" in *arm64*) ;; *) echo "no Apple-chip code in the app" >&2; exit 1 ;; esac
          case "$archs" in *x86_64*) ;; *) echo "no Intel code in the app" >&2; exit 1 ;; esac
          codesign --verify --deep --strict --verbose=2 "$APP"
      - name: Start it once
        run: |
          "$APP"/Contents/MacOS/* > smoke.txt 2>&1 &
          pid=$!
          sleep 10
          kill -0 "$pid"
          kill "$pid"
          cat smoke.txt
          grep -qx 'croesus-app: page loaded tauri://localhost/' smoke.txt
      - name: Zip and checksum
        run: |
          mkdir out
          zip="Croesus-${GITHUB_SHA:0:12}.zip"
          ditto -c -k --keepParent "$APP" "out/$zip"
          (cd out && shasum -a 256 "$zip" | tee "$zip.sha256")
      - uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: Croesus-mac-${{ github.sha }}
          path: out/
          if-no-files-found: error
```
- [x] **Step 4: Commit and push.** Write `docs/decisions/0009-mac-build.md`: decision D11, the three actions with tag, revision and date, and the list of unconfirmed points from the top of this task. `just ci` first. Then `git add .github/workflows/mac-build.yml docs/decisions/0009-mac-build.md` and `git commit -m "Add the Mac build workflow, started by hand"`, then `git push`.
- [ ] **Step 5: Start a run.** `gh api -X POST repos/MaquisChat/AlexandrineCroesus/actions/workflows/mac-build.yml/dispatches -f ref=<branch>`. GitHub starts a hand-run workflow only if its file is on the default branch (today the working branch is the default branch). If the call is refused, ask the owner: "On the repository's page on GitHub, click **Actions**, click **mac-build** in the list on the left, click **Run workflow** on the right, leave the branch as it is, and click the green **Run workflow** button."
- [ ] **Step 6: Make it pass.** Read the result as in step 1. For each failure: correct the script, the `justfile` or the settings; add a dated line to note 0009 saying what the run showed; push; start again. When a run is green, remove the "NOT YET RUN ON A MAC" notice from `scripts/setup-mac.sh` and the "UNCONFIRMED" line from the workflow, strike the confirmed points in the note, and push. Every correction to `crates/app/tauri.conf.json` or a workflow goes through the same note, or `just guards` fails.
- [ ] **Step 7: Ask the owner.** Send this message with the run's `html_url` in place of the address. If the run page shows the download differently from steps 2 and 3 (for example a single zip), change those two steps to match what the page shows before sending. The wording of macOS's own warning differs between versions; do not promise exact words.
```text
The first Mac build of Croesus is ready for you to try. It is an empty window: it holds no data and connects to nothing. This test only proves that an app built on GitHub's machines will open on your Mac. It should take about five minutes.

1. On your Mac, open this page in your browser, and sign in to GitHub if it asks: https://github.com/MaquisChat/AlexandrineCroesus/actions/runs/<RUN-ID>
2. Scroll down to the box called "Artifacts" and click the name that starts with "Croesus-mac-". A zip file arrives in your Downloads folder.
3. Double-click that zip file. A folder appears. Inside it is another zip file whose name starts with "Croesus-". Double-click that one too. An app called Croesus appears beside it.
4. Double-click Croesus. macOS will refuse to open it and show a warning, because the app is not signed with a paid Apple certificate. That is expected. Click "Done". Do not click "Move to Trash".
5. Open the Apple menu > System Settings > Privacy & Security and scroll down to "Security". You will see a line saying that Croesus was blocked. Click "Open Anyway" beside it, then confirm with your Mac password or Touch ID.
6. Croesus opens. You should see one window titled "Croesus" showing the word "Croesus" and, under it, "Empty shell." Nothing else. Close it from the menu: Croesus > Quit.

Please tell me:
- Did the window open? (yes or no)
- What did it show?
- If it did not open: at which step it stopped, and the exact words of any message you saw.
- From the Apple menu > About This Mac: the line that says "Chip" or "Processor", and the macOS name and version number.

If it will not open, nothing is wrong on your side. There are two other routes, and I will explain both before you choose: a paid Apple developer account (about $99 a year), which lets the app open without the approval step, or building the app on your own Mac.
```
While waiting, go on to 0.9's preparation; do not tick 0.8.
- [ ] **Step 8: Record the result.** In note 0009 and the progress entry: the run's address and commit, whether the window opened, and any message the owner quoted. The chip family and the macOS major version go in only if the owner has said yes to that in the conversation (D19); otherwise write "owner's Mac: answered in the conversation, not recorded (public repository)". If it opened, tick 0.8 and set the `tauri` row of `docs/plan.md` section 4 to "ran on a Mac" with the date. If it did not, do not try to defeat macOS's check: explain the two fallbacks to the owner in plain words (design section 15, check 3), record their choice in the note and the progress entry, and tick 0.8 only when the choice is recorded. Then `git add scripts/setup-mac.sh .github/workflows/mac-build.yml docs/decisions/0009-mac-build.md docs/progress.md docs/plan.md` and `git commit -m "Record the first Mac build and the owner's result"`.

### Task 0.9: Close the stage
**Files:**
- Modify: `README.md`, `docs/progress.md`, `docs/plan.md`, `docs/plans/stage-1-vault.md`, this file (tick the steps)

**Interfaces:**
- Consumes: everything above.
- Produces: a repository whose status line and progress log are true.

- [ ] **Step 1: Write the check.** Two searches: `git grep -n "stage 0 (foundations) is finished" README.md` and `git grep -n -e "- \[ \] \*\*0\." docs/plan.md`.
- [ ] **Step 2: Run it and see it fail** — the first prints nothing; the second prints every stage 0 task still unticked (it should print only 0.9).
- [ ] **Step 3: Update the documents.**
  1. `README.md`: replace the two-line status with `**Status:** stage 0 (foundations) is finished: the checks run on every push and an empty app has been built for the Mac. Stage 1 (the encrypted vault) is next. `docs/progress.md` has the latest.` If the owner has not yet opened the app, say "is finished except for the owner's test of the Mac build" instead.
  2. `docs/progress.md`: append an entry in the form of the existing one, headed with the date and "Stage 0 finished". It must hold: what was finished, task by task; **how long the stage took** (sessions and rough hours per task, and total), so the owner can judge the rest; every dependency change (each lock file: packages added with versions; every version moved back for the 14-day rule; "nothing touches keys or the network yet"); every warning `cargo audit` printed; what is still unconfirmed (the container; anything on the Mac that the run did not prove); what the owner reported in 0.8; what comes next (`docs/plans/stage-1-vault.md`, task 1.1).
  3. `docs/plans/stage-1-vault.md`, the paragraph "Assumed from stage 0": stage 0 does not create `crates/core/src/error.rs` and neither binary uses `clap` yet (Problems, 9). Change that sentence to say so, so that stage 1 creates the file and adds the library.
  4. Tick 0.9 in `docs/plan.md` and every step in this file.
- [ ] **Step 4: Run it and see it pass** — the first search prints the status line, the second prints nothing; `just ci` passes.
- [ ] **Step 5: Commit** — `git add README.md docs/progress.md docs/plan.md docs/plans/stage-0-foundations.md docs/plans/stage-1-vault.md` and `git commit -m "Close stage 0: status, progress entry, time taken"`, then `git push`.

## Decisions made in this plan

Each is written so it can be copied into the decision note named in brackets, with the date it is written.

- **D1 [0002].** `croesus --version` is parsed by hand; an argument-parsing library arrives with the first real subcommands in stage 1. Why: one flag does not justify some fifteen extra locked packages in the first lock.
- **D2 [0002].** Workspace: resolver `3`, edition 2024, version `0.0.0` for every crate, `publish = false`, no `license` field, and `unsafe_code = "deny"` for the whole workspace, so any place that needs it must carry a visible `#[allow(unsafe_code)]`. `crates/app` is a member but not a default member.
- **D3 [0002].** The build commit: `CROESUS_COMMIT` wins, then `git rev-parse --short=12 HEAD`, then `unknown`; the build script reruns when `<git dir>/HEAD` or `<git dir>/logs/HEAD` changes; the value reaches the code as `CROESUS_BUILD_COMMIT`. Why `logs/HEAD`: `HEAD` itself does not change on an ordinary commit.
- **D4 [0003].** The 14-day rule covers every version in `Cargo.lock`, not only the ones named in `Cargo.toml`, and is enforced by `scripts/check-lock-age.sh` from publication times in the crates.io index. An exception is a line in `docs/decisions/young-versions.txt` pointing at a note, and is for security fixes only. `just guards` runs `scripts/test-guards.sh` first, so a guard that has stopped working fails the push. Considered: cargo's own publish-time option (still unstable in 1.97); checking only direct dependencies (leaves most of the lock unchecked).
- **D5 [0004].** For the interface the same rule is pnpm's `minimum-release-age=20160`, which refuses young versions at install time, direct or not. Install scripts are off through `ignore-scripts=true`.
- **D6 [0005].** `just lint` runs clippy over the whole workspace including `croesus-app`, because `just ci` does not build the app; `lint` therefore builds the interface bundle first.
- **D7 [0005].** New target `just smoke-app`; the shell prints `croesus-app: page loaded <address>` when a page has loaded, so the smoke run proves the bundled page loaded and not just that a window stayed up. `docs/plan.md` 5.2 gains the row.
- **D8 [0005].** The app is built by the Tauri command-line tool (`@tauri-apps/cli` 2.13.0, run as `ui/node_modules/.bin/tauri` with `TAURI_APP_PATH=crates/app` and `-- --locked`) on both systems. `bundle.active` stays false; the Mac build asks for the bundle with `--bundles app`.
- **D9 [0005].** Content policy exactly `default-src 'self'`, tighter than the earlier check's. The one capability file is named in `tauri.conf.json` and has an empty permission list. No `$schema` line, no `version` field, default `tauri` features, `crates/app/gen/` ignored. Stage 3 must widen the policy by exactly what calling commands needs, with a note.
- **D10 [0005].** The placeholder icon is one flat colour, drawn by a short Node script kept in `scripts/`, so no picture of unknown origin enters the repository. Stage 3 replaces it.
- **D11 [0009].** The Mac build is universal (Apple and Intel chips), minimum macOS 11.0, signed without a certificate, on the named machine `macos-26`. Why universal: the owner's Mac model is not known yet (owner question 4).
- **D12 [0006].** `check-no-real-data.sh` also looks at files not yet committed, compares extensions without regard to case, and expects one manifest line per file. `fixtures/README.md` is written by the generator so that "every file under `fixtures/`" holds without exception.
- **D13 [0006].** `check-decision-note.sh` compares the base with the working tree, takes the base from its argument, then `CROESUS_BASE`, then `HEAD~1`, when the base is not a commit it can see compares with where the branch left `origin/$CROESUS_DEFAULT_BRANCH` and fails if it cannot find that point (changed while building 0.5b; see note 0006), counts only `docs/decisions/NNNN-*.md` as a note, and turns rename detection off.
- **D14 [0006].** `check-net-boundary.sh` also fails when `croesus-core` or `croesus-cli` depends on `tauri`, `tauri-build`, `wry` or `tao` (plan 5.1: "No Tauri, no window code").
- **D15 [0006].** `cargo audit` fails on vulnerabilities and not on warnings; warnings are copied into the progress log. `cargo deny`: withdrawn versions are refused, several versions of one crate are allowed, wildcard requirements are refused except for the workspace's own path crates, crates come only from crates.io, and the workspace's own unpublished crates are exempt from the licence check.
- **D16 [0007].** Generator: SplitMix64, a multiply-and-shift bounded draw, one stream per file seeded from `SEED` and the FNV-1a hash of the file's path, so adding a file never changes another. Seed `0x0043_524F_4553_5553`. Name tables and the sample file as in task 0.6. No dependency but `sha2`; JSON written as text. Flags parsed by hand.
- **D17 [0008].** The Linux workflow uses the build machine's own Node 22 and rustup, installs pnpm with `npm install --global pnpm@10.28.0`, and uses one outside step, `actions/checkout`. Action publication dates are taken from the tagged commit's date.
- **D18 [0002, added as a dated line in task 0.2].** The container is described with a stock Ubuntu 24.04 image and two stock features and runs `scripts/setup-linux.sh`; it is marked unconfirmed, with tags to be replaced by digests by whoever first opens it.
- **D19 [0009].** The chip family and the macOS major version from the owner's answer are written into the repository only if the owner says yes to that; nothing else about the machine ever is. With a yes, `docs/design.md` section 4 gains the two facts, so `AGENTS.md` rule 6 still holds.
- **D20 [progress log].** While a date blocks task 0.4, the tasks that do not need the app go first, in the order of the "Order" point at the top: 0.5a, 0.5b, 0.6, 0.5d and 0.7.

## Problems found in the design or roadmap

1. **`docs/plan.md` section 4: "**Lockable from 2026-12-12** under the 14-day rule"**, and section 1: "A new version is adopted only after it has been public for 14 days". Neither says whether the rule covers dependencies of dependencies, and no task enforces it. If it does cover them (this plan assumes so), the shell cannot be locked on 2026-12-12: `tauri` 2.13.0 needs `pin-project-lite`, whose only available 0.2 version was published 2026-12-02T16:29:14Z. The earliest fully compliant lock is 2026-12-16T16:29:14Z.
2. **`docs/plan.md` task 0.3: "the bundle check finds no outside address beyond the allowed inert strings"**, but `scripts/check-ui-bundle.sh` is listed under task 0.5. This plan builds it in 0.3.
3. **Design 9.8: "The app shows the commit it was built from."** No roadmap task puts it in the window. Stage 0 supplies `build_info()` and `croesus --version`; showing it needs a command, so it belongs in stage 3 (3.2 or 3.7) and should be added there.
4. **Design 10.4: "Stage 0 delivers `scripts/setup-linux.sh` and `.devcontainer/` that set this up, containing only commands that were run and seen to work."** The cloud build machine has no container runtime, so the container file cannot meet this until someone opens it elsewhere. It is delivered marked unconfirmed, with tags instead of digests, which also falls short of "Build steps are pinned to exact revisions".
5. **`docs/plan.md` 5.2: "`just ci` | `lint`, `test`, `guards`, `audit`, `fixtures-check`: what runs on every push".** Nothing on every push builds or starts the app; a change that breaks the window is found only by `just lint` (it compiles the shell) or at the next Mac build. Adding `just build-app` and `just smoke-app` to the push workflow would close this at the cost of a few minutes per push. Left as the roadmap has it.
6. **`docs/plan.md` task 0.4: "a smoke run under a virtual display stays up for ten seconds"** names no target, and staying up does not show that the page loaded. This plan adds `just smoke-app` and the page-loaded line (D7).
7. **`docs/plan.md` section 1: "`just` targets are the only way anything is run"** cannot hold for the scripts that install `just`, or for reading workflow results. The exceptions are listed under "Used by every task".
8. **`docs/owner-answers.md`: "give these answers in the conversation with your coding tool and leave the Answer column empty".** The owner's Mac chip and macOS version, learned in 0.8, are needed again in 3.13 and 7.3 by a builder who has only the repository. This plan records the chip family and macOS major version in the progress log (D19); the owner should confirm that is acceptable in a public repository.
9. **`docs/plans/stage-1-vault.md`: "`crates/core/src/error.rs` has `Error`, `Result` and `code()` in the section 5.3 shape … `croesus-fixturegen` and `croesus` use `clap`."** Stage 0 as the roadmap lists it creates neither: section 5.3 names no stage for `error.rs`, there is no failure in stage 0 for it to describe, and each binary has one flag. Task 0.9 corrects the sentence; stage 1 creates the file and adds the library.
10. **Reading other repositories' release data.** From the cloud machine `gh api` answers only for this repository, so action release dates in this plan are the dates of the tagged commits read with `git`, not GitHub's release dates.
11. **Starting the Mac build by hand** works only while the workflow file is on the default branch. Today the working branch is the default branch (`AGENTS.md`); if the owner renames or changes it, the Mac build stops being startable from a side branch.
12. **The checksum.** Design 9.8 has the app published "with its checksum", but no step tells the owner to compare it, and a non-programmer cannot easily do so. For the empty stage 0 app it does not matter; stage 3's release checklist (3.13) should say who checks it and how.

## Self-review

| Requirement (design section) | Task |
|---|---|
| 9.8 Mac build service builds from a named commit and publishes with a checksum; the owner downloads and approves it in macOS settings | 0.8 (steps 3 and 7) |
| 9.8 Mac builds on demand and for releases, not on every push; workflows have read-only access | 0.8 (hand start, `v*` tags); 0.7 and 0.8 (`permissions: contents: read`) |
| 9.8 The app shows the commit it was built from | 0.1a (`build_info`, `croesus --version`); in the window: stage 3 (Problems, 3) |
| 9.8 Building on the owner's Mac remains possible | 0.2 (`setup-mac.sh`), 0.8 fallback |
| 9.8 Exact versions committed; installs refuse to change them; install scripts off | 0.1a (`--locked`), 0.3 (`--frozen-lockfile`, `.npmrc`), 0.4 |
| 9.8 Build steps pinned to exact revisions | 0.7, 0.8 |
| 9.8 A note for every change to locked versions; tripwire on host list, permissions, vault and network modules, workflows | 0.5b |
| 9.8 Two weeks before adopting a version | 0.1b (crates), 0.3 (interface), 0.7 and 0.8 (actions, by date) |
| 9.8 Dependency changes listed for the owner; key and network code called out | 0.9 step 3 |
| 9.8 Audits for vulnerabilities and licences on every push | 0.5d, 0.7 |
| 9.8 Bundled database source checked; a vault crosses Linux and Mac | Stage 1 (1.5, 1.11) |
| 9.9 Rules 1 to 5 | `AGENTS.md` (exists); enforced in part by 0.5a |
| 9.9 Invented data from a generator; every file under `fixtures/` reproducible or listed; checks regenerate and compare | 0.6, 0.5a (`just fixtures-check`) |
| 9.9 Layout sample; safe diagnostic; receipt text with every value regenerated | Stage 2 (2.14); stage 7 |
| 9.9 Debug builds open only invented vaults | Stage 1 (1.6), stage 3 |
| 10.1 core without the window toolkit; cli; thin shell; interface | 0.1a, 0.3, 0.4; kept so by 0.5c |
| 10.1 ocr-helper; test server | Stage 7; stage 3 (3.2) |
| 10.2 Repository layout | 0.1a to 0.7 create their parts; `data/`, `ocr-helper/` in later stages |
| 10.3 Technology, exact versions locked | Tech Stack; 0.1a, 0.3, 0.4; other libraries in the stages that use them |
| 10.4 `scripts/setup-linux.sh` and `.devcontainer/` | 0.2 (container unconfirmed; Problems, 4) |
| 13 `AGENTS.md`, `CLAUDE.md`, `docs/plan.md`, `docs/progress.md`, `docs/owner-answers.md` | Exist; 0.9 appends the progress entry |
| 13 `justfile` targets are the only way anything is run | 0.1a and every task that adds a target |
| 13 Checks on every push on Linux; Mac job on demand and for releases | 0.7; 0.8 |
| 13 Owner's hands-on results recorded in the progress log | 0.8 step 8, 0.9 |
| 14 Unit level on Linux and Mac; Mac build | `just test` in 0.7 and 0.8; 0.8 |
| 14 Network policy; interface browser tests | 0.3 bundle check and 0.5c now; sealed-network run 3.10; browser tests 3.11 |
| 14 No plaintext on disk (marker search) | Markers from 0.6; searches from stage 1 (1.11) |
| 14 Hands-on at the owner's Mac | 0.8 (empty window); 3.13 |
| 14 Sample files, published examples, storage, connectors, malformed input | Stages 1 to 8 |
| 15 Check 3: a downloaded, unsigned app opens after approval | 0.8 |

- Forbidden phrases found: none (searched for the five the plan format bans).
- Names checked against `docs/plan.md` section 5: crate and binary names, bundle identifier and product name (5.1); every `just` target (5.2), with one addition, `smoke-app`, and one private helper, `ui-build`; routing number, IBAN prefix, card endings, marker form and manifest contents (5.7).
- Each Review Focus test is present in its task: 0.8 steps `Check the bundle` and `Start it once`; 0.1b `age-too-young`, `age-exception-without-its-note`, `age-version-missing-from-index`; 0.5a four `real-data-…` cases; 0.5b four `decision-…` cases; 0.5c two `net-…` cases.
- Line count: 1092.
