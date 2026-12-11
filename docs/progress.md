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
