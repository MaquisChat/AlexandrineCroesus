# 0008 — Checks on every push, and the container check

- **Date:** 2026-12-16
- **Stage and task:** 0.7
- **Status:** decided

## What was decided

**`ci` (`.github/workflows/ci.yml`)** runs on every push, on GitHub's
`ubuntu-24.04` machine, with read-only access to the repository. It:

1. checks out the whole history (`fetch-depth: 0`) without keeping the
   checkout's credentials, so the decision-note guard can see the commit
   before the push;
2. installs the Rust toolchain that `rust-toolchain.toml` names, with
   `rustup toolchain install`, and falls back to naming the channel, profile
   and components when the machine's rustup is too old to read the file;
3. installs pnpm with `npm install --global pnpm@10.28.0`, using the machine's
   own Node 22;
4. runs `scripts/setup-linux.sh`, `just setup` and `just ci`.

`CROESUS_BASE` is the commit before the push and `CROESUS_DEFAULT_BRANCH` the
repository's default branch, so on the first push of a new branch (when
GitHub's "before" is all zeros) the decision-note guard compares with where
the branch left the default branch.

**`devcontainer` (`.github/workflows/devcontainer.yml`)** is started by hand.
It installs `@devcontainers/cli` 0.91.0 (published 2026-11-20; no
dependencies and no install scripts, installed with `--ignore-scripts`),
builds `.devcontainer/` on a fresh machine, which runs `setup-linux.sh` and
`just setup` inside it, then runs `just ci` inside the container and prints
the image digests and tool versions. It exists because the container could
not be built end to end on the build machine: containers there reach the
network only through the session's proxy. Until it has run green,
`.devcontainer/` stays marked unconfirmed.

**The one outside step** in both workflows is `actions/checkout`, tag
`v7.0.1`, pinned to revision `3d3c42e5aac5ba805825da76410c181273ba90b1`
(read with `git ls-remote` on 2026-12-11 and again on 2026-12-16; the tag is
lightweight and points at a commit dated 2026-07-17). Action publication
dates are taken from the tagged commit's date.

**What the workflows rely on from GitHub's machine:** Ubuntu 24.04, Node 22
with npm, rustup, Docker (for `devcontainer` only), passwordless `sudo` (the
setup script uses it for `apt-get` and to put the audit tools in
`/usr/local/bin`), and network access to the Ubuntu archive, crates.io,
the npm registry and github.com.

## Why

`AGENTS.md` makes `just ci` the bar for every push; running it on GitHub
catches a push made from a machine where someone skipped it.

## What else was considered

- Caching Rust and pnpm downloads between runs: faster, but a cache is one
  more thing that can carry a stale or altered file into a run. Left out
  until runs are slow enough to matter.
- Running the checks in the container on every push: slower, and the
  container's tags are not pinned to digests yet.

## What changes because of it

Every push now shows a green or red mark on GitHub. Changing either workflow
needs a note.
