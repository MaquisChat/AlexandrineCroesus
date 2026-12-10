# Croesus — personal finance app: design

- **Date:** 2026-12-10
- **Status:** draft, awaiting the owner's approval
- **Working name:** Croesus (after the repository; rename freely)
- **Next document:** an implementation plan, written only after this design is approved

This document is the scope. It is written so that a capable builder, human or
AI, using any coding tool, can plan and build from it without talking to the
person who wrote it. Nothing in it depends on a particular AI assistant.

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
3. **Free up capital**: know how much is safely available to invest, and track
   what has been invested.
4. Do all of this **without handing their financial life to a cloud service**.

## 3. The owner's setup (facts they gave)

| Fact | Value |
|---|---|
| Users | One person, for their own money |
| Countries | United States and France (accounts and cards in both) |
| Currencies | USD and EUR |
| Computer | Mac |
| Phone | iPhone (for photographing receipts) |
| Where the code lives | This repository, `MaquisChat/AlexandrineCroesus` |
| How it gets built | AI coding tools, often in a Linux cloud session; the owner wants to be able to switch tools mid-build |

## 4. Goals, non-goals, anti-goals

### Goals

- Bank activity from connected accounts **and** from downloaded files, in both countries.
- Income and spending by category, by merchant, and by item.
- Visual views first: the charts are the product, not an afterthought.
- Budgeting, bill calendar, cash-flow forecast, goals and what-if scenarios.
- A section for ongoing debts with payoff planning.
- A credit section: imported US bureau reports, and a French lender's-eye view.
- A capital section: savings rate, emergency fund, investable surplus, holdings, net worth.
- Suggestions to improve credit and boost savings, each one explainable.
- Encrypted by default; everything stored locally.
- A repository any tool or person can pick up and continue.

### Non-goals (deliberately out of scope)

- More than one user, shared households, or syncing between devices.
- An iPhone app, or Windows/Linux versions. (The core stays portable; only the Mac is targeted.)
- Moving money: no payments, transfers or trades. The app is read-only towards banks.
- Tax calculation or filing. Cross-border obligations are flagged, never computed.
- Fetching credit reports automatically, or computing a credit score.
- Recommending specific securities.
- Business bookkeeping.
- A cloud backup or hosted version.

### Anti-goals (these make it a failure even if it "works")

- Personal financial data leaving the Mac to anything except the bank-connection
  services the owner switched on. That includes telemetry, crash reporting,
  remote fonts or scripts, and cloud AI.
- Real financial data in the repository, in a cloud build session, in logs, or
  in test fixtures.
- Anything sensitive stored unencrypted: database, receipts, statements, backups.
- False certainty: an invented credit score, a promised score gain, a "buy this".
- Silent data damage: duplicated or dropped transactions that cannot be traced and undone.
- Lock-in: data that cannot leave in open formats, or a build only one tool can continue.

## 5. Constraints

1. **Local and encrypted.** Storage is on the Mac, encrypted at rest, unlocked by the owner.
2. **Third parties are unavoidable for bank connections.** No bank in either
   country gives an individual direct programmatic access. A licensed
   intermediary always sits in the middle and sees the transactions in transit.
   Downloaded files are the only fully local route. The app offers both.
3. **Banks do not report items.** Bank data is date, amount and a merchant
   description. Item detail exists only on receipts and invoices.
4. **Individuals cannot pull their own credit report by API.** US reports are
   downloaded by hand. France has no credit score at all.
5. **Most of the build happens on Linux.** Whatever can only be built or tested
   on a Mac must be small, isolated and optional for the rest to work.
6. **The cloud build environment never sees real data or real keys.** It works
   with invented data and the services' test modes only.

## 6. Approaches considered

| Approach | What it is | Trade-off | Verdict |
|---|---|---|---|
| **A. Tauri desktop app** | A Rust core holding all logic, encryption and networking; a thin Mac window showing a bundled web-style interface | Nearly everything builds and tests on Linux. Mac-only pieces (final packaging, Touch ID, Apple text recognition) are small and separate. Apple integration needs a little native code. | **Chosen** |
| B. Native Swift app | SwiftUI interface, Apple frameworks throughout | Best Apple integration (camera hand-off, text recognition, Keychain). The interface and all security code build only on a Mac, so cloud sessions and most tools cannot carry the work. | Rejected: breaks the switch-tools requirement |
| C. Local web app | A server on the Mac, used through the ordinary browser | Easiest to build anywhere. Weakest security: other local programs and hostile web pages can reach it; no Keychain, no dependable auto-lock. | Rejected for real data; kept as a test-only mode |
| D. Extend Actual Budget | Fork the leading open-source budgeting app | Mature budgeting. No two-currency support, no encryption at rest by default, no credit, debt-planning or item features. | Rejected |

The owner handed over the "how"; approach A is the designer's pick. Any of this
can be overruled at review.

## 7. Who decided what

### Decided by the owner

- Connect to banks, with downloaded files as an option.
- Item-level spending from photographed receipts and from email invoices.
- Import the free credit-bureau reports.
- United States and France; Mac; iPhone.
- Security first: encrypted by default, everything local.
- The scope must work with Claude or with another tool.
- The app is written into this repository.

