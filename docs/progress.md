# Progress log

Append-only. Newest entry at the bottom. Whoever stops work adds an entry:
what was finished, what is half done, what comes next, what the owner needs to
do, and any dependency that changed. Never put real financial data, bank
names, account details or secrets here; this repository is public.

---

## 2026-12-11 — Design approved, build roadmap written

**Who:** the planning session (no app code written).

**Finished**

- `docs/design.md`: the design, reviewed three times and approved by the owner
  on 2026-12-11 when they asked for the build plan.
- `docs/plan.md`: the roadmap for all ten stages, the contracts between
  stages, the toolchain that was checked, and the list of facts still to confirm.
- Step-by-step plans for stages 0 to 2 (`docs/plans/`) are being drafted and
  reviewed; they are not in the repository yet. Do not start building until
  this entry is followed by one saying they are in.
- `AGENTS.md`, `docs/handoff-prompt.md`, `docs/decisions/`.
- Toolchain check on Ubuntu 24.04 (details in `docs/decisions/0001`): the Linux
  packages install; an empty Tauri 2.13.0 window builds and runs on a virtual
  display; the encrypted database, key wrapping and file encryption behave as
  the design requires on the versions in `docs/plan.md` section 4; the
  interface skeleton installs, type-checks, builds and passes a test.

**Not done, not checked**

- No app code exists. The throwaway check projects were not kept.
- Nothing has been run on a Mac. Whether a downloaded, unsigned build opens on
  the owner's Mac (design check 3) is unknown until stage 0 task 0.8.
- The step-by-step plans have been reviewed but never executed. Expect to
  correct them as you go, with decision notes.
- The facts in `docs/plan.md` section 8 are still unconfirmed.

**Open with the owner** (the build proceeds on the stated fallbacks)

- Where they live most of the year: assumed the United States until stage 4.
- Whether to switch on the US bank connection given what its data provider
  holds: it is built in stage 4 either way and stays off until they decide.
- Whether they want investment tracking (stage 9): not built unless they say so.
- The repository is public. Recommended: make it private before any bank
  names are written into `docs/owner-answers.md`. If it is made private, do
  check 17 (Mac build allowance) before relying on Mac builds.

**Next**

- `docs/plans/stage-0-foundations.md`, task 0.1. Tauri 2.13.0 may be locked
  from 2026-12-12 under the 14-day rule.

**Dependencies changed:** none (nothing is locked yet).

---

## 2026-12-16 — Stage 0 built and reviewed; waiting for the owner's Mac test

**Who:** a Claude cloud session (Linux build machine; Mac work on GitHub's
Mac machines). The plans for stages 0 to 2 went into the repository on
2026-12-11 (commit 3ae3e26), which the entry above was waiting for.

**Finished** (each task has its own commit; `git log` shows them)

- 0.1a workspace, `croesus --version`, the `just` targets; 0.1b the 14-day
  guard on both lock files and the guard self-test (`just guards`); 0.2 the
  Linux setup script and the build container; 0.3 the interface skeleton,
  the bundle check and the pin check; 0.5a the real-data guard and its
  commit hook; 0.5b the decision-note guard; 0.6 the invented-data
  generator; 0.5d the dependency audit; 0.7 the checks on every push (and
  the container, pinned by digest after its first green run); 0.4 the bare
  app shell (no commands, strict content policy, nothing bundled from
  outside); 0.5c the network-boundary guard; 0.8 steps 1 to 6, the Mac build
  workflow.
- An independent review of stage 0 (eight reviewers, every finding checked
  by a second one) found 41 problems, 11 of them serious, mostly ways round
  the guards. All are fixed; note 0006's last section lists each change, and
  each fix has a harness case that failed before it. `just ci` passes.
- The first Mac build (run 49848237734, commit c011ad2) was green at the
  first attempt: a universal app, signed ad hoc, whose Apple-chip and Intel
  halves each opened the page (note 0009).

**Half done**

- 0.8 steps 7 and 8: the owner opens the downloaded build on their Mac and
  reports back. 0.8 is ticked only after that.
