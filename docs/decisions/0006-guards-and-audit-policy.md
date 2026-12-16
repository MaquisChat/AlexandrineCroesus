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
  native-tls). (The sentence that stood here, "Stage 4 lifts exactly one", was
  wrong; see the last section.)
  Wildcard version requirements are refused except for the workspace's own
  path crates. Several versions of one crate are allowed.
- *Sources.* Crates come only from crates.io; no other registry, no git.
- *Targets.* The graph is judged for Linux x86-64 and both kinds of Mac.

The guard harness proves the ban list three ways: the real `deny.toml` passes
on a clean invented workspace, passes with an invented crate that is not
banned, and fails with an invented crate called `ureq`.

**Network boundary (`scripts/check-net-boundary.sh`, task 0.5c, added
2026-12-16).** For Linux x86-64 and both kinds of Mac, and for each of
`croesus-core`, `croesus-cli` and `croesus-app`, it asks `cargo tree` for the
whole graph, build dependencies included, and fails if any of the ten
networking crates banned in `deny.toml` is in it. It also fails if
`croesus-core` or `croesus-cli` depends on the window toolkit (`tauri`,
`tauri-build`, `wry`, `tao`): the core has no window code (plan 5.1). A crate
that only Windows, Android or iPhone builds would use is ignored, because
Croesus is built for none of them; this is why Tauri's own `reqwest`
(Android and iPhone only) does not trip it.

It then searches every `.rs` file under `crates/*/src/` and every
`crates/*/build.rs` for socket code: `std::net`, `tokio::net`,
`async_std::net`, `mio::net`, `socket2`, `TcpStream`, `TcpListener`,
`UdpSocket`, `UnixStream`, `UnixListener`, `UnixDatagram` and `net::Tcp…`,
`net::Udp…`, `net::Unix…` (which catches `use std::{io, net::TcpListener}`).
Only `crates/core/src/net/` may hold such lines. Three points go beyond the
plan's text: Unix sockets count (a local socket is still a connection the
design does not allow outside `core::net`), `socket2` and `mio::net` count
(they open sockets without naming `std::net`), and build scripts are searched
(a build script runs on the build machine and could fetch something).

`openssl-sys` and `tokio` are not banned: the database library needs the
first on Linux, and the shell brings the second without any network use.
`http` holds types only.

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

## 2026-12-16, after the stage 0 review

An independent review of stage 0 (eight reviewers, every finding checked by
a second one) found ways round most of the guards. Each fix below has a case
in `scripts/test-guards.sh`, and each new case was seen to fail on the old
guard (or, for the network cases, on the old ban list) before the fix.

**Decision notes.**
- File names with accents are read as written (`core.quotePath` off).
  Before, git quoted them and a file such as `.github/workflows/publié.yml`
  slipped past the watched-file pattern.
- The guard fails, instead of passing, when git cannot read the checkout,
  when the clone is shallow, and when the base shares no history with the
  branch.
- On a person's machine, with commits not yet pushed, the base is the point
  where the branch left its upstream, so every unpushed commit counts, not
  only the last one.
- Watched files added: `ui/package.json`, `ui/pnpm-workspace.yaml`,
  `pnpm-workspace.yaml`, `.npmrc`, `clippy.toml`, `.cargo/`, `justfile`,
  `scripts/setup-*.sh` and `scripts/audit-*.sh`. Each of these can loosen a
  rule or change what runs on the build machine. `docs/decisions/README.md`
  now lists every watched file.
- Kept, as a known limit: on GitHub the base is the previous push. A push
  that fails this check, followed by a second push that touches nothing
  watched, shows green. A red check must be fixed, never pushed past.

**Real data.**
- Every file ever added in the history of the current commit is judged,
  not only today's tree: a real export committed and then deleted is still
  in the public history and still fails.
- More file types are refused outside `fixtures/`: `tsv qbo sta mt940 msg
  ods numbers doc docx odt rtf pages zip gz tgz 7z rar tar heif tif tiff webp
  gif bmp`, as well as the first list. Trailing dots and spaces in a name no
  longer hide its type.
- The staged copy of `fixtures/` must agree with the staged manifest, so a
  commit cannot store a file the working copy has already put back.
- When git cannot list the files, the guard fails instead of passing.

**Exact versions (`scripts/check-pins.sh`).**
- The crates' dependencies are read through `cargo metadata`, as cargo
  itself reads them, so spacing, comments, dotted keys and indented lines
  cannot hide a loose version or a source other than crates.io. The root
  `[workspace.dependencies]` table is also read directly, so an entry no
  crate uses yet is judged too.