### Decided by the designer (overrule any of these)

| Call | Reason |
|---|---|
| Tauri 2, Rust core, TypeScript interface | Section 6 |
| US banks: SimpleFIN Bridge first; Plaid's free plan as an optional second | SimpleFIN is cheap, read-only and simple. Plaid adds card and investment detail but is capped at 10 connections for life. |
| French banks: Enable Banking, personal mode | The only service still open to individuals |
| Unlock by passphrase first; Touch ID later | A Touch ID–protected key needs a test on the owner's Mac and possibly a paid Apple developer account |
| Budget by monthly targets with optional rollover, not "assign every dollar" | The owner's aim is seeing and strategising; targets need far less upkeep. The data model leaves room for envelopes later. |
| Reports switchable between USD and EUR; USD by default | Two currencies, one owner |
| No AI model inside the app | Keeps data local and suggestions explainable. An on-device model may be added later, off by default. |
| No background process; syncing happens while the app is open | Smaller attack surface, simpler to reason about |
| Credit scores are logged by hand, never calculated | The formulas are private; an invented number would mislead |
| Receipts arrive through a watched folder first | Works with the iPhone today with no extra code and no network listener |
| Email invoices arrive as dropped-in files first; mailbox access is opt-in later | No mailbox password held by default |
| English interface, French official terms kept in French | The owner writes in English; French terms (TAEG, FICP, Livret A) have no good translations |

## 8. Architecture

### 8.1 Parts

```
┌──────────────────────────────────────────────────────────────┐
│  Mac app window (Tauri shell)                                │
│  ┌────────────────────────────────────────────────────────┐  │
│  │ ui/   TypeScript + React, bundled, no network access   │  │
│  └──────────────────────┬─────────────────────────────────┘  │
│                         │ small set of typed commands        │
│  ┌──────────────────────┴─────────────────────────────────┐  │
│  │ core/  (Rust, no Tauri dependency)                     │  │
│  │  vault · ledger · import · connectors · documents      │  │
│  │  budget · debts · credit · capital · suggestions       │  │
│  │  net (the only code allowed to open a connection)      │  │
│  └───────┬──────────────────────────────┬─────────────────┘  │
│          │                              │                    │
│   encrypted database            encrypted document files     │
└──────────┼──────────────────────────────┼────────────────────┘
           │                              │
   ocr-helper (Swift, Mac only)     cli (same core, no window)
```

- **core** — every rule, calculation, parser and the storage layer. It has no
  dependency on the window toolkit, so it builds and tests anywhere.
- **cli** — a command-line program over the same core, for tests, scripted
  imports and recovery.
- **app** — the thin Tauri shell: window, menus, auto-lock hooks, and a short
  list of commands that pass requests to the core.
- **ui** — the interface. It talks only to the core's commands. It cannot open
  network connections of its own.
- **ocr-helper** — a small Swift command-line program that reads text from an
  image using Apple's on-device recognition and prints the result. It is the
  only part that needs a Mac to build.
- **dev server** — the same core behind a local web address, so automated tests
  can drive the interface on Linux. It refuses to open anything but an
  invented-data vault.

### 8.2 Repository layout

```
AGENTS.md            instructions for any coding tool (single source)
CLAUDE.md            one line that imports AGENTS.md
README.md            what this is, how to run it
justfile             the only entry points: setup, test, lint, dev, e2e, mac-build
docs/
  superpowers/specs/ this design
  plan.md            staged task list with checkboxes
  progress.md        append-only log: what was done, what is next
  decisions/         short dated notes when a design call changes
crates/
  core/  cli/  app/
ui/
ocr-helper/          Swift package (Mac only)
data/
  parameters/        dated, sourced figures (limits, rates, thresholds)
  categories/        default category list
  import-profiles/   one file per bank export layout
fixtures/            invented data only, generated by a script
scripts/             setup-mac.sh, fixture generator, checks
.github/workflows/   automated checks
```

### 8.3 Technology (versions current in December 2026; pin in lockfiles)

| Need | Choice | Note |
|---|---|---|
| App shell | Tauri 2.13.x | Tauri 3 is alpha only; keep the Tauri layer thin |
| Core language | Rust (stable) | |
| Database | SQLite with SQLCipher, through `rusqlite` 0.43 with `bundled-sqlcipher` | BSD-licensed. On the Mac leave `OPENSSL_DIR` unset so Apple's crypto is used. On Linux it needs OpenSSL headers. The `sqlcipher-src` crate is new and has a single owner: pin it and review it. |
| Passphrase hashing | Argon2id (`argon2` crate) | Never the crate defaults; see 9.2 |
| Encryption of files and wrapped keys | XChaCha20-Poly1305 | |
| Network client | `reqwest` with `rustls` | One instance, inside `core::net` only |
| Interface | TypeScript, React, Vite | Mainstream, so any tool can work on it |
| Charts | Apache ECharts 6.x, behind one wrapper component | Bundled, works offline, has Sankey and treemap |
| Text recognition | Apple Vision through `ocr-helper` | Fallback engine for Linux tests: Tesseract |
| Task runner | `just` | |
| Supply-chain checks | `cargo-deny`, `cargo-audit`, locked installs | |

