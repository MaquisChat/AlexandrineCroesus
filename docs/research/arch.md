# Architecture, security and prior art

Research date: 2026-12-10. See `README.md` in this folder for how to read confidence marks.

## Summary

Research was cut short by the environment, so read the confidence marks closely. WebSearch stopped after 8 queries because the shared search budget for this turn ran out. WebFetch failed with a DNS error on actualbudget.org, www.simplefin.org and plaid.com, even though the task listed them as readable; they need to be allowed in the session's network settings. I did not retry or look for mirrors.

To recover primary evidence I read package-registry metadata directly (crates.io API and index, npm registry, PyPI, Hackage, Packagist), with no installs. That gave exact current versions, licences, dates, feature flags and some READMEs. Anything not covered by those 8 searches or the registries is from my own prior knowledge and is labelled as such.

- **App shape:** Tauri 2 is the best fit. Stable is 2.13.0 (28 Nov 2026) and Tauri 3 is only in alpha. The Rust core, the web UI and a Linux end-to-end run can all be built and tested in a headless container; only the final macOS bundle and Touch ID code need the Mac.
- **Storage:** SQLCipher is current and BSD-licensed (4.20.0 in October 2026, 4.21.0 by December, 5.0 in beta). rusqlite 0.43.0 supports it through `bundled-sqlcipher`, using Apple's crypto on the Mac and OpenSSL on Linux.
- **Touch ID:** the official Tauri biometric plugin only shows a prompt on macOS; it does not protect a key. Binding the database key to Touch ID needs custom native code and probably a paid Apple signing identity.
- **Charts:** ECharts 6.1.0 (Apache-2.0) is the one library I would bundle; that it covers Sankey and treemap out of the box is from memory.
- **Repo portability:** AGENTS.md as the single source, plus a one-line CLAUDE.md that imports it, works whichever tool is used.

Not verified this session: Swift-on-Linux limits, Keychain and Secure Enclave entitlement rules, Actual Budget's encryption design, SimpleFIN/Plaid/Teller token formats, and the local-web-app pitfalls. A follow-up run with search budget and the listed hosts allowed could confirm them.

## Recommendation

Build a Tauri 2 app (pin 2.13.x) with all finance logic in a Rust core that has no Tauri dependency. For this owner it is the only option where agents in a Linux container can build and test nearly everything, while the Mac still gets a small native app with no bundled browser or Node runtime.

**Structure**
- `core`: ledger, importers, storage, crypto and the single network module.
- `cli`: a headless binary over the core, for tests and scripted use.
- `app`: a thin Tauri shell exposing a small set of commands.
- `ui`: TypeScript, bundled offline, charts through ECharts behind one wrapper component.
- A localhost dev-server mode over the same core, with a random token and Host check, used only with fixture data so agents can drive the UI with Playwright.

**Storage and keys**
- SQLCipher via rusqlite `bundled-sqlcipher`: Apple crypto on the Mac, OpenSSL in the container.
- A random 256-bit database key, wrapped by an Argon2id-derived key calibrated to about 0.5 to 1 second, well above the OWASP floor.
- A second wrap under a recovery key shown once at setup.
- Salt and parameters in a small plaintext header so they can be raised later.
- Bank tokens in a secrets table inside the database.
- Backups as consistent encrypted database copies; exports as age-encrypted bundles that include a plain-text journal (Beancount or hledger format) as the escape hatch.

**Unlock**
- Milestone 1: passphrase only, with auto-lock on idle, sleep and screen lock, and key zeroisation.
- Milestone 2: Touch ID, but only after a short test on the owner's Mac shows what their signing setup allows. The official plugin is a prompt only, so real protection means a Secure Enclave or Keychain-wrapped key in a small native shim, which probably needs a paid Apple signing identity.

**Network and supply chain**
- One Rust module owns the only HTTP client, with a compiled-in host allowlist, no redirects and an allowlisting DNS resolver.
- Webview content policy of 'self' plus Tauri IPC only; no updater, no telemetry.
- cargo-deny, cargo-audit, locked installs, install scripts off; CI runs with networking disabled.

**Data model**
- Double-entry and multi-currency from day one, with USD and EUR and stored exchange rates. The open-source tools that skipped this are the ones that fit a US-plus-France user worst.

**Repo**
- AGENTS.md as the single instruction file, and a CLAUDE.md containing only `@AGENTS.md`.
- `docs/spec.md`, `docs/plan.md`, an append-only `docs/progress.md` and a task checklist.
- A justfile whose targets (setup, test, lint, dev, e2e, mac-build) are the only entry points any tool uses.
- A devcontainer with Rust, Node, WebKitGTK, xvfb and OpenSSL headers.

