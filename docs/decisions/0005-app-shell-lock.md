# 0005 — The bare app shell and its lock

- **Date:** 2026-12-16
- **Stage and task:** 0.4
- **Status:** decided

## What was decided

**D6. Lint compiles the app.** `just lint` runs clippy over the whole
workspace, `croesus-app` included, because `just ci` does not build the app.
The shell embeds `ui/dist/`, so `lint` builds the interface bundle first.
`croesus-app` is a workspace member but not a default member, so `just test`
does not build it.

**D7. Smoke run.** New target `just smoke-app`. The shell prints
`croesus-app: page loaded <address>` each time a page finishes loading, so the
smoke run proves the bundled page loaded, not only that a window stayed up for
ten seconds on a virtual display.

**D8. How the app is built.** By the Tauri command-line tool
(`@tauri-apps/cli` 2.13.0, run as `ui/node_modules/.bin/tauri` with
`TAURI_APP_PATH=crates/app` and `-- --locked`) on both systems.
`bundle.active` stays false; the Mac build asks for the `.app` bundle with
`--bundles app`.

**D9. Content policy and permissions.** The content policy is exactly
`default-src 'self'`. The one capability file, `capabilities/main.json`, is
named in `tauri.conf.json` and has an empty permission list: the window may
call nothing. No `$schema` line, no `version` field, `tauri` with its default
features, `crates/app/gen/` ignored. Stage 3 widens the policy by exactly what
calling commands needs, with a note.