## 9. Security and privacy

### 9.1 What this protects against, and what it does not

| Threat | Protection |
|---|---|
| Lost or stolen Mac | Database and documents are encrypted; the key exists only while unlocked |
| A copy of the data leaking through a backup or sync (Time Machine, a cloud drive) | Everything in the data folder is ciphertext. The app warns if its data folder sits inside a synced location. |
| Someone using the Mac while the owner is away | Auto-lock on idle, sleep and screen lock |
| The interface being tricked into contacting the internet | The interface has no network access; a strict content policy allows only the app's own files |
| The app contacting an unexpected server | One network module with a built-in list of allowed hosts; redirects refused (9.5) |
| A poisoned dependency | Pinned versions, few dependencies, install scripts off, audits in the automated checks |
| Sensitive data in logs | Secrets are wrapped in a type that cannot be printed; logs carry counts and identifiers, never amounts, descriptions or tokens |
| Real data reaching a cloud build session | Rule plus guards: the dev server opens only invented-data vaults; the repository rejects anything that looks like a key or a real export |

**Not protected against:** malicious software running as the owner while the
app is unlocked. No desktop app can stop that. The design only shortens the
window (auto-lock, wiping keys from memory). **Also by design:** if both the
passphrase and the recovery key are lost, the data cannot be recovered by anyone.

### 9.2 Keys and unlocking

```
passphrase ──Argon2id──► key A ──┐
                                 ├─ each unwraps ─► data key (random, 256-bit)
recovery key (shown once) ──HKDF─► key B ──┘                │
                                                            ├─► opens the database
                                                            └─► (via stored vault key) decrypts document files
```

- The **data key** is random and never derived from the passphrase. Changing
  the passphrase re-wraps the data key; nothing is re-encrypted.
- **Argon2id settings** are calibrated on the owner's Mac at setup to take
  roughly half a second to a second, and never go below 64 MiB of memory,
  3 passes, 4 lanes. The settings and salt sit in a small unencrypted header
  file next to the database so they can be raised later.
- The data key is given to SQLCipher as a raw key, so SQLCipher's own slower,
  weaker passphrase step is skipped.
- A **recovery key** (random, shown once at setup as groups of characters to
  write down) wraps the same data key.
- **Passphrase rules:** at least 12 characters; the setup screen suggests
  several random words and shows a strength estimate computed locally.
- **Locking** closes the database and overwrites keys in memory. Triggers: idle
  time (default 5 minutes, adjustable), sleep, screen lock, and a menu command.
- **Touch ID** is a later stage (stage 10). It must protect a real key, not just
  show a prompt, which the off-the-shelf plugin does not do on the Mac. It is
  built only after a short test on the owner's Mac shows what is possible
  without a paid developer account.

### 9.3 What is stored where

Data folder: `~/Library/Application Support/Croesus/`

| Item | Form |
|---|---|
| `vault.json` | Unencrypted header: format version, salt, Argon2id settings, the two wrapped copies of the data key. Contains no financial data. |
| `croesus.db` | SQLCipher database: everything structured |
| `vault/` | One encrypted file per document (receipt photo, invoice, statement, credit report, original import file) |
| `backups/` | Encrypted snapshots |

Each document file is encrypted with its own key, derived from a random vault
key that is stored inside the database. Original files are kept so that data
can be re-read when a parser improves.

The **inbox folder** (`~/Croesus Inbox/`, deliberately outside `Documents`,
which may sync to iCloud) is the one place plain files exist briefly. The app
takes each file in, encrypts it into the vault and deletes the original at once.

### 9.4 Secrets

Bank-connection secrets (the SimpleFIN access address, Plaid client secret and
tokens, the Enable Banking private key and session identifiers) live in a
secrets table inside the encrypted database. They are never written to config
files, environment variables or logs, and never exist in the repository or a
cloud session.

### 9.5 Network policy

The app makes **no network connection at all** until the owner switches on a
feature that needs one. The complete list, built into the program:

| Host | Used for | What is sent |
|---|---|---|
| `beta-bridge.simplefin.org` | US accounts (SimpleFIN Bridge) | The access credential; requests for balances and transactions |
| `api.enablebanking.com` | French accounts (Enable Banking) | A signed request; for owner-triggered syncs, the Mac's IP address, which the banks require |
| `production.plaid.com` | US accounts, optional (Plaid) | Client credentials and tokens |
| `www.ecb.europa.eu` | Daily EUR/USD reference rate, optional | Nothing personal |

Rules:

- One module owns the only network client. It checks every request against the
  list, refuses redirects, and resolves only listed names.
- Addresses handed back by a service (for example the SimpleFIN access address)
  are validated against the same list before use.
- Bank sign-in pages open in the owner's normal browser, never inside the app.
- No updater, no telemetry, no crash reporting, no remote fonts, images or scripts.
- Looking up prices for individual holdings would reveal what the owner holds,
  so it is not built in the first version (section 11.9).

### 9.6 Backups and export