**Why not the others**
- Native Swift: best Apple integration, but agents on Linux cannot build or test the UI or any security code (from memory, unverified).
- Electron: easiest to test, but a far larger npm and Chromium surface and an eight-week upgrade cycle.
- Local web app: DNS rebinding, CSRF and local-process exposure, and no Keychain or Touch ID.

Before committing, re-verify the items I marked low confidence: Swift on Linux, Keychain entitlement rules, and bank-provider token handling.

## Questions only the owner can answer

- Do you have, or will you pay for, an Apple Developer Program membership (about $99 a year)? It decides whether the app can have a stable signing identity, a properly Touch ID-protected key, and an iPhone companion app that does not expire after a few days.
- Which Mac will run this, on which macOS version, and does it have Touch ID (built in, or via a Magic Keyboard with Touch ID)?
- How should receipt photos get from the iPhone to the Mac: a dedicated iPhone app, AirDrop into a watched folder, or iCloud Photos/Files? The last sends receipt images through Apple's servers; does that break your 'nothing personal leaves the machine' rule?
- Is it acceptable for the encrypted database to be included in Time Machine and any cloud backup of your Mac, or must it be excluded from all backups except ones the app makes itself?
- If you lose both the passphrase and the recovery key, the data is unrecoverable by design. Do you accept that, and where will you keep the recovery key (paper, password manager, safe)?
- How often are you willing to type the full passphrase: on every launch, after every restart only, or after a set idle time with Touch ID in between?
- Are you willing to run the final build step on your own Mac (installing Xcode command-line tools and Rust), or do you want a ready-made signed app produced elsewhere?
- Will this ever need to run on a second Mac or be shared with a partner? That changes whether a single local database file is enough.
- Do you want envelope-style budgeting (every dollar assigned, as in YNAB) or mainly tracking, cash-flow and net-worth views (as in Monarch)? And should reports be in USD, EUR or both?
- Which AI coding tools do you expect to use besides Claude Code, so the repo carries instruction files only for those?

## Findings

### 1. Tauri's stable line is 2.13.0 (28 Nov 2026) and Tauri 3 exists only as alphas, so the app should target 2.x and keep the Tauri layer thin.

**Confidence:** high

Read directly from crates.io: tauri 2.13.0 published 2026-11-28, licence Apache-2.0 OR MIT, minimum Rust 1.92; npm @tauri-apps/cli and @tauri-apps/api are also 2.13.0. Tauri 3.0.0-alpha.0 to alpha.6 were published between 2026-09-13 and 2026-11-06. From search results on the Tauri site: 2.12.0 shipped 2026-09-26, described as the biggest 2.x update, raising minimum Rust to 1.90, dropping official Windows 7 support, adding a webview permission-request handler and Liquid Glass window effects for macOS 27+. Design consequence: pin exact versions, and put all finance logic in a Rust crate that does not depend on Tauri, so a move to 3.x or to another shell is cheap.

Sources:

- <https://crates.io/api/v1/crates/tauri>
- <https://crates.io/api/v1/crates/tauri/versions>
- <https://registry.npmjs.org/@tauri-apps%2Fcli/latest>
- <https://v2.tauri.app/release/tauri/v2.12.0/>
- <https://v2.tauri.app/blog/tauri-2.12>

### 2. A Tauri app can be built and end-to-end tested in a headless Linux container, but the macOS webview (WKWebView) cannot be driven by the standard tauri-driver.

**Confidence:** medium

From search results quoting the official Tauri docs: tauri-driver supports only Windows and Linux on desktop because macOS has no WKWebView driver; on Linux it uses WebKitWebDriver (Debian package webkit2gtk-driver). The docs now recommend WebdriverIO with @wdio/tauri-service, which embeds a WebDriver server in the app and so also covers macOS; CrabNebula's fork covers macOS but needs a paid key. Registry data read directly: tauri-driver 2.2.0 (2026-11-28), @wdio/tauri-service 1.5.1 (2026-10-24), and wry 0.58.2 depends on webkit2gtk, gtk and soup3 on Linux, so the container needs the WebKitGTK development packages. Design consequence: CI in the container exercises WebKitGTK, not the engine the owner runs, so keep the UI standards-only and run a short smoke test on the Mac. From memory, not verified: Linux runs need xvfb, and the macOS .app cannot be cross-built from Linux.

