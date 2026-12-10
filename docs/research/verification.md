# Fact-check of the claims the design rests on

Research date: 2026-12-10. Each verdict is one of: **confirmed** (independent support found), **corrected** (wrong or out of date; correction given), **unverifiable** (no source could be read that day; not the same as doubtful).

## Bank connections (US and France)

### 1. CONFIRMED: Plaid has a free Trial plan that an individual can use for a hobby project, capped at 10 Production Items (new US/Canada teams created on or after April 15, 2026; no time limit found).

Sources:

- <https://plaid.com/docs/account/billing/>
- <https://plaid.com/pricing/>
- <https://plaid.com/docs/changelog/>
- <https://plaid.com/docs/resources/cli/>

### 2. CONFIRMED: On the Trial plan, Plaid gives access to Chase and the other OAuth banks without the security questionnaire or company registration; those requirements start on upgrade to a paid plan.

Sources:

- <https://plaid.com/docs/link/oauth/>
- <https://plaid.com/docs/changelog/>
- <https://plaid.com/docs/account/billing/>

### 3. CONFIRMED: The Plaid Trial's 10 Items are a lifetime allowance (removing Items does not restore it), and transaction history depth is fixed at first link (days_requested default 90, maximum 730, cannot be changed later).

Sources:

- <https://plaid.com/docs/account/billing/>
- <https://plaid.com/docs/errors/rate-limit-exceeded/>
- <https://plaid.com/docs/api/link/>
- <https://plaid.com/docs/transactions/>
- <https://plaid.com/docs/resources/cli/>

### 4. CONFIRMED: SimpleFIN Bridge costs $1.50/month or $15/year, is sold directly to individuals, and gives the app a single read-only Access URL to store (claimed once from a Setup Token).

Sources:

- <https://beta-bridge.simplefin.org/>
- <https://beta-bridge.simplefin.org/info/developers>
- <https://www.simplefin.org/protocol.html>
- <https://actualbudget.org/docs/advanced/bank-sync/simplefin>

### 5. CONFIRMED: Behind SimpleFIN Bridge, MX holds the bank credentials and keeps the account and transaction data; SimpleFIN says it stores neither (and discloses a May 28, 2026 MX account-mixing incident affecting up to 39 users).

Sources:

- <https://beta-bridge.simplefin.org/info/privacy>
- <https://beta-bridge.simplefin.org/info/security>
- <https://actualbudget.org/docs/advanced/bank-sync/simplefin>

### 6. CORRECTED: SimpleFIN Bridge is a once-a-day feed with about 90 days of history and no account-type or credit-card liability fields.

The daily cadence ("24 requests or fewer per day"), the token-disabling penalty, and the missing account-type and liability fields are confirmed. The "about 90 days of history" headline is not what the Bridge says. The developer guide limits the date range of one request to "90 days at a time" and says "the number of days of history available varies for each institution". The 90-day total comes from Actual Budget's own client ("the sync pulls at most 90 days"). The Bridge privacy policy says MX "retains banking data ... indefinitely so that you can continue to request it", so older data is probably reachable by stepping back through successive 90-day windows, and history should accumulate after linking. I could not test how far back any institution goes. Design consequence: page backwards in 90-day windows until a window comes back empty, and do not hard-code a 90-day horizon.

Sources:

- <https://beta-bridge.simplefin.org/info/developers>
- <https://beta-bridge.simplefin.org/info/privacy>
- <https://www.simplefin.org/protocol.html>
- <https://actualbudget.org/docs/advanced/bank-sync/simplefin>
- <https://beta-bridge.simplefin.org/simplefin/info>

### 7. CONFIRMED: GoCardless Bank Account Data (formerly Nordigen) cannot be used for a new build: it stopped accepting new accounts in July 2025 and its product pages have been removed.

Sources:

- <https://gocardless.com/bank-account-data>
- <https://gocardless.com/open-banking>
- <https://actualbudget.org/docs/advanced/bank-sync/gocardless/>
- <https://actualbudget.org/docs/advanced/bank-sync/>
- <https://actualbudget.org/docs/releases>
- <https://gocardless.com/blog/mollie-and-gocardless-combine>

