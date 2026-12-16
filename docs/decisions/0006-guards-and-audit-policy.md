# 0006 — What the guards check, and the audit policy

- **Date:** 2026-12-16
- **Stage and task:** 0.5a, 0.5b, 0.5c, 0.5d
- **Status:** decided

## What was decided

**Real data (`scripts/check-no-real-data.sh`, task 0.5a).** It looks at
tracked files and at files not yet committed, compares extensions without
regard to case, and refuses `csv ofx qfx qif pdf eml mbox xls xlsx heic jpg
jpeg` outside `fixtures/`, and `png` outside `crates/app/icons/` and
`docs/screens/`. Every file under `fixtures/` must be listed in
`fixtures/manifest.json` with its SHA-256, one line per file. The same check
runs before every commit through `scripts/hooks/pre-commit`, which `just setup`
switches on (`git config core.hooksPath scripts/hooks`), so a real export
dropped into the tree is refused before it can reach the public repository.

**Decision notes (`scripts/check-decision-note.sh`, task 0.5b).** It compares
a base revision with the working tree, so committed and uncommitted changes
both count, with rename detection off so a file moved out of a watched folder
still counts. The base is its argument, else `CROESUS_BASE`, else `HEAD~1`.
When the base is not a commit it can see (GitHub's all-zero "before" on the
first push of a branch, or a branch that was replaced), it compares with the
point where the branch left `origin/$CROESUS_DEFAULT_BRANCH`; if it cannot
find that point it fails rather than look at less. Only
`docs/decisions/NNNN-*.md` counts as a note.

Watched files: `Cargo.lock`, `ui/pnpm-lock.yaml`, `ui/.npmrc`,
`rust-toolchain.toml`, `deny.toml`, `.github/workflows/`, `.devcontainer/`,
`crates/app/tauri.conf.json`, `crates/app/capabilities/`,
`crates/core/src/vault/`, `crates/core/src/net/`, and the guards themselves
(`scripts/check-*.sh`, `scripts/test-guards.sh`, `scripts/hooks/`). The last
three and `.devcontainer/` go beyond `docs/plan.md` section 1: weakening a
guard, or changing what the build container installs, should leave a trace
as much as changing a lock file does.

**Audit (`deny.toml` and `just audit`, task 0.5d).** `just audit` runs
`cargo deny --locked check` and then `cargo audit`, and is part of `just ci`.

- *Advisories.* A known vulnerability fails both tools. A yanked (withdrawn)
  version fails. An advisory that a crate is unsound fails wherever the crate
  sits in the graph (`unsound = "all"`); one that a crate is unmaintained fails
  only for crates the workspace names directly (`unmaintained = "workspace"`),
  because an unmaintained crate deep in Tauri's graph is not ours to replace.
  `cargo audit` fails on vulnerabilities, not on warnings; each warning it
  prints is copied into the progress log. On 2026-12-16 it printed none.
- *Licences.* Only `MIT` and `Apache-2.0` are allowed, because those are the
  only ones the lock uses: every one of its ten outside crates (sha2,
  block-buffer, cfg-if, const-oid, cpufeatures, crypto-common, digest,
  hybrid-array, libc, typenum) offers both. The plan listed five more
  (`Apache-2.0 WITH LLVM-exception`, `BSD-3-Clause`, `MPL-2.0`, `Unicode-3.0`,
  `Zlib`) for the app shell's graph; each is added, with the crates that need
  it, when task 0.4 brings that graph in. (Done the same day: note 0005.) The workspace's own crates are not
  published and are exempt.
- *Bans.* Ten networking crates are refused anywhere in the graph (reqwest,
  hyper, ureq, curl, isahc, attohttpc, surf, minreq, tungstenite,
  native-tls). Stage 4 lifts exactly one, with a note, for `core::net`.
  Wildcard version requirements are refused except for the workspace's own
  path crates. Several versions of one crate are allowed.
- *Sources.* Crates come only from crates.io; no other registry, no git.
- *Targets.* The graph is judged for Linux x86-64 and both kinds of Mac.

The guard harness proves the ban list three ways: the real `deny.toml` passes
on a clean invented workspace, passes with an invented crate that is not
banned, and fails with an invented crate called `ureq`.

## Why

The guards exist because the repository is public and the rules in
`AGENTS.md` depend on people remembering them. A guard that can be changed
silently protects little.

## What else was considered

- Falling back to `HEAD~1` when the base is unknown: on the first push of a
  new branch it would check only the last commit.
- Keeping the plan's seven-licence list now: an allowance nothing uses is a
  door left open for the next crate, and cargo-deny warns about it.
- `unmaintained = "all"`: it would fail the build on advisories about crates
  deep in the window toolkit's graph that no one here can replace.

## What changes because of it

Changing a guard now needs a note in the same push.