- Cargo's own settings files (`.cargo/config`, `.cargo/config.toml`) are
  refused: they can replace crates.io with another source.
- pnpm must report `ignore-scripts` as true for the interface, and no other
  file may set `ignore-scripts`, `onlyBuiltDependencies`,
  `dangerouslyAllowAllBuilds`, `neverBuiltDependencies`, `unsafe-perm` or a
  release-age setting; only the two lines of `ui/.npmrc` may.

**Fourteen-day rule (`scripts/check-lock-age.sh`).** Windows line endings
and other spacing no longer hide an entry. The guard counts the registry
entries in each lock and fails if it read fewer than are there, and fails on
an exception line it cannot read.

**Interface bundle (`scripts/check-ui-bundle.sh`).** Addresses are found
whatever their capitals (`HTTPS://`).

**Network boundary.**
- `scripts/check-net-boundary.sh` now judges every crate under `crates/`
  (the generator was missed), with every feature switched on, and also
  refuses `hyper-util`, `curl-sys`, `tokio-tungstenite`, `socket2`, `mio`
  and `h2`. A crate other than the app may not use the window toolkit
  (`tauri*`, `wry`, `tao`, `webkit2gtk*`) for any platform at all.
- Its source search also refuses, outside `crates/core/src/net/`: a
  networking library's path (`ureq::`, `hyper::` and the like); name
  lookup (`ToSocketAddrs`, `to_socket_addrs`, `lookup_host`, `getaddrinfo`);
  starting another program (`Command::new`, `process::Command`, also under
  another name), because `curl` is a way out too — the one exception is
  `crates/core/build.rs` running `git` to learn the commit; `#[path]` and
  `include!`, which can pull the network module into another crate; and the
  lints of `clippy.toml` switched off in a source file or a manifest.
- New `clippy.toml`: clippy refuses the socket types and calls by their real
  path, so `use std::net as n; n::TcpStream::connect(...)` and re-exports are
  caught, which a text search cannot do. A second clippy settings file
  anywhere would replace it, so the guard refuses one.
- `deny.toml` bans the six crates above and refuses tokio's `net` feature
  (`[[bans.features]]`): tokio is in the toolkit's graph without its socket
  half, and switching that half on now fails. The audit graph is judged with
  every feature on.
- `cargo tree` run on Linux leaves out a build dependency that only a Mac
  uses. `cargo deny` does not: the harness case
  `audit-mac-only-build-dependency-is-refused` proves it.
- Correction: stage 4 does not lift exactly one ban. Its HTTP client
  (`reqwest`, the plan's choice) needs `hyper`, `hyper-util`, `h2`, `mio`
  and `socket2`. Stage 4 lifts those with `[[bans.deny]]` `wrappers`, so
  each may be used only by `croesus-core` (reqwest) or by the crates
  `reqwest` itself uses, and removes the matching lines from `clippy.toml`
  only inside `crates/core/src/net/` (an `allow` on that one module in
  `crates/core/src/lib.rs`, the one place the guard permits it).

**Interface audit (`scripts/audit-ui.sh`, run by `just audit`).**
`pnpm audit` fails on a known vulnerability in the interface's locked
packages (it asks the npm registry). Every installed package's licence must
be on a list: `MIT`, `MIT-0`, `Apache-2.0`, `Apache-2.0 OR MIT`,
`MIT OR Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `MPL-2.0`,
`BlueOak-1.0.0`, `CC0-1.0` — the licences the 104 packages in today's lock
use, all of them permissive. Only react, react-dom and scheduler (all MIT)
reach the built app; the rest are build and test
tools. An empty or unreadable list fails.

**Programs.** `croesus` and `croesus-fixturegen` read their arguments as
raw bytes: an argument that is not text is a usage error (exit 2, nothing
echoed) instead of a crash. `croesus-fixturegen --out ""` is refused; it
would have written into whatever folder it was run from.

**Linux setup on Arm.** `scripts/setup-linux.sh` stops with a clear message
on any machine that is not x86-64: its audit tools are the x86-64 builds,
and no Arm build has been run here. For whoever adds Arm: cargo-deny 0.22.0
publishes `cargo-deny-0.22.0-aarch64-unknown-linux-musl.tar.gz` with a
checksum file (`4818d44c…1484a`, it matched the download on 2026-12-16);
cargo-audit 0.23.0 publishes `cargo-audit-aarch64-unknown-linux-gnu-v0.23.0.tgz`
with no checksum file (the download hashed to `00eff315…bdda8`), and no musl
build. Neither was run.