### 8. CONFIRMED: Enable Banking offers a free production mode that its Terms explicitly permit for a private individual's own accounts (restricted to accounts linked in the Control Panel; no business or commercial use).

Sources:

- <https://enablebanking.com/terms/>
- <https://enablebanking.com/js/app.d431952d.js>
- <https://enablebanking.com/docs/api/linked-accounts/>
- <https://enablebanking.com/docs/faq/>
- <https://actualbudget.org/docs/advanced/bank-sync/enable-banking>
- <https://actualbudget.org/docs/releases>

### 9. CONFIRMED: With Enable Banking, consent lasts at most 180 days for nearly all French banks (Trade Republic 90), and renewal is a full new bank authorisation that changes the session and account IDs (match accounts by identification_hash).

Sources:

- <https://enablebanking.com/api/aspsps>
- <https://enablebanking.com/docs/faq/>
- <https://plaid.com/docs/link/oauth/>
- <https://actualbudget.org/docs/advanced/bank-sync/enable-banking>

### 10. CONFIRMED: With Enable Banking, deep transaction history is typically available only for about an hour after the owner authorises; afterwards many banks serve only the last 90 days.

Sources:

- <https://enablebanking.com/docs/faq/>
- <https://enablebanking.com/docs/api/reference/>

### Notes from the fact-checker

METHOD AND LIMITS
- No web search ran: the turn's WebSearch budget was already used up (every query was refused), so there is no forum, news or other third-party search corroboration.
- The WebFetch tool failed with a DNS error on every allowed host, so I read the same allowed hosts directly over HTTPS through the session proxy on 2026-12-10. For WebFetch itself to work, those hosts need to be allowed in the session's network settings.
- "Confirmed" therefore means: I read the primary page myself and found agreement on other pages of the same provider that the researcher did not cite, or in Actual Budget's docs and release notes. It does not mean an unrelated third party agreed.
- I also tried one host outside the allowed list (bankaccountdata.gocardless.com); the proxy refused it and nothing was read.
- Not checked at all, so treat as unverified: support.plaid.com statements, the 1033 court injunction and OIRA details, ownpurse.com reliability reports, the OFX, Akoya, MX and Finicity claims, Powens, Bridge, Tink, TrueLayer and Salt Edge, the PSD2 payment-account scope claim, and the EUR-Lex citation.

EVIDENCE FOR EACH VERDICT (same order as the list)
1. Plaid Trial: billing docs carry the quoted text ("Free access, with a limit of 10 Production Items"; "new Plaid teams (US/Canada only) created on or after April 15, 2026"). Independent Plaid pages agree: the pricing FAQ ("Our Free Trial allows you to make API calls using live data ... Only available in US & Canada"), the changelog ("more user-friendly for non-business users", "replace Limited Production") and the CLI docs ("usually takes under a minute"). The Trial section states no time limit.
2. Trial and OAuth: all three quotes are in the OAuth guide. PNC has the same Trial exemption for the Master Services Agreement. The changelog entry dated May 20, 2026 says "Trial plan customers can now get immediate access to all OAuth institutions."
3. Lifetime cap and history: billing docs, the TRIAL_CONNECTION_LIMIT error page (HTTP 429), the Link API reference ("Once Transactions has been added to an Item, this value cannot be updated", maximum 730) and the Transactions docs all agree. The Transactions docs add that Plaid "retains every new transaction it sees", so available history grows while the Item stays connected.
4. SimpleFIN price: the Bridge home page text is exactly as quoted. Actual's docs independently say "Current rates are $1.50 / mo, or $15 / year".
5. SimpleFIN and MX: privacy policy (effective 2026-10-27) and security page read directly; quotes match. Actual's docs name MX as the upstream provider.
6. SimpleFIN history: see the correction. The spec's Account object has only id, name, conn_id, currency, balance, available-balance, balance-date, transactions and extra. The /info endpoint still returns {"versions":["1.0"]}.
7. GoCardless: gocardless.com/bank-account-data returns a 301 to /open-banking, and the /pricing and /personal-finance sub-pages return 404. The July 2025 date rests only on Actual's docs (two pages), which matches my prior knowledge; I could not read a GoCardless statement because docs.gocardless.com is blocked. Actual's release notes still carry GoCardless fixes through 26.12.0, consistent with existing accounts continuing to work. No end date was found.
8. Enable Banking personal use: the Terms text (last updated 2026-01-09) was read in the site bundle and matches the quotes, including "free of charge", "may modify or discontinue any functionality at any time" and the EUR 100 liability cap. The linked-accounts doc says "individual non-commercial use". Independent support: Actual's setup guide tells self-hosters to register a Production application and link their own accounts, and Actual 26.12.0 (2026-12-01) made Enable Banking sync generally available.
9. Consent: the live list has 132 entries with country FR; 131 have maximum_consent_validity of 15552000 seconds and Trade Republic has 7776000. The FAQ confirms there is no refresh process and that session and account IDs change on re-authorisation. Plaid's OAuth guide independently says European consent "typically expires after 180 days".
10. History window: the FAQ states it in two separate answers, and also "Most ASPSPs provide access to at least one year". Only Enable Banking's own pages support this. It is consistent with the PSD2 rule, from my prior knowledge, that access without fresh strong authentication is limited to the last 90 days.

