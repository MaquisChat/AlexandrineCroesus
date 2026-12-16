# Decision notes

Short, dated notes that record a choice so the next person does not have to
rediscover it or guess why.

## When a note is required

The automated checks fail if any of these change without a note added or
changed in the same push:

- locked versions: `Cargo.lock`, `ui/pnpm-lock.yaml`, `rust-toolchain.toml`;
- `deny.toml`;
- anything under `.github/workflows/`;
- the interface's permissions: `crates/app/tauri.conf.json`, `crates/app/capabilities/`;
- the vault and network code: `crates/core/src/vault/`, `crates/core/src/net/`.

Also write one when you:

- make a choice the design left to the builder (`docs/design.md` section 18);
- depart from `docs/design.md` or `docs/plan.md`;
- confirm or correct one of the facts in `docs/plan.md` section 8;
- adopt a library the design marked "not verified";
- take a version younger than 14 days because it fixes a security problem.

## Young versions

A version younger than 14 days fails `just guards` (`scripts/check-lock-age.sh`).
The only exception is a security fix: add a line to
`docs/decisions/young-versions.txt`, in the form
`<cargo|npm> <package> <version> <NNNN>`, where `NNNN` is the number of a note
that names the advisory it fixes. A line without its note does not count.
A withdrawn version whose only replacement is younger than 14 days is handled
the same way, with a note that says "withdrawn".

## Format

File name: `NNNN-short-name.md`, numbered in order. Keep it to a page.

```markdown
# NNNN — Title

- **Date:** YYYY-MM-DD
- **Stage and task:** e.g. 1.5
- **Status:** decided | replaced by NNNN

## What was decided
One or two sentences.

## Why
The reason, and what was checked. Link the primary source for any outside fact
and give the date it was read.

## What else was considered
One line each.

## What changes because of it
Files, versions, anything the owner will notice.
```

For a dependency change, list each package with its old and new version and
its publication date, and say whether it touches the vault or network code.

Never put real financial data, bank names, account details or secrets in a note.
