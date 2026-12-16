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

## Why

The guards exist because the repository is public and the rules in
`AGENTS.md` depend on people remembering them. A guard that can be changed
silently protects little.

## What else was considered

- Falling back to `HEAD~1` when the base is unknown: on the first push of a
  new branch it would check only the last commit.

## What changes because of it

Changing a guard now needs a note in the same push.