- **Backup:** an encrypted, consistent copy of the database plus the document
  files, made on demand and before every migration. Restoring needs the
  passphrase or recovery key.
- **Export:** on demand, to open formats: CSV per table, and a plain-text
  double-entry journal (Beancount format) so the data can move to other tools.
  An export is plaintext by nature; the app says so and offers to encrypt the
  bundle with a passphrase.

### 9.7 Rules for whoever builds this

1. Never put real financial data, real exports, real reports or real keys into
   the repository, a cloud session, a test fixture, a prompt or a log.
2. Build and test against invented data (a generator script produces it) and
   the services' test modes.
3. Real connections are made only by the owner, on the Mac, inside the app.

## 10. Data model (outline)

Amounts are whole numbers of the smallest currency unit, with a currency code.
No floating-point money anywhere.

| Group | Records |
|---|---|
| Accounts | institutions; connections (service, state, consent expiry, last sync, last error); accounts (type, currency, country, whether a French deferred-debit card and which account settles it) |
| Ledger | transactions (account, dates, amount, unchangeable original description, cleaned description, payee, pending/posted, source, source identifier, fingerprint, import batch, transfer partner); splits (transaction, category, amount, optional item) |
| Reference | categories (two levels; kind: income, expense, transfer, saving, debt); payees and aliases; ordered rules |
| Import | import batches (file hash, profile, counts, undone-at); raw records (every original field, row number); import profiles |
| Documents | documents (kind, vault file, hash, recognised text, source); document items (description, quantity, unit price, amount, tax rate, tax, category); links between documents and transactions |
| Planning | budget targets (month, category, currency, amount, rollover); schedules (recurring items); scenarios; goals |
| Debts | debt details per liability account; rate periods (rate, convention, promotional type, dates); imported lender schedules |
| Capital | securities; holdings and lots; investment transactions; prices; exchange rates; other assets valued by hand |
| Credit | credit reports (bureau, date, document); credit accounts, inquiries, public records, collections; score log; disputes; Banque de France checks |
| System | parameters (value, valid dates, source link, date verified); suggestions and their state; secrets; settings; a local audit log |

Design rules:

- **One currency per account.** A transfer between a USD account and a EUR
  account is two linked transactions, each in its own currency; the rate is
  whatever the pair implies.
- **Conversion happens at display time**, from a local table of daily rates.
  Stored amounts are never converted.
- **Every transaction has at least one split.** Splits are how a single payment
  is spread over categories and items.
- **Original descriptions are never altered.** Cleaning and matching work on copies.
- **Every import is a batch that can be undone.**

## 11. Features

### 11.1 Getting data in: one pipeline

Every source (file, bank service, manual entry) feeds the same steps:

1. **Read** the source into raw records, keeping every original field.
2. **Normalise** into amount, currency, dates and description.
3. **Match** against what is already stored, in three layers:
   1. the source's own identifier, trusted only for sources shown to be stable;
   2. a fingerprint of account, date, amount and cleaned description, with a
      counter so two identical purchases on one day both survive;
   3. a loose match: same account, same amount, dates within about a week,
      similar description.
   Only a single clear match merges automatically. Two rows from the same file
   never merge. A pending item is replaced when its posted version arrives.
4. **Enrich** with payee and category (11.4).
5. **Review queue** for anything uncertain.

Transfers between the owner's own accounts are detected and linked so they
count as neither income nor spending. A French deferred-debit card is its own
account, so its purchases and the monthly settlement are not counted twice.

### 11.2 Downloaded files

| Format | Support | Note |
|---|---|---|
| CSV | Full, first | The only format every US institution still offers. Driven by per-bank profiles: encoding, delimiter, header fingerprint, date format, decimal mark, sign convention, column mapping. French files commonly use semicolons, decimal commas, day-first dates and older encodings. An unknown layout gets a mapping screen, never a guess. |
| OFX / QFX | Full | Both the older and newer forms; bank and card statements first. The statement's closing balance is used as a cross-check. |
| QIF | Best effort | No identifiers, no currency, ambiguous dates |
| PDF statements | Stored as documents only | Not parsed in the first version |

The OFX and QIF readers are written in-house: they are small, and the existing
libraries outside Python are young. The most valuable test material is one real
export per account and format from the owner's own banks, **with personal
details removed by the owner on their Mac** before it becomes a fixture.

### 11.3 Bank connections

All services sit behind one connector interface: link, list accounts, fetch
balances, fetch transactions since a date, report health and consent expiry,
revoke. Nothing else in the app knows which service supplied a transaction.