- 0.9 (close the stage) waits for 0.8.

**How long it took.** Every stage 0 task had been tried once in a throwaway
copy while the plan was written (2026-12-11), so on 2026-12-16 most tasks
took minutes to redo and commit. The app shell waited for the 14-day rule
until 2026-12-16T16:29:14Z. Roughly: tasks 0.1a to 0.7, one to two hours
together; 0.4 and 0.5c, under an hour; 0.8 workflow and first Mac run,
about half an hour; the review and its fixes, about three hours. One
session in all, about six hours. These are rough guesses, not measurements.

**Next**

- Stage 1, `docs/plans/stage-1-vault.md`, from task 1.1a. Task 1.1b needs
  the EFF word list (below); work goes on with 1.2 and later while waiting.
- Then the stage 2 plan's review findings (two blockers: deferred-debit card
  settlements counted twice from the second month; the layout-sample tool
  copying some values unchanged), then stage 2.

**Owner, please** (none of this blocks the build)

- Open the Mac build and report what you see (the steps are in the
  conversation).
- Say whether the chip family and macOS major version may be written into
  this public repository (D19). Until you say yes they stay out.
- Get the EFF long word list for stage 1, or allow `www.eff.org` on the
  build machine.

**Dependencies changed** (nothing touches keys or the network yet)

- Rust, direct: `sha2` =0.11.1 (generator), `tauri` =2.13.0 and
  `tauri-build` =2.8.0 (app shell only). `Cargo.lock` holds 409 packages
  (405 from crates.io). 36 versions were moved back for the 14-day rule;
  note 0005 lists each with its old and new version. One young version is
  excepted as a security fix: `serde_json` 1.0.157 (RUSTSEC-2026-0649,
  -0650, -0659; note 0005).
- Interface (`ui/pnpm-lock.yaml`): react and react-dom 19.3.1; build and
  test tools @tauri-apps/cli 2.13.0, @testing-library/react 16.3.3,
  @types/react 19.3.3, @types/react-dom 19.3.0, @vitejs/plugin-react 6.3.0,
  jsdom 27.4.0, typescript 7.0.2, vite 8.4.0, vitest 5.1.2 (note 0004).
- Build tools: just 1.21.0, cargo-deny 0.22.0, cargo-audit 0.23.0, pnpm
  10.28.0, @devcontainers/cli 0.91.0 (container check only).
- `cargo audit` warning: `chrono` is unmaintained (RUSTSEC-2026-0543), deep
  in the window toolkit's graph; no fixed version exists. `cargo deny`
  reports it only for crates we name directly, so it does not fail.

## 2026-12-17 — The owner's Mac: building on their own Mac

**Finished**

- Task 0.8. The owner tried the download from Mac run 49848237734 (commit
  c011ad2): it did not open, and System Settings showed no "Open Anyway"
  button. Owner's Mac: answered in the conversation, not recorded (public
  repository). Nothing was done to get around macOS's check. Of the two
  fallbacks (design section 15, check 3), the owner chose to build on their
  own Mac (note 0009).
- `docs/build-on-my-mac.md`: the owner's steps. A one-time setup in a
  separate standard account, "Croesus Build", so that package build code
  never runs where the vault will live. Then one command per version,
  `just mac-app`, which leaves the app in `/Users/Shared/Croesus.app` for
  the owner to copy into Applications.
- `scripts/setup-mac.sh` now works without an administrator account, and
  the Mac workflow builds with `just mac-app` (note 0009).

**Half done**

- Stage 1 task 1.12 (security review) is being finished in parallel; its
  entry follows when it closes.

**Next**

- Task 0.9 closes stage 0 when the owner reports that their own build
  opened.

**Owner, please**

- Follow `docs/build-on-my-mac.md` when you have about an hour, and say
  whether the window opened. Nothing else waits on it until stage 3.

**Dependencies changed**

- None. The owner's machine gets the same versions as GitHub's Mac
  machine: just 1.21.0, pnpm 10.28.0, Node 22 and the Rust toolchain named
  in `rust-toolchain.toml`.