Sources:

- <https://v2.tauri.app/develop/tests/webdriver/>
- <https://docs.rs/crate/tauri-webdriver-automation/latest/source/README.md>
- <https://crates.io/api/v1/crates/tauri-driver>
- <https://registry.npmjs.org/@wdio%2Ftauri-service>
- <https://index.crates.io/wr/y/wry>

### 3. The official Tauri biometric plugin supports macOS as of 2.5.0 but only shows a Touch ID prompt; it does not protect a key on macOS.

**Confidence:** medium

Read directly from the crates.io README of tauri-plugin-biometric 2.5.0 (2026-10-14): 'Prompt the user for biometric authentication on Android, iOS and macOS. On Android, it also allows encrypting and decrypting data with keys protected by biometric authentication.' The index shows macOS dependencies on objc2-local-authentication from 2.5.0; version 2.3.0 had none. Design consequence: using the plugin alone, Touch ID is a yes/no check inside the app's own process, which malware running as the same user can bypass. A real binding needs custom native code: a Keychain item with a biometric access control, or a Secure Enclave key that wraps the database key. From memory, not verified: biometric-gated Keychain items need the data-protection keychain, which needs an entitlement that ad-hoc signing cannot carry; storing a CryptoKit Secure Enclave key blob in the app's own file (as age-plugin-se does) may avoid that. This needs a short test on the owner's Mac before it is designed in.

Sources:

- <https://crates.io/crates/tauri-plugin-biometric/2.5.0>
- <https://crates.io/api/v1/crates/tauri-plugin-biometric/2.5.0/readme>
- <https://index.crates.io/ta/ur/tauri-plugin-biometric>

### 4. SQLCipher is actively released under a BSD-3-Clause licence: 4.20.0 on 27 Oct 2026 (SQLite 3.54.1), 4.21.0 by 1 Dec 2026, and a 5.0.0 beta since 15 Sep 2026.

**Confidence:** high

From search results on Zetetic's site: releases roughly every six weeks through 2026 (4.13 in January to 4.20.0 on 2026-10-27), a 5.0.0 beta dated 2026-09-15, and a BSD-style Community Edition licence (Arch lists BSD-3-Clause). Read directly: the sqlcipher-src crate published 2026-12-01 is versioned 'sqlcipher-4.21.0-sqlite-3.54.1', and its README states SQLCipher is BSD-3-Clause. Design consequence: reproduce the BSD notice in the app's licences screen, record the cipher settings in the app's own metadata, and plan a tested migration step for 5.0 rather than relying on defaults. I did not read what 5.0 changes.

Sources:

- <https://www.zetetic.net/blog>
- <https://www.zetetic.net/sqlcipher/license>
- <https://www.zetetic.net/sqlcipher/community/>
- <https://archlinux.org/packages/extra/x86_64/sqlcipher/>
- <https://crates.io/api/v1/crates/sqlcipher-src>

### 5. rusqlite 0.43.0 supports SQLCipher through `bundled-sqlcipher`, which uses Apple's Security framework on the Mac and needs OpenSSL (system or vendored) in a Linux container.

**Confidence:** high

Read directly from crates.io: rusqlite 0.43.0 (2026-11-15, MIT, minimum Rust 1.89) has features `bundled-sqlcipher` and `bundled-sqlcipher-vendored-openssl`; it has no SQLite3 Multiple Ciphers feature. libsqlite3-sys 0.40.0 pins sqlcipher-src =420.0.0, i.e. SQLCipher 4.20.0 on SQLite 3.54.1. The rusqlite README says bundled-sqlcipher links a system crypto library: OpenSSL or LibreSSL if found, otherwise on Macs 'the system's SecurityFramework'; the vendored feature builds OpenSSL itself. Design consequences: the Mac build needs no OpenSSL; the container needs libssl-dev or the vendored feature; add a test that a database written on Linux opens on the Mac build and the reverse. Supply-chain note: the SQLCipher source arrives via sqlcipher-src, a crate in a personal GitHub account that says it regenerates from signed SQLCipher releases, so pin and review it.

Sources:

- <https://crates.io/crates/rusqlite/0.43.0>
- <https://crates.io/api/v1/crates/rusqlite/0.43.0/readme>
- <https://index.crates.io/li/bs/libsqlite3-sys>
- <https://crates.io/crates/sqlcipher-src>
- <https://github.com/LucaCappelletti94/sqlcipher-src>