| | SimpleFIN Bridge | Enable Banking | Plaid (optional) |
|---|---|---|---|
| Covers | US banks, cards, brokerages | 132 French institutions, including all the large banks and neobanks | US banks, cards, brokerages |
| Cost to the owner | $15 a year | Free for a private person's own accounts | Free plan: 10 connections for life |
| Sign-up | Owner creates an account and links banks on the service's site | Owner registers an application and links each account in the service's control panel | Owner creates a developer account (new US/Canada accounts only) |
| Who sees the bank password | The service's data provider (MX) | Only the bank | Only the bank at the large institutions; Plaid at others |
| Who holds transaction data | MX keeps it; SimpleFIN relays it | Relayed, not stored, by Enable Banking | Plaid keeps it while connected |
| What the app stores | One access address | A private key made on the Mac, session identifiers | Client credentials, one token per connection, sync cursors |
| Data | Balances, transactions, basic holdings. No account type, card limit, APR or due date. | Balances and transactions for payment accounts. Usually not savings, loans or investments. | Balances, transactions (up to 24 months), card APR/limit/due date, holdings |
| Renewal | None | Each bank about every 180 days, by signing in again at the bank | Each bank about yearly |
| History | Varies by bank; fetched in 90-day windows stepping backwards | Often a year or more, but only within about an hour of approval; later only 90 days | Up to 24 months, fixed at first link |

Behaviour the app must have:

- **Sync timing.** Syncs run when the app is unlocked and on demand. No more
  than one scheduled SimpleFIN sync and two scheduled Enable Banking syncs a
  day, each overlapping the previous window by five days.
- **First link.** Fetch the deepest history immediately. For Enable Banking this
  must happen straight after each approval or re-approval.
- **Consent tracking.** Store each connection's expiry, warn two weeks ahead,
  show a clear "reconnect" state, and after a French re-approval re-match
  accounts by the service's stable account fingerprint.
- **Plaid safeguards.** Always request the maximum history at first link; repair
  a broken connection in place, never by linking again; show a counter and ask
  for confirmation before using one of the ten lifetime connections.
- **Errors per connection.** One bank needing attention must not stop the others.
- **Raw responses** are kept (encrypted) so data can be re-read later.

Returning from the bank to the app (Enable Banking): the service sends the
browser back to a pre-registered address, reportedly required to be `https`.
The baseline is a "paste the address you landed on" step, which always works.
A smoother hand-back is tried at the start of that stage (section 15).

Not used: GoCardless (closed to new accounts since July 2025), Teller (no
production route for individuals), direct bank interfaces (licensed providers
only), and the French business aggregators.

### 11.4 Categories, payees and rules

- A default two-level category list covering both countries, mapped to two
  published reference lists (Plaid's categories and the UN's COICOP) so
  incoming data lands sensibly. English names; the owner can rename anything.
- Payees: cleaned descriptions map to a payee through an alias table.
- **Rules first.** An ordered, visible list: "description contains X → payee Y,
  category Z". After a few consistent manual choices the app offers to create a rule.
- **Then a small local learner**, trained only on the owner's own history,
  applied above a confidence threshold. Below it, the item goes to review.

### 11.5 Seeing income and spending

Everything can be filtered by period, account, country and currency, and shown
in USD or EUR.

| View | Shows | Build order |
|---|---|---|
| Overview | This month's income, spending and amount saved; net worth; upcoming bills; items needing attention | first |
| Spending vs target | Bars per category against the month's target | first |
| Trends | Lines per category or merchant over time | first |
| Income | By source and month; regularity | first |
| Cash flow | Flow diagram from income sources through categories to savings and debt | second |
| Drill-down | Nested blocks: category → merchant → item | second |
| Calendar | Daily spending as a heat map | second |
| Transactions | Searchable table with splits, receipts and review queue | first |

Sketch of the overview:

```
┌ Croesus ───────────────────────────── [USD|EUR]  Dec 2026 ▾  🔒 ┐
│ Income        Spending       Saved          Net worth            │
│ $6,420        $4,180         $2,240 (35%)   $48,300  ▲ $1,900    │
├──────────────────────────────────┬───────────────────────────────┤
│ Spending vs target               │ Cash flow this month          │
│ Housing   ████████████░  $1,650  │ Salary ━━━┓                   │
│ Food      ███████░░░░░░  $  610  │ Other  ━━━╋━━ Housing         │
│ Transport ███░░░░░░░░░░  $  240  │           ┣━━ Food            │
│ …                                │           ┣━━ Debt payments   │
│                                  │           ┗━━ Saved           │
├──────────────────────────────────┼───────────────────────────────┤
│ Coming up (14 days)              │ Suggestions                   │
│ 12 Dec  Rent            €1,100   │ • Card A is at 62% of limit…  │
│ 15 Dec  Car loan        $  312   │ • BNP approval expires in 9d  │
│ 18 Dec  Electricity     €   74   │ • $1,400 above your cushion   │
└──────────────────────────────────┴───────────────────────────────┘
```

Screen designs are shown to the owner for approval at the start of the stage
that builds them.

### 11.6 Items: receipts and invoices

**Getting them in.** Every route ends as a file in the inbox folder:

| Route | How | When |
|---|---|---|
| iPhone photo | In Finder, right-click the inbox folder → *Import from iPhone* → *Take Photo* or *Scan Documents*. The photo travels phone-to-Mac. | First |
| Drag and drop, AirDrop, scanner | Drop files on the app or into the folder | First |
| Email invoice | Save or drag the email (`.eml`) or its PDF into the folder; a Mail rule can do this automatically | First |
| Mailbox export | Import an `.mbox` file | First |
| Amazon | Import the order-history file from Amazon's data export (amazon.com and amazon.fr) | First |
| "Import from iPhone" inside the app | A Mac-only menu item | Later |
| QR-code capture page | The Mac briefly serves a one-time page the iPhone opens | Later, opt-in |
| Direct mailbox access (IMAP) | Read-only, one folder, app-specific password | Later, opt-in |

