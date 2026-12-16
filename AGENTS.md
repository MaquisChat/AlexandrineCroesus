# Instructions for whoever builds Croesus

This file is for any coding tool or person working in this repository. It is
the single source of working rules. If your tool reads a differently named
instruction file, make that file a one-line pointer to this one; do not copy
the rules.

Croesus is a single-user Mac app that keeps one person's US and French money
encrypted on their own machine and shows it visually. The design is finished
and approved. The build plan is written. Check `docs/progress.md` for how far
the build has got.

## Read in this order

1. This file, all of it.
2. `docs/design.md` — what is being built and why. It is the specification.
3. `docs/plan.md` — the ten stages, the contracts between them, and the tasks.
4. `docs/progress.md` — the last three entries: where work stopped and what is next.
5. The current stage's step-by-step plan under `docs/plans/`.
6. `docs/owner-answers.md` — what the owner has and has not answered.

## Rules that are never broken

1. **No real data, anywhere on the build side.** Never put real financial
   data, real bank or card exports, real credit reports, real receipts, real
   account or card numbers, real passwords, tokens or keys into this
   repository, a test file, a log, a commit message, a decision note, a
   progress entry, or the conversation with your tool. This repository is
   **public**.
2. **Invented data only.** Tests and development run on data written by
   `croesus-fixturegen` and on the bank services' own test modes.
   Development builds, the test server and all tests open only vaults marked
   as invented.
3. **If the owner pastes something real into the conversation:** do not copy
   it into any file, say plainly that it should not be shared this way, and
   point them to the two safe routes: the layout-sample tool and the safe
   diagnostic (`docs/design.md` section 9.9).
4. **Real bank connections are made only by the owner, on their Mac, inside
   the app.** The only credentials that may exist on a build machine are
   SimpleFIN's public demo token and a throwaway key for an Enable Banking
   test application.
5. **Do not run a coding tool under the owner's own Mac account** where their
   real vault lives.
6. **Nothing about the owner goes into the repository** beyond what
   `docs/design.md` section 4 already says. Bank names are written into
   `docs/owner-answers.md` only once the repository is private; until then
   they stay in the conversation.
7. **Do not weaken a security setting to make a test pass or run faster.**
   There is no reduced key-stretching path, no "test mode" that skips
   encryption, no switch that turns the network policy off.
8. **Secrets never go in environment variables, configuration files, setup
   scripts or logs.**

## How to work

- **One task at a time, in order, test first.** Write the failing test, see it
  fail, write the code, see it pass, commit. Tick the step. Tick the task in
  `docs/plan.md` when its "done when" is true.
- **Run things only through `just`.** If something needs running that has no
  target, add the target. `just ci` is what runs on every push; it must pass
  before you push.
- **Follow the plan, and fix it when it is wrong.** If a step cannot work as
  written, change the plan in the same commit as the code and add a decision
  note. Do not quietly do something else.
- **Stages 3 and later have no step-by-step plan yet.** Write
  `docs/plans/stage-N-<name>.md` in the same format as the existing ones before
  writing that stage's code (`docs/plan.md` section 2).
- **Decision notes.** Any change to locked versions (`Cargo.lock`,
  `ui/pnpm-lock.yaml`, `rust-toolchain.toml`), the install, audit and lint
  settings, the `justfile`, the build workflows and setup scripts, the guards
  themselves, the interface's permissions, or the vault and network code
  needs a short dated note in `docs/decisions/` in the same push. So does
  every choice the design left to the builder. The checks fail without one.
  `docs/decisions/README.md` lists every watched file.
- **Versions.** Lock exact versions. Take a new version only when it has been
  public for 14 days, unless it fixes a security problem. `just guards`
  enforces this on both lock files and prints the command that moves a crate
  back. List every dependency change in the progress log, and call out
  anything added to the vault or network code.
- **Facts about the outside world** (a bank service's behaviour, a legal
  figure, a file layout) come from a primary source read at the time, never
  from memory. `docs/plan.md` section 8 lists the ones still to confirm.
- **Error messages and logs** carry codes, field names and row numbers; never
  amounts, descriptions, merchants or secrets.
- **Commits** are small and say what changed. No pull request unless the owner
  asks for one.

## Starting a session

1. Read the files listed above.
2. Run `just setup`, then `just ci`. (Before stage 0 task 0.1 is done there is
   no `justfile`; start at that task.)
3. If `just ci` fails before you have changed anything, fix that first and
   record it in the progress log.
4. Say in a few sentences where the project stands and what you will do.

## Stopping a session

Whatever the reason for stopping:

1. Tick the finished steps and tasks.
2. Append an entry to `docs/progress.md`: what was finished, what is half
   done and in what state, what comes next, anything the owner needs to do,
   and any dependency that changed.
3. Commit and push.

A half-finished task is fine as long as the log says exactly where it stands
and `just ci` passes on what is pushed.

## Working with the owner

- The owner is not a programmer. Write to them in plain words: what you did,
  what you need, and exact steps for anything they must do.
- Tasks marked **[owner]** need them. Prepare everything else first, ask once,
  and carry on with other work while waiting.
- An unanswered question in `docs/owner-answers.md` does not block: use its
  stated fallback and note that in the progress log.
- **Network access.** If the build machine needs to reach a host it cannot
  reach, ask the owner before doing anything else about it, and say which
  host and why. Do not work around a refusal.
- The owner is the only person who runs the real app on the Mac. Give them a
  written checklist each time and record what they report in the progress log.

## Build machines

- **Linux does most of the work.** `scripts/setup-linux.sh` prepares an Ubuntu
  24.04 machine; `.devcontainer/` does the same in a container. Both arrive in
  stage 0. `docs/plan.md` section 4 lists what was checked and how.
- **The Mac parts** (packaging the app, lock hooks, text recognition) are built
  by the `mac-build` workflow on GitHub's Mac machines, started by hand. No
  coding tool runs the real app.
- **A cloud environment for Claude** named `alexandrinecroesus` exists: package
  registries plus a short list of documentation sites, no secrets. Its setup
  script installs the Linux packages and audit tools listed in `docs/plan.md`
  section 4 (saved 2026-12-11; each command was run by hand first, but the
  script has not yet been seen to run at the start of a fresh session). It is
  one example of a build machine, not a requirement.
- On a machine whose browser-test tool ships its own browser and cannot
  download another, lock the test tool to the machine's version
  (`docs/plan.md` section 4).

## Git

- The default branch is currently `claude/compassionate-pascal-fk31sr`,
  because it was the first branch pushed. Nothing depends on the name; the
  owner may rename it.
- Work on the branch your tool or the owner assigns. If none is assigned, work
  on the default branch.
- Never rewrite history that has been pushed.

## Where things are

`docs/plan.md` section 3 has the full map. In short: `crates/core` holds every
rule and all storage and network code; `crates/cli`, `crates/app` and
`crates/testserver` are thin layers over it; `ui/` is the interface;
`crates/fixturegen` writes everything under `fixtures/`; `data/` holds
parameters, categories and import profiles; `scripts/` holds setup and checks.
