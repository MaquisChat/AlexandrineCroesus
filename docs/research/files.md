# Importing downloaded statement files

Research date: 2026-12-10. See `README.md` in this folder for how to read confidence marks.

## Summary

File import is viable as the always-available local path, but it has to be built CSV-first, with OFX/QFX as a better-quality option where a bank still offers it.

Nothing here was read first-hand. WebFetch failed with a DNS error on actualbudget.org and plaid.com (both on the allowed list; they would need to be allowed in the session's network settings), and a shell lookup of PyPI metadata was denied. Every finding rests on web-search result summaries, so confidence is capped accordingly.

- **Formats:** US institutions are withdrawing QFX/OFX downloads (Bank of America in September 2025, Discover earlier), leaving CSV as the only universal format. French retail banks still widely offer CSV, OFX and QIF, but with short history windows and bank-specific CSV dialects.
- **CAMT.053:** I found no evidence that any French retail online bank offers it; it appears as a contracted business service.
- **De-duplication:** OFX FITIDs are useful but demonstrably unreliable at some banks, and QIF has no IDs at all. The mature tools all layer an exact source ID over an amount-and-date-window fuzzy match.
- **Libraries:** Python has the only mature OFX library (ofxtools, now GPL-3.0-only). Rust, TypeScript and Swift options are young, single-maintainer or dormant.
- **Multi-currency:** Actual Budget still has none. Firefly III, GnuCash, Beancount and hledger all converge on one currency per account, with transfers recorded as two legs in their own currencies.
- **Categories:** Plaid's personal finance categories and COICOP 2018 are the two reference taxonomies to map a default list onto.

## Recommendation

Build the file importer as the app's primary, complete ingestion path, and treat any bank-connection service as an optional second source feeding the same pipeline.

**Pipeline.** One platform-independent import core with no UI or OS dependencies, so agents can test it in a headless Linux container:
1. Sniff format, encoding and dialect from the bytes.
2. Parse into raw statement lines that keep every original field, the file hash and the row number.
3. Normalise: signed amount in integer minor units, account currency, operation date and value date.
4. Match against existing transactions.
5. Enrich with payee and category.
6. Send anything uncertain to a review queue.

Keep each imported file encrypted in the local vault and make every import batch undoable. Formats will change, and this lets the app re-parse history when a profile is fixed.

**Formats, in priority order.**
- **CSV:** mandatory, because US banks are converging on CSV-only. Drive it from declarative per-institution profiles, in the spirit of hledger's rules files. A profile holds the header fingerprint, encoding candidates (UTF-8 with or without BOM, Windows-1252, ISO-8859-15), delimiter, preamble and footer skipping, date format, decimal mark, amount mode and positional column mapping. Unknown headers get a mapping preview, never a guess.
- **OFX/QFX:** read both the SGML and XML forms, bank and credit-card statements first. Use the ledger balance as a reconciliation check. Leave investment statements for a later phase.
- **QIF:** best effort, for banks such as Société Générale retail that may offer nothing better.
- **PDF:** store as an attached document only in the first version.
- **CAMT.053:** skip.

**Parser code.** Own the OFX and QIF readers. They are small, and the non-Python libraries are too young to depend on, while the one mature library (ofxtools) is GPL-3.0-only. Use ofxtools and Actual Budget's in-tree parsers as behavioural references, and a mature CSV library for the chosen language. Test against a golden-file corpus of redacted real exports from each of the owner's banks; this is the most valuable test asset in the project.

**De-duplication.** Three layers, shared by file imports and API sync:
1. Source ID (FITID or API transaction ID), scoped to account and source, trusted only after an overlap check shows that bank's IDs are stable.
2. A content fingerprint: account, date, amount, normalised descriptor, plus an ordinal so two identical same-day purchases survive.
3. Fuzzy match: same account, exact amount, date within about ±7 days, descriptor similarity as tie-breaker.

Never merge two rows from the same file. Auto-merge only a unique candidate. Treat pending items as provisional and replace them when the posted version arrives.

**Payees and categories.** Keep the raw descriptor immutable. Derive a cleaned descriptor with per-country prefix stripping, and map it to a payee through an alias table. Run an ordered, user-visible rule list first, suggesting a new rule after a few consistent manual choices. Then apply a small on-device classifier trained only on this person's history, with a confidence threshold. Nothing leaves the Mac.

**Money model.** Each account has one currency. A transfer is a linked pair with each leg in its own currency and the rate derived from the pair. Reporting-currency conversion happens at display time from a local rate table. Model a French deferred-debit card as its own account.

This suits this person because it works with every one of their banks regardless of sign-up or API availability, sends nothing off the machine, and is ordinary testable code that any future toolchain can continue.

## Questions only the owner can answer

- Which exact banks and card issuers do you use in the US and in France, and which download formats does each one actually show you when logged in? This varies by customer profile and by regional branch (Crédit Agricole, Crédit Mutuel).
- Can you provide one real export file per account and per format, with personal details redacted, to serve as test fixtures?
- Are any of your French cards deferred-debit (carte à débit différé)? They need their own account model to avoid double counting.
- Are investment or savings wrappers in scope for import (brokerage, 401k/IRA, PEA, assurance-vie, livrets), or only current accounts and cards?
- Do you want reports in USD, in EUR, or switchable between the two?
- Is fetching public exchange rates from the internet (which sends no personal data) acceptable under your nothing-leaves-the-Mac rule, or should rates be entered manually or derived only from your own transfers?
- How far back do you want history? Bank export windows are often 3 to 18 months, so older years would mean typing in or extracting data from PDF statements.
- Will this app only ever be for your own use, or might you share or publish it? That decides whether GPL-licensed parsing code is acceptable.
- Should category names and the import screens be in English, French, or both?

## Findings

### 1. In the US, CSV is the only export format every major institution still offers; QFX/OFX file downloads are being withdrawn.

**Confidence:** medium

Per-institution picture from search results (mostly Quicken community threads and third-party guides, not bank pages):
- Bank of America: ended OFX support on 30 Sep 2025, covering both Direct Connect and Web Connect .qfx; the remaining export is a CSV labelled as a spreadsheet format. One Moneydance thread reported OFX still working in October 2025.
- Discover: reported to have dropped QFX/QBO (one source dates it 27 Sep 2022); CSV/Excel remain.
- Chase: 2026 guides still list CSV, QFX and QBO (some add QIF), roughly 2 years of history; one guide claims silent truncation at 1,000 rows and another claims QFX was removed.
- Wells Fargo: its help page describes a comma-delimited file and Quicken Web Connect, 90 days by default and up to 18 months for some accounts.
- American Express: help centre says recent activity and the past six statements download to Quicken, QuickBooks or CSV.
- Capital One: CSV, with QFX/OFX per guides. Citi: the dialog lists several formats but users report only CSV works reliably.
- Schwab: CSV/JSON/XML but no QFX/OFX. Fidelity: CSV.
PDF is the statement-of-record everywhere and the only route to older history. Design consequence: CSV import is the mandatory baseline for US accounts, and the app must cope with 90-day to 18-month windows through frequent overlapping imports.

Sources:

- <https://community.quicken.com/discussion/7966609/9-30-25-bank-of-america-ofx-discontinued>
- <https://community.quicken.com/discussion/7974412/bank-of-america-no-longer-supports-qfx-downloads-limits-online-transactions>
- <https://www.bogleheads.org/forum/viewtopic.php?t=462779>
- <https://www.wellsfargo.com/help/online-banking/activity-faqs/>
- <https://americanexpress.com/us/customer-service/faq.payments-statements-and-balance.download-export-transactions-software.html>
- <https://capyparse.com/blog/how-to-download-bank-statements-as-csv>
- <https://netoapp.es/en/blog/download-chase-statements/>
- <https://www.bogleheads.org/forum/viewtopic.php?t=425586>
- <https://community.quicken.com/discussion/comment/20440602>

### 2. French retail banks still widely offer CSV plus OFX and/or QIF (and PDF), but the set varies by bank and export history is short.

**Confidence:** medium

From bank FAQ pages surfaced in search:
- Caisse d'Epargne and Banque Populaire: Excel (.csv), Quicken (.qif), Money (.ofx) and PDF, with a selectable field separator shown as ";".
- BoursoBank: PDF, CSV, QIF, OFX.
- La Banque Postale: TSV, CSV, OFX (no QIF).
- Crédit Mutuel de Bretagne: Excel (.csv) or Money/Quicken (.qif or .ofx).
- Société Générale (retail FAQ): QIF, XLS, CSV, TSV. OFX is not confirmed for retail accounts; QIF was removed in 2019 and restored in February 2020.
From third-party guides:
- CIC: CSV, QIF, OFX.
- BNP Paribas: CSV, OFX, QIF, reportedly depending on customer profile.
- Crédit Agricole: XLSX by default, CSV or OFX selectable; varies across the regional caisses.
- Crédit Mutuel: some federations reportedly offer PDF only.
Reported history windows are short and inconsistent: 31 to 90 days up to 12 months for BNP, about 6 months for Société Générale. Design consequence: support OFX 1.x for French banks as the preferred format where present, CSV everywhere, QIF as a fallback, and assume monthly-or-better overlapping imports.

Sources:

- <https://www.caisse-epargne.fr/faq-particuliers/comptes-et-documents/operations/comment-exporter-mes-operations/>
- <https://www.banquepopulaire.fr/faq-particuliers/comptes-et-documents/operations/comment-exporter-mes-operations/>
- <https://www.boursobank.com/aide-en-ligne/banque/releves-et-documents-bancaires/question/comment-et-sous-quels-formats-puis-je-exporter-mes-mouvements-de-compte-et-de-carte-bancaire-26780>
- <https://www.labanquepostale.fr/particulier/faq-centre-aide/comptes-et-cartes/comptes-bancaires/format-telechargement-detail-operations.html>
- <https://www.cmb.fr/banque/assurance/credit-mutuel/web/c1_8396/telecharger-vos-operations>
- <https://particuliers.sg.fr/icd/pch/faq/documents/mes-releves-en-ligne-et-attestations>
- <https://enodev.fr/posts/fin-du-qif-a-la-societe-generale.html>
- <https://orthophinance.com/docs/manuel/a-saisir-chaque-mois/export-banque/credit-agricole/>
- <https://www.scancompte.com/banques/exporter-releve-bnp-paribas>
- <https://statementsheet.com/how-to-convert-cic-bank-statement-to-excel-csv/>

### 3. French CSV exports are bank-specific dialects that change without notice, so a single generic CSV reader will not work.

**Confidence:** medium

Observed quirks:
- Crédit Agricole: ISO-8859-15, semicolon-delimited, a preamble before the header line starting "Date;", a footer after four blank lines, and separate debit and credit euro columns. A "nouveau format 2020" variant exists.
- BoursoBank: semicolon-delimited. The header changed from camelCase (dateOp;dateVal;label;category;amount;accountNum;...) to quoted French headers ("Date Opération";"Date Valeur";Libellé;...). The new header contains two columns both named "Solde": the first is the transaction amount, the second the account balance. A related BoursoBank export is UTF-8 with BOM.
- Société Générale: described as a single signed "Montant" column.
- A French importer project notes that many French bank exports are Windows-1252 rather than UTF-8.
- Comma decimals and dd/mm/yyyy dates are the norm (GnuCash and Moneydance users needed explicit settings); one guide says BoursoBank uses year-month-day dates.
Design consequence: use declarative per-institution profiles covering header fingerprint, encoding candidates, delimiter, skipped rows and footers, date format, decimal mark, amount mode (signed, debit/credit, inverted) and positional column mapping, because header names can repeat. Detect the profile, show a preview, and fail loudly on an unknown header.

Sources:

- <https://openflyers.com/fr/doc/of4/Mod%C3%A8le-d'import-de-relev%C3%A9-bancaire-CSV-Cr%C3%A9dit-Agricole-avec-point-virgule>
- <https://wiki.gestan.fr/doku.php?id=wiki:extensv15:cyberbanque>
- <https://github.com/ThibaultLanternier/bank-data-parser/issues/5>
- <https://github.com/ThibaultLanternier/bank-data-parser/pull/8>
- <https://www.gesfine.fr/forum/viewtopic.php?t=1632&start=60>
- <https://github.com/JimTriangle/ragnance/pull/167>
- <https://lists.gnucash.org/pipermail/gnucash-user/2023-September/108665.html>
- <https://infinitekind.tenderapp.com/discussions/general-questions/13220-text-file-importer-issue>

### 4. US card CSVs disagree on sign convention, column layout and date format, so sign normalisation must be per profile.

**Confidence:** medium

- Chase credit card: Transaction Date, Post Date, Description, Category, Type, Amount, Memo; purchases are negative; dates MM/DD/YYYY. Chase checking uses a different header with a running Balance column.
- Capital One card: Transaction Date, Posted Date, Card No., Description, Category, Debit, Credit; separate positive Debit and Credit columns; year-first dates.
- American Express: one Amount column with charges positive and payments negative, the opposite of Chase (confirmed by a Beancount converter page and a 2025 GnuCash user report; exact header names not confirmed).
Design consequence: each profile declares its amount mode, and the app stores one canonical signed amount per account (outflow negative). Bank-supplied categories (Chase, Capital One) should be kept as a hint, not trusted as the category.

Sources:

- <https://www.easybankconvert.com/articles/chase-bank-statement-csv>
- <https://bankxlsx.com/blog/can-i-export-chase-transactions-to-csv-or-excel>
- <https://bankxlsx.com/blog/can-i-export-capital-one-transactions-to-csv-or-excel>
- <https://tiller.com/export-capital-one-transactions/>
- <https://beancount.io/tools/csv-to-beancount/amex>
- <https://lists.gnucash.org/pipermail/gnucash-user/2025-August/117158.html>

### 5. An OFX reader must handle both the 1.x SGML form and the 2.x XML form, three statement types, and files whose declared encoding does not match their bytes.

**Confidence:** medium

- OFX 1.x starts with a colon-delimited header (OFXHEADER:100, then version, encoding and charset lines) followed by SGML where leaf tags are often unclosed. OFX 2.x uses an XML processing instruction (<?OFX OFXHEADER="200" VERSION="230" ...?>). The current specification is 2.3, now managed by the Financial Data Exchange.
- Bank statements are STMTRS: account identification, BANKTRANLIST with a covered period and one STMTTRN per transaction, LEDGERBAL (closing balance and date) and optional AVAILBAL.
- Credit cards use CCSTMTRS; investments use INVSTMTRS. ofxtools exposes all three through one statements list, with investment transactions (BUYSTOCK, SELLSTOCK, income) carrying a security UNIQUEID such as a CUSIP, and balances in INVBAL.
- Amounts are signed from the customer's perspective.
- French users report accent corruption in OFX imports across HomeBank, Skrooge and GnuCash, typically ISO-8859-1 bytes read as UTF-8 or the reverse.
From my own prior knowledge, not confirmed in this session: QFX is OFX plus Intuit-specific tags; investment statements also carry INVPOSLIST and a SECLIST that must be joined to transactions by UNIQUEID; French banks typically emit OFX 1.0.2 SGML.
Design consequence: sniff the first bytes for form and encoding rather than trusting the header, and use LEDGERBAL as a reconciliation checkpoint after every import.

Sources:

- <https://en.wikipedia.org/wiki/Open_Financial_Exchange>
- <https://bankxlsx.com/blog/ofx-file-format-explained-tags-structure>
- <https://ofxtools.readthedocs.io/en/latest/parser.html>
- <https://github.com/christogreeff/ofx/blob/master/docs/samples/ofx-sample-2.3.xml>
- <https://answers.launchpad.net/homebank/+question/627628>
- <https://bugs.kde.org/show_bug.cgi?id=475293>
- <https://community.oracle.com/Netsuite/english/discussion/4513951/nsc-resolving-french-character-display-issues-in-netsuite-ofx-imports>

### 6. FITID is the best de-duplication key OFX offers, but it cannot be trusted blindly: some banks reissue or blank it.

**Confidence:** high

The OFX specification says each STMTTRN carries a FITID the client uses to detect previously downloaded transactions, and a GnuCash maintainer states it must be unique forever within an account. In practice:
- KMyMoney's developer reported that some banks issue a different FITID every time the same statement is downloaded, and added an option to build a hash-based ID instead.
- A Citi credit card user saw FITIDs that appeared to derive from the download date, producing duplicates whenever the date range changed.
- GnuCash users report FITIDs of "unknown", all zeros, or blank.
- GnuCash stores FITID as a hidden online_id on the split and skips any incoming transaction whose ID already exists; when a bank changed its FITIDs, users got mass "Match Missing" results.
I found no report naming a French bank that reissues FITIDs; that is untested, not confirmed safe.
Design consequence: scope the FITID to (account, source); treat it as authoritative only after an overlap check shows the bank's IDs are stable; otherwise fall back to a content fingerprint plus fuzzy matching. Reject empty or constant FITIDs outright.

Sources:

- <https://phabricator.kde.org/R261:65e3837697c9378616a7eda2ba3387d1208f288e>
- <https://mail.kde.org/pipermail/kmymoney-devel/2019-March/022961.html>
- <https://lists.gnucash.org/pipermail/gnucash-user/2023-September/108894.html>
- <https://lists.gnucash.org/pipermail/gnucash-user/2020-July/092289.html>
- <https://sourceforge.net/p/kmymoney2/bugs/328/>
- <https://bugzilla.gnome.org/show_bug.cgi?id=726142>

### 7. QIF should be the lowest-priority import format: it has no transaction ID, no currency, and ambiguous dates.

**Confidence:** high

- KMyMoney's manual says that because QIF has no per-transaction ID, matching duplicates is "haphazard at best".
- Moneydance's support notes say QIF files contain no currency or exchange-rate information, and that foreign-currency transfers tend to show up as duplicates.
- Importers must guess or ask for the date format. BoursoBank's own help page notes its QIF uses dd/MM/yyyy, which breaks some software; a GnuCash bug shows a file mixing 13/02/2004 and 11/14/2003 that cannot be parsed.
Design consequence: accept QIF only when a bank offers nothing better (Société Générale retail is the likely case), require the user to bind the file to an account and currency, infer the date order from the whole file, and de-duplicate by fingerprint and fuzzy match only.

Sources:

- <https://docs.kde.org/trunk_kf6/en/kmymoney/kmymoney/details.impexp.qifimp.html>
- <https://infinitekind.tenderapp.com/kb/importing-data-from-other-programs/possible-problems-after-qif-import>
- <https://www.boursobank.com/aide-en-ligne/banque/releves-et-documents-bancaires/question/pourquoi-le-logiciel-money-ne-reconnait-il-pas-le-format-de-date-de-mon-fichier-qif-50082292>
- <https://bugzilla.gnome.org/show_bug.cgi?id=142424>
- <https://en.wikipedia.org/wiki/Quicken_Interchange_Format>

### 8. I found no evidence that CAMT.053 is available to French retail customers; it appears as a contracted business service.

**Confidence:** medium

- The retail FAQ pages surfaced for Caisse d'Epargne, Banque Populaire, BoursoBank, La Banque Postale, Crédit Mutuel de Bretagne and Société Générale list only CSV, TSV, XLS, QIF, OFX and PDF.
- The CFONB guide for camt.053 says the formats mainly used in France for statements are CFONB 120 and SWIFT MT940, and that setting up the camt.053 service requires an agreement between the bank and the account holder.
- A Caisse d'Epargne business document lists camt.053 "subject to availability"; other sources show it delivered over EBICS, SwiftNet or web file transfer, which are corporate channels.
This is absence of evidence, not a bank statement that retail customers are excluded. Actual Budget and the Firefly III data importer both import CAMT.053, so reference implementations exist if it is ever needed. Design consequence: leave CAMT.053 out of the first version.

Sources:

- <https://www.cfonb.org/fichiers/20151127164432_Guide_dutilisation_ISO20022__Releve_de_compte__camt_053__V_1_1__Octobre_2015.pdf>
- <https://www.img.caisse-epargne.fr/app/uploads/sites/7/2024/11/08102243/ce-net-formats-et-delais.pdf>
- <https://www.mesfluxdepaiement.fr/releves-de-compte>
- <https://www.labanquepostale.fr/entreprises/gerer-quotidien/echanges-donnees/EBICS.html>
- <https://actualbudget.org/docs/transactions/importing>
- <https://docs.firefly-iii.org/how-to/data-importer/import/file/>

### 9. Python has the only mature OFX library, and it is now GPL-3.0-only; the other maintained Python pieces are MIT.

**Confidence:** medium

- ofxtools: PyPI lists GPL-3.0-only; latest 1.1.1, with the page's release date shown as 3 Dec 2026 (1.1.0 dated 12 Jun 2026). Python 3.10+, standard library only, handles OFX 1.x SGML and 2.x XML, including investment statements. Older releases carried an MIT classifier.
- ofxparse: 0.21, MIT, last published over five years ago, rated inactive. A fork, ofxparse2 0.2.2 (20 Apr 2025, MIT), adds encoding detection.
- quiffen (QIF): 4.0.1, released 31 Dec 2025, MIT from 4.0.0 (GPL-3.0 before).
- beangulp (Beancount importer framework): 0.2.0, released 20 Jan 2025; licence reported as GPL-2.0 by one stale source, unconfirmed.
- smart_importer: 1.2, released 17 Oct 2025, MIT.
- ofxstatement has French plugins (ofxstatement-french 1.5.0; a La Banque Postale PDF-to-OFX plugin); versions and dates not confirmed.
- libofx, the C library: 0.10.9, GPLv2.
Design consequence: a GPL parser is fine for a strictly personal tool but constrains any later distribution; if that matters, the OFX reader must be the project's own code or an MIT library.

Sources:

- <https://pypi.org/project/ofxtools/>
- <https://ofxtools.readthedocs.io/en/latest/>
- <https://pypi.org/project/ofxparse/>
- <https://pypi.org/project/ofxparse2/>
- <https://pypi.org/project/quiffen/>
- <https://pypi.org/project/beangulp/>
- <https://libraries.io/pypi/smart-importer>
- <https://pypi.org/project/ofxstatement-french>
- <https://sourceforge.net/p/libofx/>

### 10. Outside Python, OFX and QIF parsers are young, single-maintainer or dormant; only CSV parsing is well served in Rust, TypeScript and Swift.

**Confidence:** medium

Rust:
- ofx-rs 0.2.0 (20 Mar 2026, MIT): OFX 1.x and 2.x through one entry point, decimal amounts, needs Rust 1.85; about 2,800 downloads and two releases ever.
- ofxy 0.2.0 (Sep 2025): OFX 1.x only. qfx_parser 0.1.0 (Aug 2025, MIT): self-described as for personal projects.
- qif_parser 0.4.0 (Nov 2023, MIT).
- csv 1.4.0 (MIT or Unlicense): mature.
TypeScript/JavaScript:
- ofx-data-extractor 1.5.0 (MIT, TypeScript, Node and browser). ofx-js 1.1.x (MIT, a 2026 release reported). node-ofx-parser 0.5.1 looks stale.
- papaparse 5.5.x and csv-parse 7.0.x (both MIT, updated mid-2026).
- qif-ts 1.0.0 and qif2json: current status not confirmed.
- Actual Budget (MIT) carries its own in-tree ofx2json.ts, qif2json.ts and xmlcamt2json.ts under packages/loot-core/src/server/transactions/import/.
Swift:
- SwiftOFX: MIT, last pushed April 2018, CocoaPods only; effectively dormant. No maintained Swift QIF library found.
- CSV: Apple's built-in TabularData; FastCSV 1.0.0 (MIT); BITS-Freeware swift-csv (MIT, commits December 2026).
Version numbers conflicted between cached registry pages. Design consequence: plan to own a small, fixture-tested OFX and QIF reader in whatever language the core uses, using Actual's parsers and ofxtools as behavioural references.

Sources:

- <https://lib.rs/crates/ofx-rs>
- <https://github.com/Govcraft/ofx-rs>
- <https://docs.rs/crate/ofxy/latest>
- <https://lib.rs/crates/qfx_parser>
- <https://crates.io/crates/qif_parser>
- <https://docs.rs/crate/csv/latest>
- <https://www.npmjs.com/package/ofx-data-extractor>
- <https://www.npmjs.com/package/ofx-js>
- <https://www.npmjs.com/package/node-ofx-parser>
- <https://socket.dev/npm/package/papaparse>
- <https://www.npmjs.com/package/csv-parse>
- <https://github.com/actualbudget/actual/pull/7315>
- <https://github.com/libsteve/swiftofx>
- <https://swiftpackageindex.com/malcommac/FastCSV>
- <https://github.com/BITS-Freeware/swift-csv>

### 11. The established tools all de-duplicate in two layers: an exact source ID first, then a fuzzy match on amount within a date window, and each has documented failure modes.

**Confidence:** medium

- Actual Budget: matches by imported_id first (OFX, QFX, CAMT IDs). Otherwise it looks for a transaction with the same amount within a date window, preferring the same payee and then the nearest date. Recent GitHub issues and pull requests describe the window as ±7 days; an older developer blog post says up to 5 days before. Strict ID checking is turned off for bank-synced accounts, so file rows and synced rows can match each other. Known problems: merging two distinct transactions whose IDs differ, and the import preview disagreeing with the actual import.
- GnuCash: skips on a matching online_id. Otherwise it scores candidates on date and amount closeness, check number and simple substring matches, with three user-adjustable thresholds (display, auto-add, auto-clear). The Bayesian matcher is not used for duplicates.
- Firefly III: either a content hash of the transaction as submitted (which changes if column roles or mapping change) or a unique identifier column; it also checks deleted transactions.
- hledger: deliberately does not detect duplicates; it records the latest imported date per file in a hidden .latest file and skips older records, which fails when a bank inserts transactions into the past.
- beangulp: marks new entries as duplicates when a similar existing entry falls within a date window on either side; the window is one global setting.
Design consequence: never auto-merge two rows from the same file, auto-merge only when exactly one candidate exists, send the rest to a review queue, and make every import batch undoable.

Sources:

- <https://medium.com/actualbudget/how-transaction-reconciliation-works-8dc5749bbd21>
- <https://actualbudget.org/docs/transactions/importing>
- <https://github.com/actualbudget/actual/issues/2562>
- <https://github.com/actualbudget/actual/pull/9001>
- <https://github.com/actualbudget/actual/pull/8468>
- <https://bugzilla.gnome.org/show_bug.cgi?id=776636>
- <https://docs.firefly-iii.org/references/data-importer/duplicate-detection/>
- <https://hledger.org/1.52/hledger.html>
- <https://github.com/hledgerorg/hledger/issues/1960>
- <https://github.com/beancount/beangulp/blob/master/beangulp/extract.py>

### 12. Matching a file import against API-synced data must expect pending and posted versions to differ in ID, amount and name, and French deferred-debit cards to appear twice.

**Confidence:** medium

- Plaid models a posted transaction as a new record, not an update: the pending one is removed and the posted one carries a pending_transaction_id pointing back. Plaid says the name and amount may change between the two, that the link is sometimes missing, and that some institutions (it names Capital One and USAA) provide no pending data at all.
- A downloaded statement file contains only posted transactions, so a synced pending item will meet its posted file row with a different date and possibly a different amount.
- French deferred-debit cards: purchases are grouped and debited once a month. One guide warns that Crédit Agricole's CSV can contain the card purchase detail that is already counted in the monthly card debit; Bankin' notes that banks differ on whether each purchase or only the monthly total appears on the current account.
Design consequence: keep pending items provisional and replace rather than merge them; allow an amount tolerance only when matching a pending item; and model a deferred-debit card as its own account whose monthly debit is a transfer from the current account.

Sources:

- <https://plaid.com/docs/transactions/transactions-data/>
- <https://plaid.com/blog/finding-the-right-fit-how-plaid-reconciles-pending-and-posted-transactions>
- <https://orthophinance.com/docs/manuel/a-saisir-chaque-mois/export-banque/credit-agricole/>
- <https://support.bankin.com/hc/fr/articles/10699249026065-Cartes-%C3%A0-d%C3%A9bit-diff%C3%A9r%C3%A9>
- <https://www.caisse-epargne.fr/faq-particuliers/cartes/utilisation-de-ma-carte-de-paiement/comment-consulter-les-depenses-realisees-avec-ma-carte-bancaire-a-debit-differe/>

### 13. Proven categorisation is rules first with a small local learner trained only on the user's own history; none of the core tools ships built-in cloud or LLM categorisation.

**Confidence:** medium

- Actual Budget: keeps the raw bank text as an immutable "imported payee" separate from the payee entity. On import it looks for an exact payee-name match, then runs rules; payee-rename rules it creates run in a "pre" stage, and matching is case-insensitive. It also creates and updates category rules from the user's choices (the API exposes this as learnCategories).
- Firefly III: a trigger/action rule engine (set category, budget, tags, description) with strict (all triggers) or non-strict (any trigger) rules; it cannot mix AND and OR, and failed actions are not reported in the UI. No built-in machine learning; the AI add-ons found are third-party.
- GnuCash: an optional Bayesian matcher learns the destination account from description tokens split on whitespace; learned data is stored per account and can be inspected and deleted in an Import Map Editor. Older versions keyed it by account name, so renames broke it.
- smart_importer (Beancount): hooks that predict postings and payees from the user's existing ledger entries. From my prior knowledge, unconfirmed here: it uses a scikit-learn pipeline with a support-vector classifier.
- hledger: regex "if" rules in the CSV rules file.
Payee clean-up guidance: strip the bank's own labels and processor prefixes first ("SQ *", "TST*", POS DEBIT; in France PRLV SEPA, VIR SEPA and variants like PRELEVMNT), and always keep the original string. Design consequence: an ordered, visible rule list, then an on-device classifier with a confidence threshold and an explanation.

Sources:

- <https://actualbudget.org/docs/budgeting/rules/>
- <https://actualbudget.org/docs/transactions/payees>
- <https://actualbudget.com/docs/api/reference>
- <https://docs.firefly-iii.org/how-to/firefly-iii/features/rules/>
- <https://wiki.gnucash.org/wiki/Bayes>
- <https://lists.gnucash.org/pipermail/gnucash-devel/2022-July/046261.html>
- <https://pypi.org/project/smart-importer/>
- <https://community.tiller.com/t/stripping-prefixes-from-transactions/21772>
- <https://www.credit-agricole.fr/content/dam/assetsca/cr891/commun/documents/tarifs/abre_operations_bancaire.pdf>
- <https://plaid.com/blog/transaction-enrichment-engine>

### 14. Actual Budget still has no native multi-currency; the tools that do handle USD and EUR give each account one currency and record a transfer as two legs, each in its own currency.

**Confidence:** medium

- Actual Budget: its documentation says the software is "currency agnostic and does not support multi-currency"; the experimental per-account currency work exists only as unmerged pull requests. Transfers are two linked transactions created via a transfer payee; editing one side updates the other, and transfers between two on-budget accounts carry no category.
- Firefly III: each asset account has one currency; a transfer between accounts in different currencies requires the amount in both currencies, and Firefly trusts the amounts the user enters rather than a computed rate. When both sides of an imported row are asset accounts it creates a transfer.
- GnuCash: a transfer between accounts in different currencies asks for either the rate or the amount received; optional trading accounts keep each currency balanced; reports need a price for the pair.
- Beancount and hledger: every amount carries its commodity; a conversion is written with a per-unit or total price (@ or @@), and hledger can instead post both sides against an equity:conversion account.
Reported current versions, each from a single search: Actual v26.12.0 (1 Dec 2026, MIT), Firefly III v6.7.15 (1 Dec 2026, AGPL-3.0), GnuCash 5.17 (26 Sep 2026), hledger 2.0 (1 Dec 2026).
Design consequence: store amounts in the account's own currency, store both legs of a cross-currency transfer and derive the rate from them, and convert to a reporting currency only at display time from a local rate table.

Sources:

- <https://actualbudget.org/docs/budgeting/multi-currency/>
- <https://github.com/actualbudget/actual/pull/9356>
- <https://actualbudget.org/docs/transactions/transfers>
- <https://docs.firefly-iii.org/how-to/firefly-iii/features/currencies/>
- <https://docs.firefly-iii.org/how-to/data-importer/import/transfers/index.md>
- <https://code.gnucash.org/docs/C/gnucash-guide/currency_trading_accts.html>
- <https://code.gnucash.org/docs/C/gnucash-manual/trans-currency-enter.html>
- <https://hledger.org/currency-conversion.html>
- <https://groups.google.com/g/beancount/c/Vbki-7UvBgY/m/yCFRIt0OAgAJ>
- <https://hledger.org/relnotes.html>

### 15. There is no shared US/French default category list to adopt; the two usable anchors are Plaid's personal finance categories and COICOP 2018.

**Confidence:** medium

- Plaid's original personal finance category taxonomy has about 16 primary and 104 detailed categories; a second version (PFCv2) was released in December 2025, and Plaid publishes both as a CSV. Primaries confirmed in search include GENERAL_MERCHANDISE; the full list (income, transfers in and out, loan payments, bank fees, entertainment, food and drink, home improvement, medical, personal care, general services, government and non-profit, transportation, travel, rent and utilities) is from my prior knowledge.
- COICOP 2018, the UN classification that INSEE also publishes, has 13 household divisions: food; alcohol and tobacco; clothing; housing and energy; furnishings; health; transport; information and communication; recreation, sport and culture; education; restaurants and accommodation; insurance and financial services; personal care and miscellaneous. Divisions 05 to 07 are from my prior knowledge.
- Actual Budget ships only "a few basic categories"; Firefly III has no defaults.
My proposal (not a sourced fact): about 15 two-level groups with English and French labels — Income; Housing; Utilities and telecom; Groceries; Restaurants; Transport; Health; Insurance and bank fees; Shopping; Leisure and subscriptions; Travel; Education and children; Personal care; Taxes; Gifts and donations; plus Cash withdrawals and Uncategorised. Transfers, card payments and moves into savings or investment accounts should be a transaction type, not a category. Each leaf should carry a Plaid and a COICOP mapping so bank-supplied or API-supplied categories can seed it.

Sources:

- <https://plaid.com/docs/transactions/pfc-migration/>
- <https://plaid.com/blog/transactions-categorization-taxonomy/>
- <https://plaid.com/documents/pfc-taxonomy-all.csv>
- <https://unstats.un.org/unsd/classifications/coicop>
- <https://en.wikipedia.org/wiki/Classification_of_Individual_Consumption_According_to_Purpose>
- <https://www.insee.fr/en/plan-du-site/nomenclature/coicop2018>
- <https://actualbudget.org/docs/budgeting/categories/>
