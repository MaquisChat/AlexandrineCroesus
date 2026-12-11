# Croesus — personal finance app: design

- **Date:** 2026-12-10 (revised the same day after three independent reviews)
- **Status:** approved by the owner on 2026-12-11, when they asked for the build plan. Three questions put to them are still open and proceed on their stated fallbacks (`docs/progress.md`, first entry).
- **Working name:** Croesus (after the repository; rename freely)
- **Next document:** `docs/plan.md`, the build plan, with step-by-step plans per stage under `docs/plans/`
- **Research behind it:** `docs/research/` (seven reports and a fact-check)
- **Owner's answers:** `docs/owner-answers.md` (questions only the owner can answer)

This document is the scope. It is written so that a capable builder, human or
AI, using any coding tool, can plan and build from it. Nothing in it depends on
a particular AI assistant.

---

## 1. Summary

Croesus is a single-user Mac app that pulls together one person's money in the
United States and France and keeps all of it encrypted on their own machine.

It takes in bank activity three ways (bank-connection services, files
downloaded from the bank, and manual entry), adds item-level detail from
photographed receipts and emailed invoices, and turns that into visual views of
income and spending, budgets and forecasts, a debts section, a credit section
for each country, a savings-and-capital section, and plain, explainable
suggestions for improving credit and freeing up money to invest.

## 2. Why

In the owner's words: *"I want to be able to see what I am spending visually and
strategize better as well as investing money as capital."*

So the app succeeds when the owner can:

1. **See** where money comes from and goes, down to the item, at a glance.
2. **Strategise**: set targets, see what is coming, compare what-if plans, and
   pay debts down in a sensible order.
3. **Free up capital**: know how much is safely available to invest.
4. Do all of this **with the data kept on their own Mac**. The one exception is
   a bank connection, if they switch one on: the connection service then sees
   their bank activity (section 11.3).

## 3. How big this is

This is a large project: ten stages, several of them needing the owner at the
Mac. **It will not fit in one week of AI usage.** It is cut so that the first
four stages (0 to 3) are a complete, useful app on their own, working from
downloaded bank files, and every later stage adds one capability.

| Part | Stages | What exists at the end |
|---|---|---|
| **First release** | 0 – 3 | An encrypted Mac app that imports bank files in both currencies and shows income and spending visually, with simple monthly targets and first suggestions |
| **Core additions** | 4 – 8 | Bank connections, planning and capital figures, debts, receipts and invoices, credit |
| **Optional** | 9 and the later-additions list | Investment holdings and performance; extras such as fingerprint unlock |

Section 16 gives each stage's size and whether it needs the owner.

**Effort, stated plainly.** By the rough sizes in section 16 this is at least
31 working sessions with a coding tool: about 11 for the first release, about
16 more for the core additions, and 4 or more for the optional stage. The large
stages have no upper limit. How many sessions fit in a week of the owner's plan
is unknown until stage 0 is done.

**It does not end at the last stage.** Outside figures change (one of them
quarterly), banks change their file layouts, and security fixes arrive. Each
needs a short maintenance session and a new build (section 17).

## 4. The owner's setup (facts they gave)

| Fact | Value |
|---|---|
| Users | One person, for their own money |
| Countries | United States and France (accounts and cards in both) |
| Currencies | USD and EUR |
| Computer | Mac |
| Phone | iPhone (for photographing receipts) |
| Where the code lives | The repository `MaquisChat/AlexandrineCroesus`. It is **public** as of 2026-12-10; making it private is recommended before any owner answers are written into it. |
| How it gets built | AI coding tools, often in a Linux cloud session; the owner wants to be able to switch tools mid-build |

Facts not yet known are listed in `docs/owner-answers.md`. Each has a stated
fallback, so no stage waits on an answer unless section 16 marks it "needs the owner".

## 5. Goals, non-goals, anti-goals

### Goals

- Bank activity from connected accounts **and** from downloaded files, in both countries.
- Income and spending by category, by merchant, and by item.
- Visual views first: the charts are the product, not an afterthought.
- Budgeting, bill calendar, cash-flow forecast, goals and what-if scenarios.
- A section for ongoing debts with payoff planning.
- A credit section: imported US bureau reports, and a French lender's-eye view.
- A capital section: savings rate, emergency cushion, money free to invest.
- Suggestions to improve credit and boost savings, each one explainable.
- Encrypted by default; everything stored locally.
- A repository any tool or person can pick up and continue.

### Non-goals (deliberately out of scope)

- More than one user, shared households, or syncing between devices.
- An iPhone app, or Windows/Linux versions. (The core stays portable; only the Mac is targeted.)
- Moving money: no payments, transfers or trades. The app is read-only towards banks.
- Tax calculation, tax filing, or tax-reporting advice.
- Fetching credit reports automatically, or computing a credit score.
- Recommending specific securities.
- Business bookkeeping.
- A cloud backup service or hosted version.

### Anti-goals (these make it a failure even if it "works")

- Personal financial data leaving the Mac to anything except the bank-connection
  services the owner switched on. That includes telemetry, crash reporting,
  remote fonts or scripts, and cloud AI.
- Real financial data, or anything derived from it that still carries real
  amounts, dates or merchants, in the repository, in a cloud build session, in
  logs, or in test files.
- The app writing sensitive data to disk unencrypted, other than an export the
  owner explicitly asks for in plain form.
- False certainty: an invented credit score, a promised score gain, a "buy this".
- Silent data damage: duplicated or dropped transactions that cannot be traced and undone.
- Lock-in: data that cannot leave in open formats, or a build only one tool can continue.

## 6. Constraints

1. **Local and encrypted.** Storage is on the Mac, encrypted at rest, unlocked by the owner.
2. **Third parties are unavoidable for bank connections.** No route was found by
   which an individual in either country can reach their bank directly by
   program. A licensed intermediary sits in the middle and sees the
   transactions; the US service's data provider also holds the bank sign-in and
   keeps a copy (section 11.3). Downloaded files are the only fully local route.
   The app offers both, and a connection is used only if the owner switches it on.
3. **Banks do not report items.** Bank data is date, amount and a merchant
   description. Item detail exists only on receipts and invoices.
4. **Individuals cannot pull their own credit report by program.** US reports are
   downloaded by hand. France is believed to have no credit score at all (check 12).
5. **Most of the build happens on Linux.** Whatever can only be built or tested
   on a Mac must be small, isolated and optional for the rest to work.
6. **The build side never sees real data or real keys.** It works with invented
   data and the services' test modes only (section 9.9).

## 7. Approaches considered

| Approach | What it is | Trade-off | Verdict |
|---|---|---|---|
| **A. Tauri desktop app** | A Rust core holding all logic, encryption and networking; a thin Mac window showing a bundled web-style interface | Nearly everything builds and tests on Linux. Mac-only pieces (packaging, lock hooks, Apple text recognition) are small and separate. Apple integration needs a little native code. | **Chosen** |
| B. Native Swift app | SwiftUI interface, Apple frameworks throughout | Best Apple integration (camera hand-off, text recognition, Keychain). The interface and security code build only on a Mac, so Linux cloud sessions cannot carry the work. | Rejected: breaks the switch-tools requirement |
| C. Local web app | A server on the Mac, used through the ordinary browser | Easiest to build anywhere. Weakest security: other local programs and hostile web pages can reach it; no dependable auto-lock. | Rejected for real data |
| D. Extend Actual Budget | Fork the leading open-source budgeting app | Mature budgeting. Its ledger has no two-currency support, and it lacks credit, debt-planning and item features. | Rejected |

The owner handed over the "how"; approach A is the designer's pick. Any of this
can be overruled at review. The reasons against B and C rest on general
knowledge of those platforms, not on sources read for this design.

## 8. Who decided what

### Decided by the owner

