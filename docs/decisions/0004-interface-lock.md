# 0004 — The interface skeleton and its lock file

- **Date:** 2026-12-16
- **Stage and task:** 0.3
- **Status:** decided

## What was decided

The interface is a one-page React app built with Vite and tested with Vitest.
`ui/package.json` names every package at one exact version. `ui/.npmrc` holds
two lines:

- `ignore-scripts=true`: no package may run its own install script.
- `minimum-release-age=20160`: pnpm refuses any version younger than 14 days
  (in minutes), direct or indirect, when it resolves versions.

`scripts/check-pins.sh` fails if either line goes missing, if any version in
`ui/package.json` is a range, or if the release-age rule is set anywhere else
(for example an exclusion list). `scripts/check-lock-age.sh` (note 0003)
checks the lock itself, so a lock written with pnpm's rule switched off still
fails. `scripts/check-ui-bundle.sh` fails if the built bundle holds any web
address other than five inert strings: four XML namespaces and React's
error-page prefix.

Direct packages, with the publication time the npm registry gives:

| Package | Version | Published |
|---|---|---|
| react | 19.3.1 | 2026-10-14 |
| react-dom | 19.3.1 | 2026-10-14 |
| @testing-library/react | 16.3.3 | 2026-08-27 |
| @types/react | 19.3.3 | 2026-11-25 |
| @types/react-dom | 19.3.0 | 2026-09-09 |
| @vitejs/plugin-react | 6.3.0 | 2026-11-09 |
| jsdom | 27.4.0 | 2025-12-26 |
| typescript | 7.0.2 | 2026-07-08 |
| vite | 8.4.0 | 2026-11-26 |
| vitest | 5.1.2 | 2026-11-25 |

`@types/react` and `@types/react-dom` are not in `docs/plan.md` section 4: the
type check needs them. The lock holds 149 packages in all; the youngest was
published 2026-11-30, before the cutoff of 2026-12-02. `just lock-report`
lists them all.

## Why

pnpm is the package manager named in the design. The two `.npmrc` settings
close the two usual routes for a poisoned package: code that runs on install,
and a version so new that nobody has looked at it yet.

## What else was considered

- Leaving the rule to pnpm alone: a lock written with the rule off would pass.

## What changes because of it

`just setup` installs with `--frozen-lockfile`, so an install never changes the
lock. Nothing here touches keys or the network.