**Reading them.** In order, stopping at the first that works:

1. Structured data embedded in the file (Factur-X/ZUGFeRD in French and EU PDF
   invoices; order markup inside emails).
2. The text layer of a PDF.
3. On-device text recognition of the image (Apple Vision, French and English).

**Understanding them.** Deterministic, country-aware rules extract merchant,
date, total, tax and line items. US receipts list pre-tax prices with sales tax
and tip added at the end; French receipts list tax-inclusive prices with a VAT
table by rate. A result is accepted automatically only when the lines add up to
the total; otherwise it goes to a review screen with the image beside the fields.

**Linking them.** A receipt is matched to a bank transaction by amount, date
window, merchant similarity and the card's last four digits, allowing for tips
and currency differences. Only a single clear match links automatically. Once
linked, the transaction's splits are replaced by the receipt's items, which is
what makes "spending by item" possible.

Text recognition sits behind an interface. On Linux the parser is tested from
saved recognition output, so only the Swift helper itself needs the Mac.

### 11.7 Budget and planning

- **Targets:** a monthly amount per category, in that category's currency, with
  optional rollover of what was left or overspent. USD and EUR targets are kept
  apart; the combined view converts for display.
- **Goals:** "save X by date" and "keep X aside"; progress and required monthly amount.
- **Schedules:** recurring items, detected from history and confirmed by the
  owner, or entered by hand. One list drives the bill calendar, the forecast and scenarios.
- **Forecast:** projected balance per account for the next 90 days or more,
  with low-balance warnings.
- **Scenarios:** up to four named what-ifs compared against the baseline
  ("pay €300 more a month on the loan", "cancel these subscriptions").
- **50/30/20** shown as a report overlay, not a separate budgeting system.

### 11.8 Debts

Each debt is a liability account with:

- type (credit card, student loan, car loan, mortgage, French *crédit
  immobilier*, *crédit à la consommation*, revolving credit, other);
- one or more rate periods, each with its rate, its convention (US APR is a
  nominal rate; French TAEG is an effective annual rate including mandatory
  costs) and, where relevant, whether it is a true 0% offer or deferred interest
  and when it ends;
- either a computed repayment schedule (US fixed-rate loans) or the lender's own
  schedule, imported or typed in (French loans, including borrower insurance and
  the early-repayment charge).

Views and tools:

- Balances over time, interest paid, payoff date at the current pace.
- **Payoff planner** comparing three orders side by side: highest rate first
  (cheapest), smallest balance first (quickest wins), and a hybrid. Deferred-
  interest deadlines always come first.
- US card behaviour modelled properly: daily interest, loss of the grace period,
  how payments above the minimum are applied.
- **Pay down or invest:** compares paying extra on a debt with investing the
  same money, using a return the owner sets. It shows both outcomes under those
  assumptions and makes no recommendation of its own.

Rates are normalised to an effective annual rate when debts are compared.

### 11.9 Capital: saving and investing

- **Savings rate**, with the formula shown and adjustable.
- **Emergency cushion:** the owner sets a number of months of essential spending.
- **Investable surplus:** cash on hand, minus the cushion, minus scheduled
  payments due soon, minus money set aside for goals. This is the "how much can
  I put to work" figure.
- **Where the next dollar or euro goes:** an ordered list the owner can edit,
  at the level of account *types* (for example: employer match, then debts above
  a chosen rate, then the cushion, then tax-advantaged accounts, then taxable).
  It never names a security.
- **Account types known to the app**, each with its limits and regulated rates
  held in the parameters file (11.11): US — 401(k), IRA and Roth IRA, HSA, 529,
  brokerage, savings, Treasury bills and I-bonds. France — Livret A, LDDS, LEP,
  PEL, PEA, PEA-PME, assurance-vie, PER, compte-titres.
- **Holdings:** entered by hand or imported from broker files; the app keeps its
  own list of securities. Prices come from statements and manual entry. Looking
  prices up online is left out of the first version because it reveals the holdings.
- **Other capital:** assets valued by hand (a stake in a business, property).
- **Performance and allocation:** time-weighted and money-weighted returns in
  both currencies; allocation by type, currency and country; net worth over time.
- **Cross-border flags only:** the app computes the trigger figures for US and
  French foreign-account reporting (highest combined balance in the year,
  year-end values, list of foreign accounts) and warns about US tax treatment of
  European funds. It calculates no tax and gives no tax advice.

### 11.10 Credit

The two countries are different problems, so there are two views.

**United States: a document vault and a tracker.**

1. **Import, never fetch.** The owner downloads each bureau's free report from
   AnnualCreditReport.com (available weekly; it works online only from the US)
   and drops the PDF in. Mailed paper reports are photographed.
2. **Three readers, one shape.** A reader per bureau turns the report into the
   same structure: identity lines, accounts (limit, balance, status, dates,
   payment history), inquiries, collections, public records. Layouts change, so
   every import ends on a review screen and full manual entry always works.
