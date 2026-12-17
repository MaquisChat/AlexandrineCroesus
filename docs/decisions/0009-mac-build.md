# 0009 — The Mac build

- **Date:** 2026-12-16
- **Stage and task:** 0.8
- **Status:** decided; the first run is pending

## What was decided

**D11.** The workflow `mac-build` (`.github/workflows/mac-build.yml`) runs
when started by hand or when a tag starting `v` is pushed. It builds a
universal app (Apple and Intel chips), minimum macOS 11.0, signed without a
certificate (`signingIdentity` `-`), on GitHub's named machine `macos-26`, not
"latest". Universal because the owner's Mac model is not known yet (owner
question 4). It runs `scripts/setup-mac.sh`, `just setup`, `just test` and
`just build-app`, checks that the bundle holds both chips' code and that its
signature verifies, starts each half for ten seconds (the Intel half through
Rosetta) and checks the bundled page loaded, then zips the app with `ditto`
and uploads the zip and its SHA-256 as the artefact
`Croesus-mac-<commit>`.

**D19, made conditional.** Only with the owner's explicit yes are the chip
family (for example "Apple M-series" or "Intel") and the macOS major version
written into the repository. Without it, the notes say only "owner's Mac:
answered, not recorded (public repository)", in line with `AGENTS.md` rule 6
and `docs/owner-answers.md`. The message to the owner asks this question.

**Outside steps** (tag, revision read with `git ls-remote`, date of the tagged
commit):

| Action | Tag | Revision | Commit date |
|---|---|---|---|
| actions/checkout | v7.0.1 | `3d3c42e5aac5ba805825da76410c181273ba90b1` | 2026-07-17 |
| actions/setup-node | v7.2.0 | `8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce` | 2026-12-02 02:44 UTC |
| actions/upload-artifact | v7.0.2 | `cf430e030ddbb5b0abf93d22962f4752f3646cd9` | 2026-10-07 |

The plan named setup-node v7.1.0 because v7.2.0 was younger than 14 days on
2026-12-11; it turned 14 days old on 2026-12-16, so the newest qualifying tag
is used.

**`just` on the Mac** is no longer whatever Homebrew has on the day:
`scripts/setup-mac.sh` downloads just 1.21.0 (the version the Linux machines
use) for the machine's chip from its GitHub release and checks it against a
SHA-256 recorded in the script. The release publishes no checksum file, so
the two values are those of the files github.com served on 2026-12-16:
`adab0bb1…` (Apple chip, 1,476,101 bytes) and `f547f5d2…` (Intel, 1,574,536
bytes).

## Unconfirmed until the first run

Nothing below had run on a Mac when this note was written. Struck points
were confirmed by the first run (next section).