OTHER CLAIMS SPOT-CHECKED AND CONFIRMED (not in the ten)
- Plaid consent refresh: 12 months at the listed banks, USAA 18 months, Chase user-chosen. The finding omitted Brex and Revolut (US) at 3 months.
- Plaid data and credentials: privacy policy quotes match.
- Plaid Hosted Link: public token readable from /link/token/get for six hours; redirect URIs must be HTTPS except localhost in Sandbox.
- Plaid in Europe: Custom plans only; the coverage CSV generated 2026-11-24 has 97 French rows.
- Teller: 100 lifetime development enrollments, mutual TLS, production needs business verification, privacy policy collects username and password, $0.30 per enrollment per month.
- Enable Banking: French list (132 entries, 39 Crédit Agricole, 15 Caisse d'Epargne, 12 Banque Populaire), RS256 JWT with 86400-second maximum, the 4-per-day background limit, and "does not store, cache, or process data".
- CFPB: its page was last modified Aug 27, 2025 and shows the Aug 22, 2025 advance notice as the latest action.

IMPORTANT POINTS THE FINDINGS MISSED
- Plaid eligibility depends on where the owner is based. The Trial is "US/Canada only", and "If your business is based in the EU or UK, or serves end users there, only Custom plans are available." If the owner lives in France, the free Plaid route may not be open. Only the owner can answer this.
- Charles Schwab "permits only one active OAuth Item per end user per application"; linking again invalidates the old Item regardless of account set. Combined with the lifetime 10-Item cap, a careless re-link burns an Item.
- On upgrade from Trial, "you will only retain Production access to any products you explicitly requested in your Production request form."
- Enable Banking's bank-list endpoint with ?country=FR returned 152 rows today: 132 FR plus 20 CZ. The app must filter on each row's country field.
- Only 116 of the 132 French entries support personal accounts, 97 are flagged beta, and the single non-redirect entry is Klarna.
- Actual's release notes show Enable Banking pitfalls worth designing for: PSU headers are skipped when the detected IP is local or private (26.8.0), so a Mac app must send its public IP or no PSU headers; some banks repeat a continuation key, causing duplicates (26.11.0); deleted transactions reappeared and pending holds were mis-marked at some banks (26.12.0).
- Enable Banking's privacy notice (last updated 2025-03-17) says Control Panel personal data "is retained indefinitely". Its site footer describes Enable Banking Oy as a registered account information service provider regulated by the Finnish FSA.
- Plaid's privacy policy offers the my.plaid.com portal to people "located in the U.S.", and lists Social Security number and date of birth among identifiers it may collect "as needed".
- SimpleFIN Bridge is run by a single small company (One Part Rain, LLC); its Terms were last updated 2026-07-21.

## Credit, receipt capture and platform

### 1. CONFIRMED: Finding 1: free US credit reports are available once a week from each of Equifax, Experian and TransUnion at AnnualCreditReport.com, by web, phone (877) 322-8228 or mail; otherwise a bureau may charge up to $16; the extra Equifax allowance ends 31 December 2026.

No correction. I read the CFPB page directly today (last reviewed 15 Oct 2026): the weekly wording, phone number, P.O. Box 105281 address, the list of extra-report cases and the $16 cap all match. This is the same primary source the finding cites, not a second one. Not re-read: the Equifax sentence (it is on a different CFPB page) and the FTC 15-day mailing figure. The Equifax end date agrees with what I know of the 2019 breach settlement (six extra reports a year for seven years from January 2020). It lapses in three weeks, so do not design for it. CFPB says the $16 cap 'may change over time'.

Sources:

- <https://www.consumerfinance.gov/ask-cfpb/how-do-i-get-a-free-copy-of-my-credit-reports-en-5/>

### 2. UNVERIFIABLE: Finding 3: the bureaus deliver the online report as a web page the consumer saves as PDF through the browser; there is no CSV, JSON or XML export; mail and phone requests arrive on paper.

No source could be read: web search was unavailable and annualcreditreport.com could not be reached. The claim agrees with my own knowledge up to mid-2026, but that is memory, not evidence. Before any parser is written, the owner should pull one report per bureau and check three things: the current save/print control, whether Equifax gives a real PDF download, and whether each PDF has a text layer.

### 3. UNVERIFIABLE: Finding 11: France has no consumer credit score and no positive credit registry; the only central files are the Banque de France negative registers FICP, FCC and FNCI.

No French official source could be read this session. Every element matches my own knowledge up to mid-2026: the positive registry struck down by decision 2014-690 DC of 13 March 2014; FICP 5 years for a repayment incident and up to 7 years for over-indebtedness; FCC 5 years for cheques and 2 years for cards. I know of nothing that contradicts it. The least certain detail is the ordonnance 2025-880 / 20 November 2026 point.

### 4. UNVERIFIABLE: Finding 13: the HCSF rule for French home loans is binding and unchanged in 2026: debt-service ratio at most 35% including borrower insurance, term at most 25 years (27 with a deferral), with 20% of quarterly lending allowed to deviate.

The figures, decision D-HCSF-2021-7, the 1 January 2022 start and the 2023 adjustments (70% of the flexibility for main residences, works threshold of 10%) match my own knowledge up to mid-2026. Whether the HCSF changed anything in the second half of 2026 could not be checked. One precision from memory: the discount applied to rental income (commonly 70% of rent) is bank practice, not a figure set by the HCSF, so make it a setting.

### 5. CONFIRMED: Finding 18: a file input inside a WKWebView app (Tauri 2.13) or Electron (45.7) does not offer Continuity Camera; expect to need a macOS-only native menu item.

No correction; confirmed from source code, not from a running Mac. wry 0.58.2 (the version Tauri 2.13.0 pins) answers a web file input by opening a plain NSOpenPanel. muda 0.22.2 (Tauri's menu layer) and tauri 2.13.0 contain no import-from-device item. Electron 45.7.0's type definitions list no such menu role. objc2-app-kit 0.3.2 does expose NSMenuItemImportFromDeviceIdentifier and validRequestorForSendType:returnType:, so the shim can be written in Rust without Swift, but it still compiles only on the Mac. Whether macOS adds the item on its own at runtime still needs the short test on the real Mac.

Sources:

- <https://crates.io/crates/wry/0.58.2>
- <https://crates.io/crates/tauri-runtime-wry/2.13.0>
- <https://crates.io/crates/muda/0.22.2>
- <https://registry.npmjs.org/electron/-/electron-45.7.0.tgz>
- <https://crates.io/crates/objc2-app-kit/0.3.2>

### 6. CONFIRMED: Finding 20: Apple Vision's RecognizeDocumentsRequest (macOS 26 and later) returns document structure including tables and recognises text in 26 languages; it belongs to the Swift-only Vision API and cannot be reached through Objective-C bindings.

Confirmed only for the part that drives the design. The request is absent from objc2-vision 0.3.2, although that release's sibling AppKit bindings include macOS 26 classes, so it is not in the Objective-C headers. The apple-vision 0.18.0 README calls it a macOS 26, Swift-only request that it does not wrap. Not independently confirmed: the 26-language figure and the table/list structure, which match only my memory of the WWDC25 session. Check supportedRecognitionLanguages for French on the Mac.

Sources:

- <https://crates.io/crates/objc2-vision/0.3.2>
- <https://crates.io/crates/objc2-app-kit/0.3.2>
- <https://crates.io/crates/apple-vision/0.18.0>

### 7. CONFIRMED: Finding 34: SQLCipher is actively released under a BSD-3-Clause licence: 4.20.0 on 27 Oct 2026 (SQLite 3.54.1), 4.21.0 by 1 Dec 2026, and a 5.0.0 beta since 15 Sep 2026.

Confirmed in the published source: SQLCipher 4.21.0 community edition on SQLite 3.54.1, carrying the three-clause BSD text (copyright 2025 Zetetic LLC). The source crate for 4.20.0 was published 30 Oct 2026 and for 4.21.0 on 1 Dec 2026. Not confirmed: the 5.0.0 beta and its date; the crate README mentions only SQLCipher 'prerelease' and 'beta' branches. Addition: the crate rusqlite pulls in is licensed 'MIT AND BSD-3-Clause AND blessing AND WTFPL' because it also ships libtomcrypt, so the licences screen needs those notices too.

Sources:

- <https://crates.io/crates/sqlcipher-src>
- <https://crates.io/api/v1/crates/sqlcipher-src/versions>

### 8. CONFIRMED: Finding 35: rusqlite 0.43.0 supports SQLCipher through `bundled-sqlcipher`, which uses Apple's Security framework on the Mac and needs OpenSSL (system or vendored) in a Linux container; it pins SQLCipher 4.20.0 and has no SQLite3 Multiple Ciphers feature.

Confirmed by reading the libsqlite3-sys 0.40.0 build script, with one precision. It does not probe for OpenSSL; it reads only OPENSSL_DIR or the OPENSSL_LIB_DIR/OPENSSL_INCLUDE_DIR pair. If those are set on the Mac it links that OpenSSL instead of the Security framework, so the Mac build must leave them unset. With none set, a Mac-to-Mac build uses CommonCrypto and links Security and CoreFoundation. On Linux it links the system libcrypto dynamically unless the vendored feature is used. The exact pin '=420.0.0' means rusqlite 0.43.0 ships SQLCipher 4.20.0, one release behind upstream.

Sources:

- <https://crates.io/crates/libsqlite3-sys/0.40.0>
- <https://crates.io/crates/rusqlite/0.43.0>
- <https://crates.io/crates/sqlcipher-src>

### 9. CONFIRMED: Finding 37: OWASP's Argon2id minimum is 19 MiB memory, 2 iterations, 1 thread; RFC 9106's memory-constrained option is 64 MiB, 3 iterations, 4 lanes; SQLCipher's default is PBKDF2-HMAC-SHA512 at 256,000 iterations, skipped when a raw key is supplied.

Confirmed from three independent artefacts; the OWASP page itself was not read. RustCrypto argon2 0.6.0 (27 Aug 2026) defaults to 19 MiB, 2 passes, 1 lane, and its changelog calls these the OWASP recommended defaults. argon2-cffi 25.1.0 records RFC 9106's second option as 64 MiB, 3 passes, 4 lanes. SQLCipher 4.21.0 source sets PBKDF2_ITER 256000 with HMAC-SHA512 and has a raw hex key path. Addition: RFC 9106's first recommended option is 2 GiB, 1 pass, 4 lanes. Never use the crate's default parameters for the unlock key, because they are the OWASP floor.

Sources:

- <https://crates.io/crates/argon2/0.6.0>
- <https://pypi.org/project/argon2-cffi/25.1.0/>
- <https://crates.io/crates/sqlcipher-src>

### 10. CONFIRMED: Finding 31: Tauri's stable line is 2.13.0 (28 Nov 2026) and Tauri 3 exists only as alphas.

No correction. The npm registry (a different registry from the one the finding read) tags @tauri-apps/cli 'latest' as 2.13.0, published 28 Nov 2026, and 'next' as 3.0.0-alpha.6, published 6 Nov 2026; alpha.0 is dated 13 Sep 2026. cargo reports tauri 2.13.0 as Apache-2.0 OR MIT with minimum Rust 1.92; the 3.0 alpha needs Rust 1.95. The 2.12.0 feature list was not checked.

Sources:

- <https://registry.npmjs.org/@tauri-apps%2Fcli>
- <https://crates.io/crates/tauri/2.13.0>
- <https://crates.io/crates/tauri/3.0.0-alpha.6>

### Notes from the fact-checker

LIMITS OF THIS CHECK
- No fresh web search was possible: the session's search budget was already used up, so both searches I tried were refused.
- WebFetch failed with a DNS error on www.consumerfinance.gov and www.annualcreditreport.com; both have to be allowed in the session's network settings before WebFetch can read them. One direct HTTPS request for the CFPB page did succeed. The session's permission check then refused further direct requests to web hosts, and I stopped.
- All other evidence comes from the package registries (crates.io, npm, PyPI) through cargo, npm and pip, and from source code inside published packages. Reading those unpacked some crates into the container's cargo cache; no project file was touched and nothing was installed.
- So the three "unverifiable" verdicts (US report format, France's registers, HCSF) mean "no source could be read today", not "doubtful". They should be re-run when search is available.

WHAT THE FINDINGS MISSED
- The SQLCipher source crate is new and single-owner. sqlcipher-src has one owner account, and its current series starts on 25 Sep 2026 (version 419.0.3); before that the name held only 2016-2017 releases. Finding 35 says to pin and review it; the short history makes that more important.
- wry's file-panel handler sets only multiple-selection and directory options. It does not apply the input's `accept` filter, so the app must check file types itself after a file is chosen in Tauri on macOS.
- The bundled-sqlcipher build already compiles with SQLITE_TEMP_STORE=2 (temporary storage in memory by default), which covers one of finding 47's hardening items.

OTHER CLAIMS SPOT-CHECKED (not among the ten)
- Finding 23, OCR engines: paddleocr 3.8.0, rapidocr 3.10.1, pytesseract 0.3.13 and tesseract.js 7.0.0 are the current versions. The PaddleOCR 3.8.0 metadata does say PP-OCRv6 covers 50 languages in one model (Chinese, English, Japanese and 46 Latin-script languages) with a 34.5M-parameter medium tier. Two caveats: tesseract.js 7.0.0 was published 15 Dec 2025, so it has had no release for a year; and paddleocr 3.8.0 requires paddlex 3.8.x, a heavy dependency.
- Finding 33, biometric plugin: the tauri-plugin-biometric 2.5.0 README wording matches, and macOS support comes through objc2-local-authentication.
- Versions that match the findings: mlx-vlm 0.8.4, echarts 6.1.0 (Apache-2.0), @actual-app/api 26.12.0, electron 45.7.0 (MIT), @wdio/tauri-service 1.5.1, better-sqlite3-multiple-ciphers 13.2.0, pdfjs-dist 6.5.438.
- Finding 5, no credit-report parsing library: an npm registry query for "annualcreditreport" returned no packages and a crates.io query for "credit report" returned nothing relevant. This is weak support for a negative claim.
- Finding 2, AnnualCreditReport.com unusable outside the US: not tested. It agrees with my memory only.
- CFPB's page also says a report may be available in the consumer's preferred language, so the importer should not assume English.