3. **Differences are the point:** what changed since the last report, and what
   differs between bureaus. That is how errors and fraud show up.
4. **Utilisation** per card and overall, from card balances and limits, with the
   30% and 10% markers the US consumer regulator describes, and a reminder a few
   days before each statement closes. Limits come from Plaid, a report, or manual entry.
5. **Score log:** scores typed in with date, model, bureau and source. The
   published factor weights are shown as explanation only.
6. **Guidance cards:** short, dated, each quoting the regulator with a link.
7. **Dispute tracker:** opened only for an entry the owner marks as wrong;
   checklist, date sent, 30-day timer, outcome.
8. **Pull calendar:** a sustainable rhythm (for example one bureau a month in
   rotation, all three before a major application).

**France: a lender's-eye calculator.** France has no credit score and no
register of good behaviour, only Banque de France registers of incidents.
French lenders judge a borrower by arithmetic the app can reproduce locally:

1. **Debt-service ratio:** all loan payments including borrower insurance,
   divided by income, against the 35% ceiling; loan length against the 25-year
   limit; a what-if for a new loan and the largest loan a given rate allows.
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
someone last checked it: the French 35% and 25-year lending limits and quarterly
usury rates, US utilisation markers and score factor weights, account
contribution limits and regulated savings rates in both countries, reporting
thresholds.

The app shows the "last checked" date beside any figure it uses and marks
figures that are overdue for a check. **No figure enters this file from memory:**
each is verified against its primary source when it is added (section 15).

### 11.12 Suggestions

A list of plain rules, run locally over the owner's own data. No AI model, no
outside call. Each suggestion states what it noticed, the numbers behind it, the
rule that fired, and the source of any threshold. Each can be done, snoozed or
dismissed. Wording is always "under your settings", never a promise.

Starting set:

| Area | Example |
|---|---|
| US credit | "Card A will report at 62% of its limit on the 14th. Paying $420 before then brings it under 30%." |
| US credit | "It has been four months since your last Experian report." |
| French credit | "Your debt-service ratio is 37%, above the 35% ceiling banks apply." |
| French credit | "Your current account was overdrawn on 6 days in the last three months." |
| Saving | "Your savings rate was 8% this quarter against your 15% target; the largest rise was in Restaurants." |
| Saving | "Three subscriptions went up in price this year." |
| Debt | "The 0% offer on Card B ends in 45 days with $1,200 left." |
| Debt | "Paying $150 more a month on the car loan ends it 11 months sooner and saves $640." |
| Capital | "You hold $1,400 above your emergency cushion and coming bills." |
| Capital | "Your combined foreign balances passed the reporting threshold this year; check your filing obligations." |
| Housekeeping | "BNP Paribas access expires in 9 days." |
| Housekeeping | "42 transactions are waiting for review." |

## 12. Working across tools

- **`AGENTS.md`** holds all build instructions and the rules in 9.7. Most coding
  tools read it. **`CLAUDE.md`** contains one line importing it.
- **`docs/plan.md`** lists the stages below as tasks with checkboxes. Each task
  names its files, the command that proves it works, and what "done" means, so
  it can be picked up cold.
- **`docs/progress.md`** is an append-only log. Whoever stops work writes what
  was finished, what is half-done, and what comes next.
- **`justfile`** targets are the only way anything is run: `setup`, `test`,
  `lint`, `dev`, `e2e`, `mac-build`. No tool needs private knowledge.
- **Automated checks** run on every push: formatting, lints, tests, dependency
  audits, and a test run with networking disabled.
- **Invented data** comes from a generator script, so any environment can
  produce a realistic vault to work against.

## 13. Testing

| Level | What | Where |
|---|---|---|
| Unit | Calculations (interest, schedules, returns, ratios), parsers, matching | Linux and Mac |
| Golden files | One file per bank layout and format; credit-report samples; saved text-recognition output for receipts | Linux and Mac |
| Published examples | Regulatory worked examples for card interest and loan schedules | Linux and Mac |
| Storage | Key wrapping, wrong passphrase, recovery key, lock, migration, backup and restore | Linux and Mac |
| Network policy | A request to an unlisted host is refused; the suite passes with networking off | Linux |
| Connectors | Recorded responses; the services' test modes (SimpleFIN's public demo, Enable Banking's mock banks, Plaid's sandbox) | Linux |
| Interface | Automated browser tests against the dev server with invented data | Linux |
| Mac smoke test | Build, unlock, import a file, read a receipt photo, lock | The owner's Mac |

## 14. Cloud build environment

A dedicated environment for this repository exists (`alexandrinecroesus`):

- **Network:** package registries only, plus ten read-only documentation sites
  added for research. Test-mode hosts for the bank services are requested from
  the owner when the connection stage begins.
- **Secrets and variables:** none. When needed, only test-mode keys; never
  production keys or anything tied to a real bank account.
- **Setup script:** added once the project skeleton exists, containing only
  commands that have been run and seen to work.

## 15. To confirm before the affected part is built

The research behind this design ran out of web-search allowance partway through,
so some facts rest on earlier knowledge and are marked here.