- ~~the machine name `macos-26` and what it has installed (Node 22, rustup,
  Apple's command-line tools, Rosetta)~~;
- ~~`scripts/setup-mac.sh`~~;
- ~~the Mac half of `just build-app` (`--target universal-apple-darwin
  --bundles app`), read in the Tauri 2.13.0 command-line source, not run~~;
- ~~the bundle path `target/universal-apple-darwin/release/bundle/macos/Croesus.app`~~;
- ~~signing without a certificate, and `codesign --verify` accepting it~~;
- ~~whether a window can start on the build machine, for each chip, and the
  page address there~~;
- whether a downloaded build opens on the owner's Mac (design check 3).
  Still open: only the owner can confirm it (task 0.8 step 7).

## 2026-12-16: the first run

Run 49848237734 on commit c011ad2 was green at the first attempt, in about
four and a half minutes. What its log shows:

- the machine was the image `macos-26-arm64`, version 20261207.0551.1; Node
  22.23.5 came from the machine's cache; pnpm 10.28.0 installed the
  interface from the lock without changes;
- `scripts/setup-mac.sh` printed "installed just 1.21.0" after the checksum
  matched;
- `just build-app` built both halves (about two minutes, then a minute and
  a half) and made the bundle at the expected path;
- `lipo -archs` printed `x86_64 arm64`;
- `codesign --verify --deep --strict` printed "valid on disk" and
  "satisfies its Designated Requirement" for the ad-hoc signature;
- the smoke step started each half for ten seconds, the Intel half through
  Rosetta, and each printed `croesus-app: page loaded tauri://localhost/`,
  so the page address on a Mac is `tauri://localhost/`;
- the zipped app (SHA-256 `5cc589fa…55640`, printed in the log and saved
  beside the zip) was kept as the download `Croesus-mac-<commit>`.

Nothing needed correcting. The notice at the top of `scripts/setup-mac.sh`
and the "UNCONFIRMED" line at the top of the workflow were replaced by one
line each saying when they first ran.

## 2026-12-17: the smoke step waits for the page

Run 49935278601 on commit 738e67c (stage 1 task 1.11b) failed only at the
smoke step. The same machine image, 20261207.0551.1, was used. Every test
passed on the Mac, including opening `fixtures/vault-v1`. The Mac-made vault
was uploaded, and the bundle checked as before. The Apple-chip half printed
`croesus-app: page loaded tauri://localhost/`. The Intel half was still
running after ten seconds but had printed nothing yet. The app and the
interface have not changed since the green run on c011ad2, so ten seconds
is too short for the Intel half's first start through Rosetta, which
translates the program before it runs. It is not a fault in the app.

Changed:

- The smoke step now checks once a second for the page-loaded line, for up
  to 90 seconds. It fails at once if the program stops before then, and
  fails with the program's output if 90 seconds pass with no line. Once the
  line appears it waits five more seconds and fails if the program has
  stopped. So it still proves that the page loaded and that the program
  stayed up. It prints how long the page took to load.
- A new step after `Test` runs the database-version test alone with its
  output shown, so the log carries the Mac's `cipher_provider_version`. The
  plan for task 1.11b asks for that value in note 0011.

The loop was tried on Linux, with a stand-in program, in three cases: the
page loads after two seconds, no page, and the program stops. Each gave the
expected result.

## 2026-12-17: the owner's result, and building on the owner's Mac

The owner downloaded the app from run 49848237734 (commit c011ad2) and
reported on 2026-12-16 that it did not open, and, on a second try, that
System Settings > Privacy & Security showed no "Open Anyway" button. They
quoted no message. Owner's Mac: answered in the conversation, not recorded
(public repository); D19 stands. As task 0.8 step 8 says, nothing was done
to get around macOS's check. The two fallbacks of design section 15
check 3 were explained in plain words: a build on the owner's own Mac, or a
paid Apple developer account (about $99 a year) whose signing key would
stay on the owner's Mac. **On 2026-12-17 the owner chose to build on their
own Mac.**

What this adds:

- `docs/build-on-my-mac.md`, the owner's steps. The owner builds in a
  separate standard (not administrator) macOS account, "Croesus Build", so
  that the build code of about 650 open-source packages never runs in the
  account where the real vault will live (in the spirit of `AGENTS.md`
  rule 5). The finished app is left in `/Users/Shared/Croesus.app`, and the
  owner copies it into Applications from their own account. An app built
  on the Mac carries no "downloaded" mark, so macOS does not ask for
  approval. The Mac workflow checks that the copy has no such mark, but
  only the owner's Mac can confirm that it opens.
- `scripts/setup-mac.sh` no longer needs an administrator account. When
  `/usr/local/bin` cannot be written and `sudo` would ask for a password,
  it installs `just` 1.21.0 (still checked by its SHA-256) into
  `~/.cargo/bin`. When npm's global folder cannot be written, it installs
  pnpm 10.28.0 into `~/.cargo/pnpm-10.28.0` and links it from
  `~/.cargo/bin`. rustup's installer has already put `~/.cargo/bin` on
  the PATH (rustup's own user guide, installation page, read on
  2026-12-17). Each tool's version is checked after it is installed. On
  GitHub's Mac machine nothing changes: `sudo` works there without a
  password and npm's folder can be written. The standard-account branch
  has not yet run anywhere; the owner's first build is its first run.
- `just mac-app`: on a Mac, it runs `scripts/setup-mac.sh`, `just setup`
  and `just build-app`, then replaces `/Users/Shared/Croesus.app` with the
  new bundle. The Mac workflow's build step now runs `just mac-app`, so
  every run builds the app the way the owner does. The bundle check also
  verifies the signature of the copy in `/Users/Shared` and fails if it
  carries the `com.apple.quarantine` mark.
- Facts read for the owner's steps on 2026-12-17: the rustup install
  command, from rustup's user guide (`doc/user-guide/src/installation/`
  in rust-lang/rustup); the current Node 22 release, v22.24.0 of
  2026-12-07 (LTS), from `nodejs.org/dist/index.json`. Its installer is
  `node-v22.24.0.pkg`, SHA-256 `b6997016…60ae` in that release's
  `SHASUMS256.txt`. `xcode-select --install` is the command
  `scripts/setup-mac.sh` already names.

Task 0.8 is ticked because the choice is recorded. Stage 0's last check, an
empty app opening on the owner's Mac, now waits for the owner's first local
build; task 0.9 closes the stage when they report it.

## Why

Only a Mac can say whether the app builds, signs and opens there, and the
owner is the only person who runs the real app.

## What changes because of it

Each run leaves a downloadable app. Changing the workflow or
`scripts/setup-mac.sh` needs a note.