- Connect to banks, with downloaded files as an option.
- Item-level spending from photographed receipts and from email invoices.
- Import the free credit-bureau reports.
- United States and France; Mac; iPhone.
- Security first: encrypted by default, everything local.
- The scope must work with Claude or with another tool.
- The app is written into this repository.

### Decided by the designer (overrule any of these)

| Call | Reason | Alternative |
|---|---|---|
| Tauri 2, Rust core, TypeScript interface | Section 7 | Native Swift |
| US banks: SimpleFIN Bridge first | Simplest for a non-programmer (sign up, link banks, paste one token), $15 a year, read-only. Trade-off: its data provider holds the bank sign-in and keeps the transactions (section 11.3). | Plaid's free plan first |
| French banks: Enable Banking, personal mode | The only service found that is open to individuals | Files only |
| The Mac app is built by GitHub's Mac build service and downloaded | No programming tools to install, and the build never runs on the Mac that holds the data | Build on the owner's Mac |
| Unlock by passphrase; fingerprint unlock is a later addition | A fingerprint-protected key needs a test on the owner's Mac and possibly a paid Apple developer account | — |
| Budget by monthly targets with optional rollover, not "assign every dollar" | The owner's aim is seeing and strategising; targets need far less upkeep | Envelope budgeting |
| Reports switchable between USD and EUR; USD by default | Two currencies, one owner | EUR by default |
| No AI model inside the app | Keeps data local and suggestions explainable | An on-device model, later |
| No background process | Smaller attack surface. Consequence: syncing, reminders and taking in receipts happen only while the app is open and unlocked. | A small background helper |
| Credit scores are logged by hand, never calculated | The formulas are private; an invented number would mislead | — |
| Receipts arrive through a watched folder first | Works with the iPhone today with no extra code and no network listener | In-app camera import |
| Email invoices arrive as dropped-in files first | No mailbox password held | Direct mailbox access, later |
| Investment holdings and performance tracking is the last, optional stage | The owner's sentence is about freeing money to invest; that figure arrives in stage 5 | Build it earlier |
| English interface, French official terms kept in French | The owner writes in English | — |

## 9. Security and privacy

### 9.1 What this protects against, and what it does not