| # | Check | Who | Before stage |
|---|---|---|---|
| 1 | Does Enable Banking accept an `https://localhost` return address? Otherwise keep the paste step. | Builder, test mode | 4 |
| 2 | Is the owner eligible for Plaid's free plan (US-based, new developer account)? | Owner | 4 (optional part) |
| 3 | Which macOS version does the Mac run? Structured document recognition needs macOS 26 or later; older systems use plain text recognition. | Owner | 7 |
| 4 | Does *Import from iPhone* into the inbox folder work on the owner's devices, and does French text read well? | Owner, on the Mac | 7 |
| 5 | What does each bureau's downloaded report look like today, and does the PDF contain selectable text? | Owner pulls one report per bureau | 8 |
| 6 | Current French lending figures (35%, 25 years, quarterly usury rate), from the official sources | Builder | 8 |
| 7 | Every contribution limit and regulated rate, from official sources | Builder | 9 |
| 8 | What a Touch ID–protected key requires on the owner's Mac | Builder with the owner | 10 |
| 9 | Does the QR-code capture page work on the iPhone without a certificate? | Owner | 10 |

## 16. Stages

Each stage ends with its tests passing, an entry in the progress log, and
something the owner can see or run. Stages 0 to 3 give a usable app on files
alone; everything after adds to it.

| # | Stage | The owner can then… |
|---|---|---|
| 0 | **Foundations.** Project skeleton, entry points, tool instructions, automated checks, invented-data generator, cloud setup script | …see the checks pass and the repository explain itself |
| 1 | **Encrypted vault.** Database, keys, unlock and lock, recovery key, migrations, backup and restore | …create a vault from the command line and prove a wrong passphrase fails |
| 2 | **Ledger and file import.** Accounts, transactions, splits, two currencies, transfers; CSV, OFX/QFX and QIF; matching; review queue; undo | …import their own bank files and see clean, de-duplicated transactions |
| 3 | **The app and its charts.** Mac window, unlock screen, categories, payees, rules, overview, spending, trends, income, transactions | …open the app on the Mac and see their spending visually |
| 4 | **Bank connections.** Connector interface, network policy, SimpleFIN, Enable Banking, consent tracking; Plaid as an optional follow-on | …link US and French accounts and sync them |
| 5 | **Budget and planning.** Targets, goals, schedules, bill calendar, forecast, scenarios | …set targets and compare plans |
| 6 | **Debts.** Debt records, schedules, payoff planner, pay-down-or-invest | …see a payoff plan for every debt |
| 7 | **Receipts and invoices.** Inbox folder, text recognition helper, receipt and invoice readers, linking, item drill-down, Amazon import | …photograph a receipt and see its items in the spending view |
| 8 | **Credit.** US report import, comparison, utilisation, score log, guidance, disputes; French calculator | …import bureau reports and see the French lender's view |
| 9 | **Capital.** Savings rate, cushion, surplus, account types, holdings, exchange rates, returns, net worth, flags | …see how much is free to invest and how investments are doing |
| 10 | **Suggestions and hardening.** Suggestion rules, local category learner, Touch ID, in-app iPhone import, QR capture, mailbox access, export formats, security review | …get suggestions and unlock with a fingerprint |

## 17. What the owner does themselves

- Choose a strong passphrase; write down the recovery key and keep it somewhere safe.
- Create an account with SimpleFIN Bridge ($15 a year) and with Enable Banking
  (free), and optionally with Plaid; link banks on those services' own sites.
- Re-approve each French bank about every 180 days.
- Download statement files for older history, and the credit reports.
- Run the Mac build (`just mac-build`) after a one-time setup script installs
  Apple's command-line tools, Rust and Node.
- Supply sample export files with personal details removed, if willing.

## 18. Left to the builder

- Exact table and column definitions, and the migration tool.
- The interface's component library and styling approach.
- The format of import-profile files and of rule definitions.
- The learner used for categories, provided it runs locally on the owner's data alone.
- How document files are chunked for encryption.
- The wording of screens and suggestions, within section 11.12's rule on tone.
- The default category list (to be shown to the owner).
- How the recovery key is displayed (character groups or words).

## 19. Main sources

Bank connections (read directly on 2026-12-10):
- SimpleFIN: <https://www.simplefin.org/protocol.html>, <https://beta-bridge.simplefin.org/info/developers>, <https://beta-bridge.simplefin.org/info/privacy>
- Plaid: <https://plaid.com/docs/account/billing/>, <https://plaid.com/docs/link/oauth/>, <https://plaid.com/docs/link/hosted-link/>
- Enable Banking: <https://enablebanking.com/terms/>, <https://enablebanking.com/docs/faq/>, <https://enablebanking.com/docs/api/reference/>
- Actual Budget's bank-sync notes: <https://actualbudget.org/docs/advanced/bank-sync/>

Credit:
- US consumer regulator (CFPB): <https://www.consumerfinance.gov/> (free weekly reports, score guidance, disputes)
- AnnualCreditReport.com: <https://www.annualcreditreport.com/>

Software versions and licences were read from the package registries
(crates.io, npm, PyPI) on the same date.