### 6. The alternatives to SQLCipher are either a worse fit for a Rust core or suited to a different job; age is the right tool for backups and exports, not for the live database.

**Confidence:** medium

Read directly from registries: libsql 0.10.0 (2026-10-13, MIT) has an `encryption` feature; better-sqlite3-multiple-ciphers 13.2.0 (2026-11-16, MIT) is the Node route to SQLite3 Multiple Ciphers; the age crate is 0.13.0 (2026-12-01); rusqlite has no SQLite3MC feature. From memory, not verified: SQLite3 Multiple Ciphers is MIT with a ChaCha20-Poly1305 default and a SQLCipher-compatible mode; libSQL's encryption is built on it; GRDB with SQLCipher is the Swift equivalent. Reasoning: whole-file encryption with age means decrypting to a plaintext file or holding everything in memory, which loses crash safety. Design consequence: SQLCipher for the live database; consistent encrypted database copies for routine backup; age for export bundles (CSV, journal, receipt images) and for a backup encrypted to a separate recovery key.

Sources:

- <https://crates.io/api/v1/crates/libsql>
- <https://index.crates.io/li/bs/libsql>
- <https://registry.npmjs.org/better-sqlite3-multiple-ciphers>
- <https://crates.io/api/v1/crates/age>
- <https://index.crates.io/ru/sq/rusqlite>

### 7. OWASP's Argon2id minimum is 19 MiB memory, 2 iterations, 1 thread (m=19456, t=2, p=1); that is a server-side floor, and a single-user unlock should use much stronger settings.

**Confidence:** high

Several consistent search results (Wikipedia citing OWASP, a Ruby library using '$argon2id$v=19$m=19456,t=2,p=1$' as the OWASP baseline, a library citing the cheat sheet as of February 2026) give that minimum, with equivalents of 46 MiB at 1 iteration and 12 MiB at 3 iterations. I did not read the OWASP page itself. The RustCrypto argon2 crate is 0.6.0 (2026-08-27), read from crates.io. From memory, not verified: RFC 9106 recommends 64 MiB, 3 iterations, 4 lanes as its memory-constrained option, and SQLCipher's own default is PBKDF2-HMAC-SHA512 at 256,000 iterations, which is skipped when a raw key is supplied. Design: derive a key-encryption key with Argon2id calibrated to about 0.5 to 1 second on the Mac; use it to wrap a random 256-bit database key; pass that raw key to SQLCipher. Store salt and parameters in a small unencrypted header so they can be raised later. A passphrase change or a recovery key is then just another wrap of the same database key.

Sources:

- <https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html>
- <https://Www.wikipedia.org/wiki/Argon2>
- <https://rubydoc.info/gems/argon2id/file/README.md>
- <https://datatracker.ietf.org/doc/rfc9106/>
- <https://crates.io/api/v1/crates/argon2>

### 8. Electron is current at 45.7.0 (9 Dec 2026, MIT); it is the easiest shell to test headlessly but the heaviest in attack surface and upkeep.

**Confidence:** medium

Version, date and licence read directly from the npm registry. The rest is from memory, not verified this session: Electron ships a new major roughly every eight weeks and supports only the latest three; it bundles Chromium and Node, so the app is over 100 MB and pulls a large npm tree into the privileged main process; Playwright can drive Electron under xvfb on Linux, which is its real advantage for agent-built apps; its safeStorage API uses the macOS Keychain; encrypted SQLite would come from better-sqlite3-multiple-ciphers (13.2.0, MIT, read from npm). For one person holding bank data, the larger npm exposure and the upgrade treadmill outweigh the testing convenience, since Tauri's Rust core and web UI are also testable on Linux.

Sources:

- <https://registry.npmjs.org/electron>
- <https://registry.npmjs.org/better-sqlite3-multiple-ciphers>

### 9. A native Swift/SwiftUI app can only have its pure-logic core package built and tested on Linux; the UI and all Apple security code can be built only on a Mac.

**Confidence:** low

From my own prior knowledge; no search or fetch this session covered it, so verify before relying on it. The Swift toolchain on Linux provides Foundation, Dispatch, SwiftPM, XCTest and Swift Testing. It does not provide SwiftUI, AppKit, Swift Charts, SwiftData, Security/Keychain, LocalAuthentication, Vision or CryptoKit (swift-crypto is the substitute). GRDB's Linux support and its SQLCipher-via-SwiftPM story were both in flux when I last knew them. Swift Charts has no Sankey or treemap. Design consequence: agents in the Linux container could never compile, run or screenshot the UI, nor test unlock, Keychain or Touch ID code; every UI iteration would need the owner's Mac or a paid macOS CI runner. This is the main reason I rank native Swift below Tauri for this project, despite it having the best Keychain, Secure Enclave and Continuity Camera integration.