**Assumptions the protection rests on.** FileVault (the Mac's disk encryption)
is on; the Mac account has a password and does not log in automatically; the
owner locks the Mac's screen when leaving it. Setup checks the first two and
warns loudly if they are not true.

| Threat | Protection | Limits |
|---|---|---|
| Lost or stolen Mac, locked or asleep | Database and documents are encrypted; the key exists only while the app is unlocked | Deleted files, memory swap and disk snapshots rely on FileVault |
| A copy of the app's data folder leaking through a backup or sync | Everything in the data folder is ciphertext, apart from the header, which holds no financial data | The passphrase is then the only barrier, so it must be strong (9.2) |
| Someone at the Mac while Croesus is locked | Auto-lock on idle, sleep and screen lock; sensitive actions need the passphrase again | Only the Mac's own screen lock stops them replacing the app or copying files |
| The interface being tricked into sending data out | The interface has no network access, cannot navigate away, and cannot hand an arbitrary address to the browser (9.5) | — |
| The app's own code contacting an unexpected server | One network module with a built-in host list (9.5), checked by a test that watches every connection the Linux build makes | The test cannot run on the Mac build. Does not bind a compromised dependency; see next row. |
| A poisoned dependency | Locked versions, a gate on every dependency change, audits, and building away from the owner's data (9.8) | Reduces the risk; cannot remove it. Operating-system sandboxing is a later hardening step (check 9). |
| Sensitive data in logs or temporary files | A "no plaintext on disk" rule with a test that hunts for marker strings (9.3) | — |
| Real data reaching the build side | Section 9.9 | Depends on people following it; the guards catch mistakes, not intent |

**Not protected against:** anyone or anything acting as the owner's Mac account,
whether the app is locked or not. Malicious software running as the owner can
replace the app itself. No desktop app can prevent that.

**By design:** if both the passphrase and the recovery key are lost, the data
cannot be recovered by anyone. If the Mac is lost and no backup exists off the
Mac, everything is lost.

### 9.2 Keys and unlocking

```
passphrase ──Argon2id──► key A ──┐
                                 ├─ each unwraps ─► data key (random, 256-bit)
recovery key ───────HKDF──► key B ─┘                    │
                                          sub-keys by purpose: database, header check, backups
```

- The **data key** is random, never derived from the passphrase. Separate
  sub-keys are derived from it by label for each purpose.
- **Passphrase.** Setup offers a generated passphrase of six random words by
  default. A self-chosen one must reach a stated minimum on a strength estimate
  computed locally, not merely a length. It is normalised to a fixed text form
  (NFC) before use, so accented characters typed on different keyboards match.
- **Argon2id settings** are calibrated on the owner's Mac to take roughly half a
  second to a second, raising memory first and passes second. Floor: 64 MiB,
  3 passes, 4 lanes. Both the floor and a sane ceiling are checked at every
  unlock before any work is done. Never the library defaults.
- **Recovery key.** 256 random bits, shown at setup in a form with a built-in
  check for copying errors. Setup makes the owner type it back. A "test my
  recovery key" action exists. Using it forces a new passphrase and issues a new
  recovery key.
- **Header integrity.** Each wrapped copy of the data key is bound to the format
  version, vault identifier, hashing settings and salt, so a tampered header
  fails to unlock. The vault identifier is also stored in the database, so a
  mismatched header and database are detected.
- **The database** receives its key as a raw key (the database's own slower
  passphrase step is skipped). Every database encryption setting is set
  explicitly and recorded in the header; none is left to library defaults.
- **Locking is teardown, not tidying.** After a lock, no running process may
  still hold the passphrase, the data key or decrypted data. The unlock prompt
  is its own short-lived window; on lock the main window's interface process is
  destroyed and the vault session ends. The app delays sleep until the lock has
  completed. Triggers: idle (default 5 minutes; the maximum is 30), sleep,
  screen lock, a menu command.
- **The idle timer alone is held off** while a bank link or first download is in
  progress. Sleep and screen lock always lock; the download resumes at the next unlock.
- **The passphrase is asked for again**, in a fresh prompt owned by the core, to:
  change the passphrase, show or replace the recovery key, rotate keys, export,
  restore or delete a backup, link or replace a bank connection, or lengthen the
  idle time.
- **Rotation.** A "rotate keys" action creates a new data key, a new document
  key (9.3) and a new recovery key and re-encrypts everything, then lists older
  backups to delete.
  Changing the passphrase alone does **not** protect copies made earlier, and the
  app says so.

### 9.3 What is stored where

Data folder: `~/Library/Application Support/Croesus/`, readable by the owner only.

| Item | Form |
|---|---|
| `vault.json` | Unencrypted header: format version, vault identifier, salt, hashing settings, the two wrapped copies of the data key. No financial data. Written atomically; the previous version is kept. |
| `croesus.db` | Encrypted database: everything structured, including logs and any learned categorisation data |
| `vault/` | One encrypted file per document, randomly named, using an established streaming format (not a home-made one), each bound to its document record. Their keys come from a random **document key** stored inside the database. |
| Backup destination | Chosen by the owner (9.6) |

**No plaintext on disk.** The app itself never writes sensitive data unencrypted.
The single exception is an export the owner explicitly asks for in plain form
(9.6). Specifically:

- the interface keeps nothing between runs (no browser-style storage, no cache);
- window restoration is off and the window is marked as protected content;
- documents reach the interface from memory, never from a temporary file;
- the text-recognition helper receives image bytes directly and returns text;
  it is given no file path and writes nothing;
- archives and mailbox files are read in memory, with size limits;
- the database keeps its temporary data in memory;
- logs live inside the database and hold internal row numbers only;
- crash output carries a code location only; memory dumps are disabled.

A test seeds invented data with marker strings, runs a full import, recognition
and viewing cycle, then searches the data folder, temporary folders and the
app's system folders for the markers. The full cycle runs on Linux. On the Mac
the same search runs after import and text recognition, without the viewing
step, because the interface cannot be driven automatically there.

A built-in **demo vault** of invented data exists for screenshots and bug reports.

**The inbox folder** (`~/Croesus Inbox/`, outside `Documents`, which may sync to
iCloud) is where receipts and invoices are dropped. Files there are plain until
the app is next unlocked, which may be hours or days. So:

- it is readable by the owner only, and excluded from Time Machine and Spotlight;
- on unlock the app shows how many files are waiting and how old the oldest is;
- only ordinary files are taken (never links), and only once they have finished arriving;
- the original is deleted only after the encrypted copy has been read back and verified;
- deletion on a modern disk is not secure erasure; FileVault covers the remains.

**Files the owner handles are outside the app's protection.** Downloaded bank
statements and credit reports stay wherever the browser saved them. After every
import the app offers to delete the source file and says why.

### 9.4 Secrets

Bank-connection secrets live in a secrets table inside the encrypted database.
They are never written to config files, environment variables or logs.

- **Write-only for the interface.** Commands can set or replace a secret; none returns one.
- **SimpleFIN.** The access address contains a user name and password. It is
  parsed strictly (secure scheme, exact listed host, default port), stored as
  separate fields, and stripped from any error before the error is stored or
  shown. A setup token can be claimed only once; if claiming fails the app says
  the token may have been used by someone else and should be disabled.
- **Enable Banking.** The app generates the signing key itself and exports only
  the public half for the owner to upload. The private key never appears in a
  file, the clipboard or the browser.
- **Sign-in exchanges** are never kept in the archive of raw responses.
- **If the Mac is lost or a backup leaks:** a checklist per service of what to
  disable on the service's own site, and an in-app "replace connection
  credentials" action. Some of these credentials do not expire, so an old
  leaked backup could otherwise keep reading live bank data.

### 9.5 Network policy

The app makes **no network connection at all** until the owner switches on a
feature that needs one.

**Connections the app itself opens** (stages 0 to 9; the list is fixed when the app is built):

| Host | Used for | What is sent |
|---|---|---|
| `beta-bridge.simplefin.org` | US accounts (SimpleFIN Bridge) | The access credential; requests for balances and transactions |
| `api.enablebanking.com` | French accounts (Enable Banking) | A signed request |
| `www.ecb.europa.eu` | Daily EUR/USD reference rate, optional | Nothing personal |

How it is enforced, stated honestly:

- One module owns the only network client: secure connections only, no
  redirects, system proxies ignored, its own bundled list of trusted
  certificate authorities.
- Addresses handed back by a service are validated against the same list.
- Code checks ban networking anywhere else in the app's own code and ban
  alternative networking libraries.
- **A test runs the whole app in a sealed network that records every connection
  and name lookup, and fails on anything outside the list.** It exists from
  stage 3, when the list is still empty, and runs on the Linux build.
- This binds the app's own code. It does **not** stop a compromised dependency
  from opening its own connection. Closing that gap means running the app
  inside the Mac's sandbox with networking moved to a small separate helper;
  that is a later hardening step, tested first on the owner's Mac (check 9).
- Test-mode hosts exist only in test builds, which cannot be combined with a
  release build and can open only invented-data vaults. A test build accepts
  only SimpleFIN's public demo credential, and only a separate Enable Banking
  test application that reaches mock banks.
- The only credentials that may ever exist on a build machine are those two:
  the public demo token, and a throwaway key for the test application.
  Recordings are made only from test modes and are scrubbed of credentials.

The interface:

- cannot open network connections, navigate away from the app, or open new windows;
- has no file, shell or network abilities; its permitted commands are listed one by one;
- has developer tools switched off in release builds;
- opens outside links (a regulator's page, a source for a figure) by passing an
  identifier that the core looks up in a built-in table, never an address;
- shows untrusted content (a receipt, an email, a PDF) only as a re-encoded
  picture or plain text, never as a live page.

Bank sign-in pages open in the owner's normal browser. The address must be on a
second built-in list of hosts the app may hand to the browser, and the app shows
the host before opening it.

**What else leaves the Mac as a result of using the app** (not sent by the app):

| What | Goes to |
|---|---|
| Name lookups for the hosts above | The network's name service |
| The owner's own browser sessions with the bank services and banks | Those services |
| The Mac's public network address, as with any connection | The services above |
| Crash reports, if the Mac is set to share them | Apple |
| Text copied to the clipboard, if the Mac shares its clipboard with other Apple devices | The owner's other devices |
| Receipt photos taken with the ordinary Camera app | The iPhone's photo library, and iCloud if that is on |

No updater, no telemetry, no crash reporting, no remote fonts, images or scripts.

### 9.6 Backups and export

- **Backup.** A self-contained encrypted snapshot: database, documents **and
  the header**. The owner chooses a destination, ideally an external drive.
  Backups run automatically once a day while the app is open, and before every
  database upgrade. The overview shows the age of the newest backup held off
  the Mac. Restoring first snapshots the current state, and says which
  passphrase the backup needs. The copy method is named in the plan and tested
  to produce an encrypted, intact result.
- **Time Machine is not relied on.** It may catch the database mid-write.
- **Export.** On demand, to open formats: one CSV per kind of record, and a
  plain-text double-entry journal (Beancount format). Secrets, raw service
  responses and logs are never exported. The bundle is **encrypted by default**
  in a standard open container; a plaintext export needs an explicit choice, a
  warning and the passphrase. The destination is picked in a system save dialog
  opened by the core, with a warning if it is a synced folder.

### 9.7 The command-line tool

The command-line tool is for tests and recovery. Against a real vault: the
passphrase is read only from an interactive prompt; only import, backup,
restore, recover, rotate and verify are available; nothing prints amounts,
descriptions or secrets unless asked; it cannot run while the app has the vault
open; networking is off unless explicitly enabled.

### 9.8 Building and dependencies

- **Where the app is built.** GitHub's Mac build service builds the app from a
  named commit and publishes it with its checksum. The owner downloads it and
  approves it in macOS settings; each new download needs approving again.
  The service is free while the repository is public; for a private repository
  Mac build time is metered against a monthly allowance (check 17), so Mac
  builds run on demand and for releases, not on every push. Build workflows
  have read-only access to the repository. The app shows the commit it was built
  from. Building on the owner's own Mac remains possible but is not the default,
  because a build runs code from every dependency.
- **Locked builds.** Exact versions committed; installs refuse to change them;
  package install scripts are off; build steps are pinned to exact revisions.
- **A gate on dependency changes.** Any change to the locked versions needs a
  short dated note in `docs/decisions/`; the automated checks fail without one.
  New versions are not adopted until they have been public for two weeks,
  except a security fix, which is adopted at once with a note. Every dependency
  change is listed for the owner in the progress log, and anything added to the
  code that handles keys or the network is called out separately.
- **A tripwire on sensitive files.** The host list, interface permissions, vault
  and network modules and build workflows cannot change without a decision note.
- **Audits** for known vulnerabilities and licence problems on every push.
- **The bundled database source** is checked against the upstream release on
  every version change. A vault made on Linux must open on the Mac and the reverse.

### 9.9 Rules for whoever builds this

1. Never put real financial data, real exports, real reports or real keys into
   the repository, a cloud session, a test file, a prompt or a log.
2. Build and test against invented data (a generator script produces it) and
   the services' test modes.
3. Real connections are made only by the owner, on the Mac, inside the app.
4. Coding tools do not run under the owner's own Mac account.
5. If the owner pastes real data into a session: do not copy it into any file,
   say so, and point to the safe routes below.

**Two safe routes for learning from real files without seeing them:**

- **Layout sample.** A command that reads a real file on the Mac and writes a
  new one with the same layout (encoding, separators, header rows, column order,
  date and number formats, field lengths) and **every value regenerated**. It
  shows the owner a side-by-side preview before saving. For credit reports it
  writes a layout description (headings, labels, positions) and never the report.
- **Safe diagnostic.** When a real file fails to import, "copy safe diagnostic"
  gives the stage that failed, the profile used, and the type and shape of each
  field, with no values.

Receipts and emails have no layout-sample tool at first. Their readers start
from invented receipts and invoices and from safe diagnostics. From stage 7 the
app can also save a receipt's recognised text with every value regenerated.

Development and debug builds of the app follow the same rule as the test
server: they open only invented-data vaults.

Every file under `fixtures/` must be reproducible by the generator script or
listed in a manifest written by the layout-sample tool. The automated checks
regenerate and compare.

## 10. Architecture

### 10.1 Parts

```
┌──────────────────────────────────────────────────────────────┐
│  Mac app window (Tauri shell)                                │
│  ┌────────────────────────────────────────────────────────┐  │
│  │ ui/   TypeScript + React, bundled, no network access   │  │
│  └──────────────────────┬─────────────────────────────────┘  │
│                         │ short, explicit list of commands   │
│  ┌──────────────────────┴─────────────────────────────────┐  │
│  │ core/  (Rust, no dependency on the window toolkit)     │  │
│  │  vault · ledger · import · connectors · documents      │  │
│  │  budget · debts · credit · capital · suggestions       │  │
│  │  net (the only code allowed to open a connection)      │  │
│  └───────┬──────────────────────────────┬─────────────────┘  │
│   encrypted database            encrypted document files     │
└──────────────────────────────────────────────────────────────┘
   ocr-helper (Swift, Mac only)        cli (same core, no window)
```

- **core** — every rule, calculation, parser and the storage layer. Builds and tests anywhere.
- **cli** — a command-line program over the same core (9.7).
- **app** — the thin Tauri shell: window, menus, lock hooks, command list.
- **ui** — the interface. Talks only to the core's commands.
- **ocr-helper** — a small Swift program that reads text from an image using
  Apple's on-device recognition. Built only on a Mac.
- **test server** — the same core behind a local web address so automated tests
  can drive the interface on Linux. It cannot open an existing vault: on start
  it creates a fresh invented-data vault in a temporary folder. It exists only
  in test builds, listens only on the local machine on a random port with a
  per-run token, and its file commands are confined to that temporary folder.

### 10.2 Repository layout

```
AGENTS.md            instructions for any coding tool (single source)
CLAUDE.md            one line that imports AGENTS.md
README.md            what this is, where to start
justfile             the only entry points: setup, test, lint, dev, e2e, build
docs/
  design.md          this document
  plan.md            staged task list with checkboxes
  progress.md        append-only log: what was done, what is next
  owner-answers.md   the owner's answers (institution names only, never account numbers)
  decisions/         short dated notes when a design call or dependency changes
  research/          the research behind this design
crates/  core/  cli/  app/
ui/
ocr-helper/          Swift package (Mac only)
data/
  parameters/        dated, sourced figures (limits, rates, thresholds)
  categories/        default category list
  import-profiles/   one file per bank export layout
fixtures/            invented data only (9.9)
scripts/             setup-linux.sh, setup-mac.sh, fixture generator, checks
.devcontainer/       a ready-made Linux build machine
.github/workflows/   automated checks; the Mac build
```

### 10.3 Technology

Versions were current in December 2026; exact versions are locked in the repository.

| Need | Choice | Note |
|---|---|---|
| App shell | Tauri 2.13.x | Version 3 is alpha only. Keep this layer thin. |
| Core language | Rust, 1.92 or newer | |
| Database | SQLite with SQLCipher, through `rusqlite` 0.43 with `bundled-sqlcipher` | On the Mac it uses Apple's cryptography if the OpenSSL settings are left unset; on Linux it needs OpenSSL headers. The bundled source package is new and has a single owner. |
| Passphrase hashing | Argon2id (`argon2`) | Section 9.2 |
| Wrapped keys | XChaCha20-Poly1305 | |
| Document files and encrypted exports | The `age` format, or an equivalent established streaming format | |
| Network client | `reqwest` with `rustls` and bundled certificate authorities | Inside `core::net` only |
| Interface | TypeScript, React, Vite, pnpm | Mainstream, so any tool can work on it |
| Charts | Apache ECharts 6.x behind one wrapper component | Bundled; must run under the strict content policy (check 5) |
| Text recognition | Apple Vision through `ocr-helper`; Tesseract on Linux for tests | |
| Interface tests | Playwright against the test server | |
| Task runner | `just` | |
| Dependency checks | `cargo-deny`, `cargo-audit` | |

Suggested but **not verified**; the builder confirms each is maintained before
adopting it: CSV reading (`csv`), text-encoding detection (`encoding_rs`), XML
(`quick-xml`, with outside references disabled), PDF text extraction, email and
mailbox parsing (`mail-parser`), signing for Enable Banking (`rsa`,
`jsonwebtoken`), folder watching (`notify`).

### 10.4 Build machines

Any machine with the following can build and test everything except the Mac
parts. Stage 0 delivers `scripts/setup-linux.sh` and `.devcontainer/` that set
this up, containing only commands that were run and seen to work.

| Linux (most of the work) | Mac (packaging, lock hooks, text recognition) |
|---|---|
| Rust 1.92+, Node 22, pnpm, `just` | Apple's command-line developer tools, Rust, Node, pnpm, `just` |
| OpenSSL headers; the WebKitGTK and GTK development packages; a virtual display; Tesseract with English and French | Provided by GitHub's Mac build service, or the owner's Mac |

A cloud environment for this repository already exists in Claude
(`alexandrinecroesus`): package registries only, plus ten read-only
documentation sites. It holds no secrets or variables. It is one example of
such a machine, not a requirement.

Stage 4 additionally needs the build machine to reach the two bank services'
hosts for their test modes, and a throwaway Enable Banking test application
that the owner registers (the builder supplies the public key to upload).

## 11. Features

### 11.1 Getting data in: one pipeline

Every source (file, bank service, manual entry) feeds the same steps:

1. **Read** the source into raw records, keeping every original field.
2. **Normalise** into amount, currency, dates and description.
3. **Match** against what is already stored, in three layers:
   1. the source's own identifier, trusted only for sources shown to be stable;
   2. a fingerprint of account, date, amount and cleaned description, with a
      counter so two identical purchases on one day both survive;
   3. a loose match: same account, same amount, dates within 7 days, and
      descriptions sharing most of their words.
   Only when exactly one candidate remains does it merge automatically. Two
   rows from the same file never merge. A pending item is replaced when its
   posted version arrives.
4. **Enrich** with payee and category (11.4).
5. **Review queue** for anything uncertain.

Transfers between the owner's own accounts are detected and linked so they
count as neither income nor spending. A French deferred-debit card is its own
account, so its purchases and the monthly settlement are not counted twice.

Thresholds named in this section and below are defaults the owner can adjust.

### 11.2 Downloaded files

| Format | Support | Note |
|---|---|---|
| CSV | Full, first | Driven by per-bank profiles: encoding, separator, header fingerprint, date format, decimal mark, sign convention, column mapping. French files commonly use semicolons, decimal commas, day-first dates and older encodings. An unknown layout gets a mapping screen, never a guess. |
| OFX / QFX | Full | Both the older and newer forms; bank and card statements. The statement's closing balance is used as a cross-check. US banks are believed to be withdrawing this format. |
| QIF | Best effort | No identifiers, no currency, ambiguous dates |
| PDF statements | Stored as documents only | Not parsed |

The OFX and QIF readers are written in-house; they are small. Profiles for the
owner's banks are built from layout samples (9.9). Until a profile exists, the
mapping screen is the path.

### 11.3 Bank connections

All services sit behind one connector interface: link, list accounts, fetch
balances, fetch transactions since a date, report health and consent expiry,
revoke. Nothing else in the app knows which service supplied a transaction.

| | SimpleFIN Bridge (US) | Enable Banking (France) |
|---|---|---|
| Covers | Large US banks, card issuers and brokerages | 132 French institutions listed; 116 support personal accounts; 97, including several of the largest banks, are marked beta. Reliability per bank is untested. |
| Cost to the owner | $15 a year | Free for a private person's own accounts. The service may change or end this at any time. |
| Sign-up | Create an account and link banks on the service's site; paste one token into the app | Register an application, upload a public key the app produces, and link each account in the service's control panel |
| Who sees the bank sign-in | The service's data provider (MX) | Only the bank |
| Who holds transaction data | MX keeps it; SimpleFIN relays it | Enable Banking relays it and says it does not store it |
| Known incident | In May 2026 a provider fault let up to 39 users see each other's data for four hours | None found |
| Data | Balances, transactions, basic holdings. **No** account type, card limit, interest rate or due date. | Balances and transactions for payment accounts. Usually **not** savings, loans or investments. |
| Renewal | Occasional sign-in again on the service's site | Each bank about every 180 days, by signing in again at the bank |
| History | Varies by bank; fetched in 90-day steps backwards | Often a year or more, but only within about an hour of approval; later only 90 days |

Because neither service supplies card limits, interest rates or due dates, the
owner types those in for the credit and debt features.

Behaviour the app must have:

- **Sync timing.** Syncs run only while the app is open and unlocked: at most
  one scheduled SimpleFIN sync and two scheduled Enable Banking syncs a day,
  each overlapping the previous window by five days, plus a manual "sync now"
  kept within each service's daily limit.
- **First link.** Fetch the deepest history immediately. For Enable Banking this
  must start as soon as the owner returns from the bank.
- **Consent tracking.** Store each connection's expiry, show a warning inside
  the app from two weeks before, show a clear "reconnect" state, and after a
  French re-approval re-match accounts by the service's stable account fingerprint.
- **Errors per connection.** One bank needing attention must not stop the others.
- **Raw responses** are kept (encrypted) so data can be re-read later.

**Returning from the bank (Enable Banking).** The service sends the browser back
to a pre-registered address. That address must never be a real website. The
owner pastes the address they landed on into the app. Each link attempt carries
a random one-time value with a ten-minute life; a pasted address is accepted
only if it matches the registered address exactly, matches one pending attempt,
carries no error and has not been used before. The clipboard is cleared afterwards.

Appendix A holds the working details for each service.

Not used: GoCardless (closed to new accounts since July 2025), Teller (no
production route for individuals), direct bank interfaces (licensed providers
only). Plaid is on the later-additions list.

### 11.4 Categories, payees and rules

- A default two-level category list covering both countries, mapped to two
  published reference lists so incoming data lands sensibly. English names; the
  owner can rename anything.
- Payees: cleaned descriptions map to a payee through an alias table.
- **Rules.** An ordered, visible list: "description contains X → payee Y,
  category Z". After three consistent manual choices the app offers to create a rule.
- Anything no rule covers goes to the review queue.

### 11.5 Seeing income and spending

Everything can be filtered by period, account, country and currency.

**Two currencies.** Stored amounts are never converted. Combined views convert
at display time from a local table of daily rates. From stage 2 the table is
filled from the owner's own cross-currency transfers, from manual entry, and
from the European Central Bank's published rate file dropped in by hand. From
stage 4 the app can download that file itself, if the owner enables it. If no
rate exists within seven days of a date, the two currencies are shown side by
side. The app never guesses a rate.

| View | Shows | Stage |
|---|---|---|
| Overview | This month's income, spending and amount saved; spending against targets; items needing attention | 3 |
| Trends | Lines per category or merchant over time | 3 |
| Income | By source and month; regularity | 3 |
| Cash flow | Flow diagram from income sources through categories to what was saved | 3 |
| Calendar | Daily spending as a heat map | 3 |
| Transactions | Searchable table with splits and the review queue | 3 |
| Drill-down | Nested blocks: category → merchant → item | Category and merchant in 3; items in 7 |

The overview grows as stages land:

```
┌ Croesus ───────────────────────────── [USD|EUR]  Dec 2026 ▾  🔒 ┐
│ Income        Spending       Saved          Net worth      (5)   │
│ $6,420        $4,180         $2,240 (35%)   $48,300  ▲ $1,900    │
├──────────────────────────────────┬───────────────────────────────┤
│ Spending vs target          (3)  │ Cash flow this month     (3)  │
│ Housing   ████████████░  $1,650  │ Salary ━━━┓                   │
│ Food      ███████░░░░░░  $  610  │ Other  ━━━╋━━ Housing         │
│ Transport ███░░░░░░░░░░  $  240  │           ┣━━ Food            │
│ …                                │           ┗━━ Saved           │
├──────────────────────────────────┼───────────────────────────────┤
│ Coming up (14 days)         (5)  │ Suggestions       (3, grows)  │
│ 12 Dec  Rent            €1,100   │ • 42 transactions to review   │
│ 15 Dec  Car loan        $  312   │ • Restaurants up 30% on avg   │
│ 18 Dec  Electricity     €   74   │ • Last backup was 9 days ago  │
└──────────────────────────────────┴───────────────────────────────┘
        (numbers in brackets: the stage in which each panel appears)
```

Screen designs are shown to the owner for approval at the start of stage 3.

### 11.6 Items: receipts and invoices

**Getting them in.** Every route ends as a file in the inbox folder.

| Route | How | Limits |
|---|---|---|
| iPhone photo, at the Mac | In Finder, right-click the inbox folder → *Import from iPhone* → *Take Photo* or *Scan Documents* | The phone must be beside the unlocked Mac, on the same Apple account. Whether anything is stored in iCloud on the way is unconfirmed (check 7). |
| iPhone photo, away from the Mac | Photograph now; later AirDrop the photos to the Mac and drop them on the app | AirDrop saves to Downloads. Photos taken with the ordinary Camera app sit in the photo library, and in iCloud if that is on. |
| Drag and drop, scanner | Drop files on the app or into the folder | |
| Email invoice | Save or drag one message (`.eml`) or its PDF into the folder, or import a mailbox export (`.mbox`) | Manual per message or per export |

**Reading them.** In order, stopping at the first that works:

1. Structured data embedded in the file (the electronic-invoice data some
   French and EU PDFs carry; order details inside some emails).
2. The text layer of a PDF.
3. On-device text recognition of the image (Apple Vision, French and English).

**Understanding them.** Deterministic, country-aware rules extract merchant,
date, total, tax and line items. US receipts are believed to list pre-tax prices
with sales tax and tip added at the end, French ones tax-inclusive prices with a
VAT table by rate; the rules are built from real layout samples, not from this
sentence. A result is accepted automatically only when the lines add up to the
total; otherwise it goes to a review screen with the picture beside the fields.

**Linking them.** A receipt is matched to a bank transaction by amount, date
window, merchant similarity and the card's last four digits, allowing for tips
and currency differences. Only when exactly one candidate remains does it link
automatically. Linking replaces the transaction's splits with the receipt's
items; this is logged and undoable in one step.

Anything arriving in the inbox is untrusted: files are size-limited, archives
are read in memory, outside references in XML are disabled, and email content
is read for data only, never displayed live or fetched. The readers are tested
with deliberately malformed input.

Text recognition sits behind an interface. On Linux the readers are tested from
saved recognition output, so only the Swift helper itself needs the Mac.

### 11.7 Budget and planning

- **Targets:** one monthly amount per category, in a currency the owner picks
  for that category, with optional rollover. Spending in the other currency
  counts against it at the rate for that day, or the nearest within seven days.
  Where no such rate exists, that spending is shown beside the target, uncounted. Simple targets arrive in stage 3;
  rollover and everything below in stage 5.
- **Goals:** "save X by date" and "keep X aside"; progress and the monthly amount needed.
- **Schedules:** recurring items. The app proposes one when the same payee
  appears at least three times at a regular interval with similar amounts; the
  owner confirms. One list drives the bill calendar, the forecast and scenarios.
- **Forecast:** projected balance per account for the next 90 days, with
  low-balance warnings.
- **Scenarios:** up to four named what-ifs compared against the baseline.
- **50/30/20** shown as a report overlay, not a separate budgeting system.

Reminders and warnings appear inside the app when it is opened. Nothing can
notify the owner while it is closed.

### 11.8 Debts

Each debt is a liability account with:

- type (credit card, student loan, car loan, mortgage, French *crédit
  immobilier*, *crédit à la consommation*, revolving credit, other);
- one or more rate periods, each with its rate, how the rate is quoted (a US
  APR and a French TAEG are not the same measure; check 14), and whether it is
  a true 0% offer or deferred interest and when it ends;
- either a computed repayment schedule (US fixed-rate loans) or the lender's own
  schedule, typed in or imported (French loans, including borrower insurance
  and the early-repayment charge).

Views and tools:

- Balances over time, interest paid, payoff date at the current pace.
- **Payoff planner** comparing three orders side by side: highest rate first
  (cheapest); smallest balance first (quickest wins); and a hybrid, which is
  smallest balance first unless another debt's rate is more than an owner-set
  gap higher (default 5 points). Deferred-interest deadlines always come first.
- US card behaviour modelled from the published rules: daily interest, loss of
  the grace period, how payments above the minimum are applied.
- **Pay down or invest:** compares paying extra on a debt with investing the
  same money, at a return the owner sets. It shows both outcomes under those
  assumptions and makes no recommendation of its own.

### 11.9 Capital: saving and investing

**In stage 5** (the figures that answer "how much can I put to work"):

- **Savings rate:** income minus spending, divided by income, for the period.
  Spending means expense categories including interest and fees; transfers
  between own accounts, loan principal and money moved into investments are not
  spending. The definition is shown and adjustable. Until stage 6 a loan
  payment counts wholly as debt repayment unless the owner splits it; the
  interest share is separated automatically once debts exist.
- **Emergency cushion:** a number of months, set by the owner, of average
  essential spending over the last six months. Essential categories are marked
  in the category list.
- **Investable surplus:** cash on hand, minus the cushion, minus scheduled
  payments due in the next 30 days, minus money set aside for goals.
- **Balances entered by hand** for accounts no connection reaches (French
  savings accounts, retirement and brokerage accounts, loans), giving net worth over time.
- **Where the next dollar or euro goes:** an ordered list the owner writes, at
  the level of account *types*. The app ships it empty with examples. It never
  names a security.

**In stage 9** (optional; the owner confirms they want it):

- **Holdings:** entered by hand or imported from broker files; prices from
  statements and manual entry. Online price lookup is not built, because it
  would reveal what the owner holds.
- **Other capital:** assets valued by hand (a stake in a business, property).
- **Performance and allocation:** time-weighted and money-weighted returns in
  both currencies; allocation by type, currency and country.
- **Account types** with their contribution limits and regulated rates, held in
  the parameters file (11.11).

### 11.10 Credit

The two countries are different problems, so there are two views.

**United States: a document vault and a tracker.**

1. **Import, never fetch.** The owner downloads each bureau's free report from
   AnnualCreditReport.com (available weekly) and drops it in. The site is
   believed to work online only from inside the US (check 11). If the owner can
   only get reports by post, they are photographed and the figures typed in
   beside the picture.
2. **Three readers, one shape.** A reader per bureau turns the report into the
   same structure: identity lines, accounts (limit, balance, status, dates,
   payment history), inquiries, collections, public records. The readers are
   built from layout descriptions (9.9). Layouts change, so every import ends on
   a review screen and full manual entry always works.
3. **Differences are the point:** what changed since the last report, and what
   differs between bureaus. That is how errors and fraud show up.
4. **Utilisation** per card and overall, from balances and limits (limits typed
   in or read from a report), with the 30% and 10% markers the US consumer
   regulator describes, and an in-app reminder before each statement closes.
5. **Score log:** scores typed in with date, model, bureau and source. The
   published factor weights are shown as explanation only.
6. **Guidance cards:** short, dated, each quoting the regulator with a link.

**France: the published rule and common lender checks, computed locally.**
France is believed to have no credit score, only Banque de France registers of
payment incidents (check 12). Each bank also applies its own undisclosed
judgement, so the app shows the measures a bank is known to look at and says
plainly that a bank's decision can differ.

1. **Debt-service ratio for a home loan:** all loan payments including borrower
   insurance, divided by income, against the 35% ceiling; loan length against
   the 25-year limit; a what-if for a new loan. **Income is typed in by the
   owner** (net before income tax, for the household), not inferred from
   deposits, which arrive after tax is withheld.
2. ***Reste à vivre*:** what is left each month after housing and debts.
3. **Account conduct over three months:** days overdrawn, lowest balance,
   rejected payments, incident fees, salary regularity, monthly saving.
4. **Down payment:** as a share of price plus fees, and savings left afterwards.
5. **Usury check:** compares a loan offer's TAEG with the current legal maximum.
6. **Banque de France log:** date and result of each time the owner checks their
   own file, with the scanned reply.

### 11.11 Parameters: one dated, sourced file

Every outside number the app relies on lives in `data/parameters/`, each with
the value, the dates it is valid for, a link to the primary source and the date
someone last checked it. **No figure enters this file from memory**; each is
verified against its primary source when added.

The app shows the "last checked" date beside any figure it uses and raises a
suggestion when one is overdue. Updating a figure means a small change to that
file and a new build; whoever builds next does it.

### 11.12 Suggestions

A list of plain rules, run locally over the owner's own data. No AI model, no
outside call. Each suggestion states what it noticed, the numbers behind it, the
rule that fired, and the source of any threshold. Each can be done, snoozed or
dismissed. Wording is always "under your settings", never a promise.

The rule runner and the first rules arrive in stage 3. **Each later stage adds
its own rules**, so suggestions never wait for the end.

| Stage | Example |
|---|---|
| 3 | "42 transactions are waiting for review." |
| 3 | "Restaurants are 30% above your six-month average." |
| 3 | "Your last backup off this Mac was 9 days ago." |
| 4 | "BNP Paribas access expires in 9 days." |
| 5 | "Three subscriptions went up in price this year." |
| 5 | "Your savings rate was 8% this quarter against your 15% target." |
| 5 | "You hold $1,400 above your cushion and coming bills." |
| 6 | "The 0% offer on Card B ends in 45 days with $1,200 left." |
| 6 | "Paying $150 more a month on the car loan ends it 11 months sooner and saves $640." |
| 8 | "Card A will report at 62% of its limit on the 14th. Paying $420 before then brings it under 30%." |
| 8 | "It has been four months since your last Experian report." |
| 8 | "Your home-loan debt ratio would be 37%, above the 35% ceiling." |
| 8 | "Your current account was overdrawn on 6 days in the last three months." |

## 12. Data model (outline)

Amounts are whole numbers of the smallest currency unit, with a currency code.
No floating-point money anywhere.

| Group | Records |
|---|---|
| Accounts | institutions; connections (service, state, consent expiry, last sync, last error); accounts (type, currency, country, whether a French deferred-debit card and which account settles it) |
| Ledger | transactions (account, dates, amount, unchangeable original description, cleaned description, payee, pending/posted, source, source identifier, fingerprint, import batch, transfer partner); splits (transaction, category, amount, optional item) |
| Reference | categories (two levels; kind: income, expense, transfer, saving, debt; essential or not); payees and aliases; ordered rules; exchange rates |
| Import | import batches (file hash, profile, counts, undone-at); raw records (every original field, row number); import profiles |
| Documents | documents (kind, vault file, hash, recognised text, source); document items (description, quantity, unit price, amount, tax rate, tax, category); links between documents and transactions |
| Planning | targets (month, category, currency, amount, rollover); schedules; scenarios; goals |
| Debts | debt details per liability account; rate periods; lender schedules |
| Capital | balances entered by hand; later: securities, holdings, investment transactions, prices, other assets |
| Credit | credit reports (bureau, date, document); credit accounts, inquiries, public records, collections; score log; Banque de France checks |
| System | parameters; suggestions and their state; secrets; settings; a local log |

Design rules:

- **One currency per account.** A transfer between a USD and a EUR account is
  two linked transactions, each in its own currency.
- **Every transaction has at least one split.** Splits spread a payment over categories and items.
- **Original descriptions are never altered.**
- **Every import is a batch that can be undone.**

## 13. Working across tools

- **`AGENTS.md`** holds all build instructions and the rules in 9.9. Most coding
  tools read it. **`CLAUDE.md`** contains one line importing it.
- **`docs/plan.md`** lists the stages as tasks with checkboxes. Each task names
  its files, the command that proves it works, and what "done" means, so it can
  be picked up cold.
- **`docs/progress.md`** is an append-only log. Whoever stops work writes what
  was finished, what is half-done, and what comes next.
- **`docs/owner-answers.md`** is where the owner's answers are recorded. A task
  that depends on an unanswered question proceeds on the stated fallback and
  notes it in the progress log.
- **`justfile`** targets are the only way anything is run.
- **`.devcontainer/` and `scripts/setup-linux.sh`** recreate the build machine anywhere.
- **Automated checks** run on every push on Linux. A Mac job that builds the
  app and the text-recognition helper and runs them on invented data runs on
  demand and for every release build.
- **What passes between owner and builder** goes through the coding tool's
  conversation and is then recorded in the repository by the builder: screen
  designs under `docs/screens/`, the category list in `data/categories/`,
  layout samples under `fixtures/`, and the owner's hands-on results as an
  entry in `docs/progress.md`.
- **Invented data** comes from a generator script.

## 14. Testing

| Level | What | Where |
|---|---|---|
| Unit | Calculations (interest, schedules, ratios), parsers, matching | Linux and Mac |
| Sample files | One file per bank layout and format; credit-report layouts; saved text-recognition output | Linux and Mac |
| Published examples | Regulatory worked examples for card interest and loan schedules | Linux and Mac |
| Storage | Key wrapping, wrong passphrase, tampered header, recovery key, rotation, lock, upgrade, backup and restore; a vault made on Linux opens on the Mac and the reverse | Linux and Mac |
| No plaintext on disk | The marker-string search in 9.3 | Linux in full; Mac without the viewing step |
| Network policy | The whole app run in a sealed network that records every connection (9.5), from stage 3 | Linux only |
| Connectors | Recorded test-mode responses with credentials scrubbed; SimpleFIN's public demo; Enable Banking's mock banks | Linux |
| Malformed input | Readers for files, receipts, invoices and email given deliberately broken input | Linux |
| Interface | Automated browser tests against the test server; they fail on any request to an outside address | Linux |
| Mac build | Build the app and helper; run on invented receipts | GitHub's Mac build service |
| Hands-on | Unlock, import a file, read a receipt photo, lock | The owner's Mac |

## 15. To confirm before the affected part is built

The research ran out of web-search allowance partway through. Anything below
rests on earlier knowledge or on search summaries, not on a source read
directly. `docs/research/verification.md` has the detail.

| # | Check | Who | Before stage |
|---|---|---|---|
| 1 | Which banks, card issuers and account kinds the owner has in each country, and which file formats each offers (owner questions 1–3). Fallback: the mapping screen. | Owner | 2 |
| 2 | That US banks are dropping OFX downloads and French banks offer CSV/OFX/QIF as described (from search summaries only) | Builder, from layout samples | 3 |
| 3 | A downloaded, unsigned app opens on the owner's Mac after approval in settings. If not: a paid Apple developer account (about $99 a year) or a build on the owner's own Mac. | Owner | during 0 |
| 4 | The Mac model, and its macOS version (structured document recognition needs macOS 26 or later) (owner question 4) | Owner | 3 |
| 5 | ECharts' flow and nested-block charts work under the strict content policy | Builder | 3 |
| 6 | What return address Enable Banking accepts that cannot reach a real website; which sign-in hosts belong on the list of addresses the app may hand to the browser | Builder, test mode | 4 |
| 7 | *Import from iPhone* into the inbox folder works on the owner's devices, reads French well, and does not pass through iCloud. Fallback: drag and drop. | Owner | 7 |
| 8 | Receipt layout conventions in each country; which emails carry structured order data | Builder, from invented samples and safe diagnostics | during 7 |
| 9 | Whether the Mac's sandbox works with a locally approved build, to close the dependency gap in 9.5 | Builder with the owner | later |
| 10 | Where the owner lives most of the year (owner question 6) | Owner | 4 |
| 10b | Whether the owner has US credit files and a US mailing address (owner question 13) | Owner | 8 |
| 11 | AnnualCreditReport.com is reachable from where the owner is, and what each bureau's download looks like today (a real PDF? selectable text?) | Owner | 8 |
| 12 | France has no credit score or positive register; how one checks one's own Banque de France file | Builder, from official French sources | 8 |
| 13 | Current French home-loan figures (35%, 25 years) and the quarterly usury rate | Builder, from official sources | 8 |
| 14 | How a French TAEG and a US APR are each defined | Builder, from official sources | 6 |
| 15 | Every contribution limit and regulated rate | Builder, from official sources | 9 |
| 16 | That the business aggregators (Powens, Bridge, Tink, TrueLayer, Salt Edge) have no personal tier, and whether any other service for individuals has appeared | Builder | 4 |
| 17 | GitHub's current allowance and rate for Mac build time on a private repository | Builder | 0, if the repository is made private |

## 16. Stages

Each stage ends with its tests passing and an entry in the progress log.
Stages 0 and 3 onwards also end with something the owner can run; stages 1 and
2 end with a short report, because there is no window yet. Sizes are rough guesses, useful for
comparing stages with each other: S is about one working session with a coding
tool, M two to three, L four or more.

### First release

| # | Stage | Size | Needs the owner | At the end |
|---|---|---|---|---|
| 0 | **Foundations.** Project skeleton, entry points, tool instructions, build-machine scripts, automated checks, invented-data generator, and a bare Mac build to prove the download route (check 3) | S | Briefly: downloads and opens the bare app | The checks pass, the repository explains itself, and an empty app opens on the Mac |
| 1 | **Encrypted vault.** Database, keys, unlock and lock, recovery key, rotation, upgrades, backup and restore. Ends with a security review. | M | No | A vault can be created, locked, restored; a wrong passphrase and a tampered header both fail |
| 2 | **Ledger and file import.** Accounts, transactions, splits, two currencies, exchange-rate table, transfers; CSV, OFX/QFX, QIF; matching; review queue; undo; open-format export; the layout-sample tool | L | No (check 1 helps; fallback: mapping screen) | Invented bank files in every format import cleanly and without duplicates |
| 3 | **The app and its charts.** Mac window, unlock and auto-lock, categories, payees, rules, simple targets, every view in 11.5, suggestion runner and first rules, network policy and its sealed-network test (the allowed list is still empty), the Mac build of the real app | L | Yes: approves screens, installs the app, imports their own files, makes layout samples | The owner opens the app on the Mac and sees their spending visually |

### Core additions

| # | Stage | Size | Needs the owner | At the end |
|---|---|---|---|---|
| 4 | **Bank connections.** Connector interface, SimpleFIN, Enable Banking, consent tracking, automatic central-bank rates. Ends with a security review. | L | Yes: registers a throwaway Enable Banking test application for the builder; later signs up and links real banks | US and French accounts sync |
| 5 | **Planning and capital figures.** Rollover, goals, schedules, bill calendar, forecast, scenarios; savings rate, cushion, investable surplus, balances by hand, net worth | M | No | The owner sets targets, compares plans, and sees how much is free to invest |
| 6 | **Debts.** Debt records, schedules, payoff planner, pay-down-or-invest | M | Enters their debts | A payoff plan for every debt |
| 7 | **Receipts and invoices.** Inbox folder, text-recognition helper, receipt and invoice readers, linking, item drill-down | L | Yes: tests iPhone import, makes layout samples | A photographed receipt shows as items in the spending view |
| 8 | **Credit.** US report import, comparison, utilisation, score log, guidance; the French view | L | Yes: pulls reports, makes layout descriptions | Bureau reports import; the French lender's view is shown |

### Optional

| # | Stage | Size | Needs the owner | At the end |
|---|---|---|---|---|
| 9 | **Investments.** Holdings, broker file import, other assets, returns, allocation, account types and limits | L | Confirms they want it | Investment performance alongside everything else |

**The owner is the only tester of the real Mac app.** No coding tool runs it:
interface tests run on Linux, and real bank links are made only by the owner.
In stages 3, 4, 7 and 8 expect several rounds of download, try and report.

### Possible later additions (not in the stages; the owner opts in to each)

| Addition | Cost or risk in one line |
|---|---|
| Plaid as a second US connection | Fetches card limits, rates and holdings automatically; free plan is capped at 10 connections for life and may be open only to US residents |
| Fingerprint unlock | Needs a test on the owner's Mac; may need a paid Apple developer account (about $99 a year) |
| Running inside the Mac's sandbox | Closes the dependency gap in 9.5; Mac-only work, untested |
| "Import from iPhone" inside the app | Mac-only code |
| A capture page the iPhone opens by QR code | Opens a listener on the home network; needs its own security design |
| Direct mailbox access | Holds a mailbox password and adds a host; needs its own security design |
| A Mail rule that saves invoices to the inbox | Leaves plain files waiting; needs a script tested on the owner's Mac |
| Amazon order-history import | The export format is unverified and changes |
| A local learner for categories | Trained only on the owner's history |
| A dispute tracker for credit-report errors | Small |
| A year-end report of foreign-account balances | Lists balances only; no tax rules |
| Reminders exported to the calendar | So warnings reach the owner while the app is closed |

## 17. What the owner does themselves

**Once**

- Turn on FileVault if it is off.
- Choose the passphrase (or accept the generated one); write down the recovery
  key and keep it somewhere safe; pick a backup destination off the Mac.
- Answer the questions in `docs/owner-answers.md`.
- Create an account with SimpleFIN Bridge ($15 a year) and link US banks there.
- Register with Enable Banking (free), upload the public key the app produces,
  and link each French account in its control panel.
- Type in what no connection supplies: card limits, rates and statement dates;
  French loans; savings and investment balances.
- On the Mac, run the layout-sample tool on one file per bank, and send the result.
- Categorise the first import by hand. With a year or more of history and no
  rules yet, expect hours, not minutes. Rules build up as this is done.

**Recurring**

| Task | How often |
|---|---|
| Work through the review queue | Weekly; a few minutes once rules have built up |
| Re-approve each French bank | About every 180 days |
| Download statement files for accounts with no connection | Monthly |
| Photograph or drop in receipts and invoices | As they happen |
| Download credit reports and drop them in | Monthly to quarterly |
| Log credit scores | When one is shown to them |
| Update balances entered by hand | Monthly |
| Delete downloaded statements and reports after importing them | Each time |
| Start a maintenance session with a coding tool (updated figures, changed bank layouts, security fixes) | At least quarterly; uses AI allowance |
| Download the new build and approve it in macOS settings | After each maintenance session; there is no auto-update |
| If the Mac is lost or a backup leaks: follow the in-app checklist to disable each bank connection on the service's own site | If it happens |
| Lock the Mac's screen when leaving it | Always |

## 18. Left to the builder

- Exact table and column definitions, and how the database is upgraded.
- The list of commands between interface and core, within the rules in 9.4 and 9.5.
- How locking tears processes down, provided the outcome in 9.2 holds.
- The interface's component library and styling approach.
- The format of import-profile files and of rule definitions.
- The wording of screens and suggestions, within 11.12's rule on tone.
- The default category list (shown to the owner in stage 3).
- How the recovery key is displayed (character groups or words).
- Which of the unverified libraries in 10.3 to adopt.

---

## Appendix A. Working notes for the connectors and platform

Detail and sources are in `docs/research/`. Marks: **[read]** taken from the
service's own pages on 2026-12-10; **[unverified]** from memory or third parties.

**SimpleFIN Bridge**

- A setup token is claimed once to obtain the access address. **[read]**
- Pass `version=2` explicitly; version 2 changed the error and connection fields. **[read]**
- No more than 24 requests a day, or the token may be disabled. **[read]**
- Each request covers at most 90 days; step backwards until a window is empty.
  History depth varies by bank. **[read]**
- Use a 5-day overlap and a random minute for scheduled fetches. **[read]**
- Accounts carry no type; the owner classifies them. **[read]**
- Transaction identifiers have reportedly been reissued at one bank; never rely
  on the identifier alone. **[unverified]**
- A public demo token exists for tests. **[read]**

**Enable Banking**

- Every call carries a token signed with the app's private key (RS256), valid at
  most 24 hours. **[read]**
- Test and production are separate applications; a test one cannot be promoted. **[read]**
- Each account is approved twice: once in the control panel, once through the
  app's own flow. Accounts not approved in the control panel come back empty. **[read]**
- The return address must be registered in advance and is reportedly required to
  be a secure address. **[unverified]**
- First fetch uses the "longest" strategy; later ones the default. Follow the
  continuation value until it is empty. Some banks repeat it, causing duplicates. **[read]**
- Consent is at most 180 days at almost every French bank (90 at one). Renewal
  changes the session and account identifiers; match accounts by the stable
  account fingerprint. **[read]**
- Many banks allow about 4 fetches a day when the customer is not present. The
  app sends no customer-presence details and stays within that limit. **[read]**
- After a rate-limit error, wait 6 hours. **[read]**
- The bank-list call for France also returns some non-French rows; filter by country. **[read]**
- Deferred-debit cards appear as separate card accounts. **[unverified]**

**Plaid (later addition)**

- Free plan: 10 connections for life; removing one does not restore it. For new
  US or Canada developer accounts. **[read]**
- Use the hosted sign-in page and poll for the result; no public server needed. **[read]**
- Request the maximum history (730 days) at first link; it cannot be changed later. **[read]**
- Repair a connection in place; linking again uses up another of the ten. One
  brokerage allows a single active connection. **[read]**

**Platform**

- The Tauri file picker on the Mac ignores file-type filters; check types after selection. **[read from source]**
- A file picker inside the app does not offer the iPhone camera; that needs Mac-only code. **[read from source]**
- The bundled database package carries several licence notices to reproduce in the app. **[read]**
- Apple's structured document recognition is available only from Swift, on macOS 26 or later. **[read from source]**
- Tauri's standard interface test driver does not work on the Mac; interface
  tests run on Linux against a different browser engine, so the interface must
  avoid engine-specific features. **[unverified]**