**D10. Placeholder icon.** One flat colour, 512 × 512 RGBA, drawn by
`scripts/make-placeholder-icon.mjs` (Node's own zlib, nothing else), so no
picture of unknown origin enters the repository. Stage 3 replaces it.

## Direct packages

| Package | Version | Published |
|---|---|---|
| tauri (crate) | 2.13.0 | 2026-11-28 |
| tauri-build (crate) | 2.8.0 | 2026-11-28 |
| @tauri-apps/cli (npm) | 2.13.0 | 2026-11-28 |

`Cargo.lock` went from 13 packages to 409 (396 new). `ui/pnpm-lock.yaml` went
from 149 entries to 161 (12 new: the command-line tool and its program for
each system, which arrive as optional packages; none has an install script,
and `ignore-scripts=true` would refuse one anyway).

## Versions moved back

Cargo first chose the newest version of everything. 36 versions were younger
than 14 days and were moved back with
`cargo update -p NAME@VERSION --precise OLDER`, as the 14-day guard suggested,
round by round until it suggested nothing more:

| Crate | Skipped | Published | Kept |
|---|---|---|---|
| android_system_properties | 0.1.7 | 2026-12-02 | 0.1.6 |
| autocfg | 1.5.2 | 2026-12-14 | 1.5.1 |
| brotli | 9.1.6 | 2026-12-16 | 9.1.3 |
| brotli-decompressor | 6.4.2 | 2026-12-04 | 6.4.1 |
| cc | 1.14.0 | 2026-12-11 | 1.12.0 |
| chrono | 0.4.46 | 2026-12-10 | 0.4.45 |
| combine | 4.6.10 | 2026-12-08 | 4.6.9 |
| cookie | 0.18.4 | 2026-12-11 | 0.18.3 |
| ctor | 1.0.15 | 2026-12-16 | 1.0.14 |
| erased-serde | 0.4.12 | 2026-12-15 | 0.4.11 |
| find-msvc-tools | 0.1.18 | 2026-12-11 | 0.1.16 |
| getrandom | 0.4.4 | 2026-12-07 | 0.4.3 |
| hyper | 1.13.1 | 2026-12-07 | 1.13.0 |
| hyper-util | 0.1.22 | 2026-12-09 | 0.1.21 |
| indexmap | 2.15.0 | 2026-12-12 | 2.14.2 |
| jiff | 1.1.1 | 2026-12-09 | 1.1.0 |
| jiff-core | 1.1.1 | 2026-12-09 | 1.1.0 |
| link-section | 0.19.5 | 2026-12-16 | 0.19.4 |
| memchr | 2.8.4 | 2026-12-06 | 2.8.3 |
| mio | 1.2.6 | 2026-12-11 | 1.2.5 |
| muda | 0.22.2 | 2026-12-05 | 0.22.0 |
| rustc-hash | 2.1.5 | 2026-12-15 | 2.1.3 |
| serde | 1.0.230 | 2026-12-08 | 1.0.228 (1.0.229 is withdrawn) |
| siphasher | 1.0.5 | 2026-12-10 | 1.0.4 |
| socket2 | 0.6.7 | 2026-12-11 | 0.6.5 |
| sync_wrapper | 1.0.3 | 2026-12-05 | 1.0.2 |
| tauri-codegen | 2.8.1 | 2026-12-12 | 2.8.0 |
| tauri-macros | 2.8.1 | 2026-12-12 | 2.8.0 |
| tauri-runtime | 2.13.1 | 2026-12-12 | 2.13.0 |
| tauri-utils | 2.11.1 | 2026-12-12 | 2.11.0 |
| tokio | 1.54.2 | 2026-12-11 | 1.54.1 |
| tracing | 0.1.45 | 2026-12-14 | 0.1.44 |
| tracing-core | 0.1.37 | 2026-12-11 | 0.1.36 |
| unicode-segmentation | 1.14.0 | 2026-12-08 | 1.13.3 |
| zlib-rs | 0.6.10 | 2026-12-15 | 0.6.9 |
| serde_json | 1.0.157 | 2026-12-07 | moved back to 1.0.154, then **returned to 1.0.157** (below) |

Where the guard suggested a version more than one step back (cc, find-msvc-tools,
rustc-hash, socket2), the versions in between were also too young.

## The one security exception: serde_json 1.0.157

After the moves, `cargo audit` found three vulnerabilities in serde_json
1.0.154, all published 2026-12-06:

- RUSTSEC-2026-0650: parsing a `Value` from untrusted input can overflow the
  stack (fixed in 1.0.157);
- RUSTSEC-2026-0649: deserializing `RawValue` from a map skips JSON validation
  (fixed in 1.0.157);
- RUSTSEC-2026-0659: deserializing `bool` in a map key can produce a non-UTF-8
  error message (fixed in 1.0.156).

serde_json 1.0.157 (published 2026-12-07) is the first version that fixes all
three, so it stays, listed in `docs/decisions/young-versions.txt` against this
note. The stage 1 plan already names this version for the same reason.

## What was waited for

`pin-project-lite` 0.2.19 was published 2026-12-02T16:29:14Z. Every earlier
0.2 version from 0.2.7 on is withdrawn, the crates that use it need at least
0.2.11, and it is in the graph on all three systems. It fixes no published
advisory, so no exception was written: the shell was committed only after
2026-12-16T16:29:14Z, when it turned 14 days old.

## Audit warnings

`cargo audit` prints one warning, not a failure: RUSTSEC-2026-0543, chrono is
unmaintained (no fixed version). chrono reaches us through Tauri, not through
a crate we name, so `deny.toml`'s `unmaintained = "workspace"` lets it pass.

## Licences added to `deny.toml`

The app's graph needs five licences beyond MIT and Apache-2.0. Each was read
in the licence file shipped with the crate before it was allowed:

| Licence | Needed by | What it asks |
|---|---|---|
| Apache-2.0 WITH LLVM-exception | target-lexicon | Apache 2.0 with fewer conditions on compiled output |
| BSD-3-Clause | alloc-no-stdlib, alloc-stdlib, brotli (with MIT) | keep the notice; do not use the authors' names to promote |
| MPL-2.0 | cssparser, cssparser-macros, dtoa-short, option-ext, selectors | changes to *those files* stay MPL-2.0 and are shared if they are given to others; the larger work (Croesus) keeps its own terms (sections 3.1 to 3.3) |
| Unicode-3.0 | the icu_* crates, litemap, potential_utf, tinystr, writeable, yoke, yoke-derive, zerofrom, zerofrom-derive, zerotrie, zerovec, zerovec-derive, unicode-ident (with MIT or Apache-2.0) | keep the notice |
| Zlib | foldhash | do not misrepresent the origin; mark altered versions |

None restricts how Croesus is used or requires publishing its source, so
none needed the owner's agreement under task 0.5d's rule. Croesus does not
change any of these crates.

## Keys and network

Nothing added touches keys, the vault or the network code of `croesus-core`.
The shell has no commands and no plug-ins. Tauri depends on `reqwest` only
when building for Android or iPhone (`tauri` 2.13.0's own manifest, read on
2026-12-16); for Linux and both kinds of Mac, the three systems the audit
judges, the networking crates banned in `deny.toml` are not in the graph, and
`cargo deny check bans` passes.