Sources:

- <https://www.swift.org/install/linux/>
- <https://github.com/groue/GRDB.swift>

### 10. A local web app (server on 127.0.0.1 plus the ordinary browser) has several known weaknesses and should be limited to a development and test mode with fixture data.

**Confidence:** medium

From my own prior knowledge of well-established issues; not re-verified this session. (1) DNS rebinding: a malicious site can re-point its name at 127.0.0.1 and read the API unless the server rejects any Host header other than its own. (2) CSRF: any page can send requests to localhost, so every state-changing call needs an Origin check and a per-launch secret token. (3) Any local process, including one owned by another user account, can connect to the port, so a secret is needed even for reads. (4) Browser extensions can read the page; the browser may cache pages and offer to save the passphrase. (5) No Touch ID, Keychain or reliable auto-lock without a native helper. Design consequence: run the same Rust core behind a localhost server only so agents can drive the UI with Playwright in the container, with a random token and Host check, and never with real data.

Sources:

- <https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html>

### 11. Apache ECharts 6.1.0 (Apache-2.0) is the most practical single charting library to bundle offline; the others either lack Sankey/treemap or tie the UI to React.

**Confidence:** medium

Versions and licences read directly from the npm registry: echarts 6.1.0 (2026-05-19, Apache-2.0, runtime dependencies only tslib and zrender); @observablehq/plot 0.6.19 (ISC); d3 7.9.2 (ISC); d3-sankey 0.12.3 (BSD-3-Clause, last published 2019-09-02); recharts 3.11.3 (MIT, React 16.8 to 19); @visx/sankey and @visx/hierarchy 4.0.0 (MIT, React 18 or 19). From memory, not verified: ECharts has built-in Sankey, treemap, sunburst, calendar heatmap and waterfall-style bars, renders to canvas or SVG, is framework-agnostic and makes no network calls; Observable Plot has no Sankey or treemap mark; Recharts has Sankey and Treemap components; D3 needs the separate, long-unchanged d3-sankey module and hand-written rendering. Design consequence: use ECharts with only the needed chart types imported, wrapped behind one small chart component so it can be swapped.

Sources:

- <https://registry.npmjs.org/echarts/latest>
- <https://registry.npmjs.org/@observablehq%2Fplot>
- <https://registry.npmjs.org/d3>
- <https://registry.npmjs.org/d3-sankey>
- <https://registry.npmjs.org/recharts/latest>
- <https://registry.npmjs.org/@visx%2Fsankey/latest>

### 12. None of the leading open-source tools matches this use case as built; the lessons are a double-entry, multi-currency core with plain-text export, and Actual's local-first model with encryption at rest added.

**Confidence:** medium

Current versions read from registries: Actual 26.12.0 (2026-12-01, MIT, monthly releases); Firefly III v6.7.15 (2026-12-01, AGPL-3.0-or-later, PHP 8.5+); Beancount 3.2.3 (GPL-2.0-only); Fava 1.31 (MIT); hledger 2.0 (latest Hackage upload 2026-12-08). From search: Maybe Finance is archived and continues as the community fork Sure (we-promise/sure, AGPLv3); the search summary's dates were muddled, and my memory is that the main repo was archived in mid-2025. From memory, not verified because actualbudget.org was unreachable: Actual keeps a local SQLite file with optional sync, its end-to-end encryption protects only the synced copy, bank sync needs its server component, and it is single-currency. Firefly III and Sure are server web apps on Postgres/MySQL, the wrong shape for a local encrypted app. GnuCash, Beancount and hledger get double-entry, multi-currency and human-readable files right but have no encryption or bank sync. For feature ideas (memory): Monarch's Sankey cash-flow and net-worth views, YNAB's envelope budgeting, Copilot's recurring detection, Lunch Money's multi-currency handling and rules.

Sources:

- <https://registry.npmjs.org/@actual-app%2Fapi>
- <https://repo.packagist.org/p2/grumpydictator/firefly-iii.json>
- <https://pypi.org/pypi/beancount/json>
- <https://pypi.org/pypi/fava/json>
- <https://hackage.haskell.org/package/hledger>
- <https://github.com/we-promise/sure>
- <https://github.com/maybe-finance/maybe-archive>

### 13. AGENTS.md is read by about 20 coding tools; whether Claude Code reads it natively is disputed, so the portable pattern is AGENTS.md as the source plus a CLAUDE.md that imports it.

**Confidence:** medium

From search results (mostly blogs and trade press, not vendor docs): tools reading AGENTS.md include OpenAI Codex, Cursor, GitHub Copilot, Google Jules, Aider, Windsurf, Zed, Amp, RooCode and Factory; Gemini CLI needs a setting to use that filename. InfoWorld and DevOps.com report that Claude Code 2.1.277 (18 Sep 2026) began falling back to AGENTS.md when no CLAUDE.md exists; mid-2026 sources say it did not. The npm registry shows Claude Code at 2.1.337 (2026-12-04), which fits that timeline but does not confirm the behaviour. Design consequence: keep all instructions in AGENTS.md and add a CLAUDE.md whose only line is '@AGENTS.md', which works either way. The rest is my recommendation rather than a finding: plain-markdown spec, plan and append-only progress log; a task checklist; a justfile or Makefile with setup, test, lint, dev and build targets that every tool calls; and a devcontainer carrying the Rust toolchain, Node, WebKitGTK, xvfb and OpenSSL headers.

Sources:

- <https://infoworld.com/article/4224410/claude-code-now-also-accepts-instructions-in-openais-agents-md-format.html>
- <https://devops.com/claude-code-adds-agents-md-fallback-cutting-instruction-file-sprawl/>
- <https://www.digitalapplied.com/blog/coding-agent-instruction-files-which-tool-reads-what>
- <https://www.augmentcode.com/guides/agents-md-vs-claude-md>
- <https://registry.npmjs.org/@anthropic-ai%2Fclaude-code>

### 14. The egress allowlist and supply-chain controls can be enforced and tested inside the Linux container, using currently maintained Rust tooling.

**Confidence:** medium

Read directly from crates.io: cargo-deny 0.22.3 (2026-12-03), cargo-vet 0.10.4 (2026-12-08), cargo-audit 0.23.0 (2026-11-10), reqwest 0.13.5, rustls 0.23.48, zeroize 1.9.2; pnpm is 12.28.0 on npm. The design below is my recommendation, not a sourced finding. Egress: one Rust module owns the only HTTP client; it checks the host against a compiled-in allowlist before each request, refuses redirects, and uses a DNS resolver that resolves only allowlisted names. The webview gets a content security policy of 'self' plus the Tauri IPC scheme only, with no HTTP plugin exposed to JavaScript, no updater, no telemetry and no remote fonts or images. cargo-deny bans any other HTTP client crate. CI runs the whole suite with networking disabled and asserts that a non-allowlisted host is refused. Supply chain: committed lockfiles, locked installs, install scripts disabled, a release-age cooldown on new versions, and few dependencies. From memory: macOS App Sandbox cannot restrict by host, so OS-level enforcement would need a firewall tool such as LuLu or Little Snitch.

Sources:

- <https://crates.io/api/v1/crates/cargo-deny>
- <https://crates.io/api/v1/crates/cargo-vet>
- <https://crates.io/api/v1/crates/cargo-audit>
- <https://crates.io/api/v1/crates/reqwest>
- <https://index.crates.io/ta/ur/tauri>

### 15. Bank-connection tokens should live inside the encrypted database, and the threat model should state plainly that malware running as the user cannot be stopped while the app is unlocked.

**Confidence:** low

This is reasoning from prior knowledge; plaid.com and www.simplefin.org could not be fetched, so provider-specific token details are unverified. From memory: a SimpleFIN access URL embeds basic-auth credentials; Plaid needs a client secret plus a long-lived access token per institution; Teller uses a client certificate plus tokens. All are password-equivalent. Keeping them in a secrets table inside SQLCipher means they share the database key, auto-lock and backups, and never sit in config files, environment variables or logs; wrap them in a redacting type so they cannot be printed. Stolen laptop and leaked backup copies are covered by FileVault plus SQLCipher with a strong passphrase. For same-user malware the goal is only to shrink exposure: auto-lock on idle, sleep and screen lock; zeroise keys; keep SQLite temp storage in memory. Keep the database in Application Support, not in an iCloud-synced folder, and mark any Keychain item as this-device-only and non-synchronising.

Sources:

- <https://www.simplefin.org/protocol.html>
- <https://plaid.com/docs/api/>
- <https://crates.io/api/v1/crates/secrecy>
- <https://crates.io/api/v1/crates/zeroize>
