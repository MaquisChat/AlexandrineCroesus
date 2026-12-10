# Credit reporting in the United States and France

Research date: 2026-12-10. See `README.md` in this folder for how to read confidence marks.

## Summary

Scope and access note first: the WebFetch tool could not resolve any host in this session (www.annualcreditreport.com, www.consumerfinance.gov, plaid.com all failed with DNS errors). I read consumerfinance.gov (13 CFPB pages) and one plaid.com docs page directly with a plain HTTPS request through the session proxy instead. annualcreditreport.com answered that same plain request with HTTP 403, so I did NOT read it directly; everything about that site comes from CFPB pages I read plus search results (FTC, law-firm guides, the site's own "foreign location" page as quoted in search). github.com, banque-france.fr, hcsf and service-public pages were search-only.

United States: an individual gets free reports from Equifax, Experian and TransUnion weekly online at AnnualCreditReport.com (also by phone or mail, delivered on paper), with no score included. The online site is US-only and identity-gated, so retrieval is a manual step on the owner's Mac; the report arrives as an on-screen page saved as PDF (browser print-to-PDF for Experian and TransUnion, a download/print option for Equifax), and I found no machine-readable export and no API an individual can use (bureau APIs require a credentialed business with an FCRA permissible purpose). No mature open-source parser for the three US layouts exists; one small in-browser project is the closest reference. Scores come from card issuers, bureau free accounts, myFICO or counselors, and are published only as factor weights (FICO 35/30/15/10/10; VantageScore 4.0 41/20/20/11/6/2), so the app should log real scores rather than invent one. CFPB pages give clear, citable guidance (pay on time, under 30 percent utilisation with top scorers under 10 percent, 45-day mortgage shopping window, dispute errors for free) and clear red lines (never dispute accurate information, no guaranteed score gains).

France: there is no consumer credit score and no positive credit registry (the planned one was struck down in 2014). The Banque de France keeps only negative registers (FICP, FCC, FNCI); an individual checks them free online, by post or at a branch and receives a "relevé". Lenders instead apply the binding HCSF rule (debt-service ratio at most 35 percent of pre-tax net income including borrower insurance, at most 25 years, 27 with deferral, 20 percent flexibility margin; unchanged in 2026), the usury cap (5.40 percent APR for fixed mortgages of 20 years or more in Q4 2026), and their own judgement of "reste a vivre", job stability, the last three months of statements, savings and down payment. All of those French measures can be computed locally from transactions and debts, which makes the French side a calculator and the US side a document vault plus tracker.

## Recommendation

Build one Credit section with two country views that share the app's existing accounts, debts and transactions, and treat the two countries as different problems.

United States view: a document vault plus a tracker, not a score engine.
1. Import, never fetch. The owner downloads each bureau's report by hand on the Mac (on a US connection) and drops the PDF into the app; paper reports that arrive by mail are photographed with the iPhone and read with on-device text recognition. No automation of AnnualCreditReport.com and no cloud extraction service, because the site blocks non-US and non-browser access and nothing personal may leave the machine.
2. Parse locally with three small bureau-specific readers into one normalised record (identity lines, accounts with limit, balance, status, dates and payment history, hard and soft inquiries, collections, public records). Expect these readers to break when a bureau changes its layout, so every import ends in a review screen where the owner confirms or corrects fields, and full manual entry always works. Keep the original PDF encrypted next to the parsed data. Develop the readers against synthetic sample PDFs so cloud build agents never handle a real report; real reports are tested only on the Mac.
3. Make the value come from comparison: differences between pulls (new accounts, new inquiries, address or name changes, status changes) and differences between bureaus. That is the fraud and error check CFPB describes.
4. Compute utilisation from card data the bank connection already provides (statement balance, credit limit, statement date, due date), per card and in total, with CFPB's 30 percent and 10 percent markers, a reminder a few days before each statement closes, and due-date reminders. This works without any bureau data.
5. Keep a score log entered by hand: value, date, model (for example FICO Score 8 or VantageScore 3.0), bureau and where it came from. Show the published factor weights as explanation only. Do not compute or predict a score; the formulas are private and an invented number would mislead.
6. Guidance as short, dated cards quoting CFPB with the source link and review date, stored in a versioned local data file. A dispute tracker (letter checklist from CFPB, sent date, 30-day timer, outcome) that opens only for an item the owner marks as wrong. No point-gain promises, no advice to dispute accurate entries.
7. A pull calendar: weekly is permitted, so suggest something sustainable such as one bureau per month in rotation, and all three before any major application.

France view: a lender's-eye calculator, computed entirely on the Mac.
1. A "borrower file" panel: HCSF debt-service ratio (all loan payments including borrower insurance over pre-tax net income) against 35 percent, term against 25 years, a what-if for a new loan, and maximum borrowing at a chosen rate.
2. Reste à vivre for the household, shown as an amount with the note that each bank sets its own minimum.
3. A rolling three-month account-conduct summary from French transactions: days overdrawn, lowest balance, rejected debits, bank incident fees, salary regularity, monthly saving.
4. Savings and down payment: down payment as a share of price plus fees, and savings left afterwards.
5. Usury check: compare an offer's TAEG with the current cap from a small quarterly table.
6. Banque de France status: a log of each access request (date, channel, result) with the scanned relevé and a reminder, since a clean file is the French equivalent of a clean report.

Why this shape for this person: the US gives rich documents but no programmatic access for an individual, so the work is safe import, careful parsing and change detection; France gives no document and no score at all, so the useful thing is to reproduce the arithmetic a French bank will do. Keeping every regulatory number (35 percent, 25 years, usury caps, CFPB thresholds, factor weights) in one dated data file with its source link means a future tool or person can update them without touching code.

Not verified and worth a five-minute check by the owner on the live sites: the exact save/download controls each bureau shows today on AnnualCreditReport.com, and whether the Banque de France online request returns the relevé on screen or only by post.

## Questions only the owner can answer

- Where are you physically most of the year? AnnualCreditReport.com works online only from the United States, so if you are mostly in France the US reports would have to come by mail to a US address. Do you have a US mailing address you can use?
- Do you have a Social Security number and an established file at all three US bureaus, and are any of your files frozen or under a fraud alert?
- Are you planning a specific loan in either country (for example a French mortgage or a US mortgage or car loan), and roughly when? This decides whether the French borrowing simulator or the US pre-application checks should be built first.
- Would any French borrowing be on your own or with a partner? The French ratio and reste à vivre are computed per household, so the app would need the other person's income and debts.
- What kind of income do you have (permanent French salary, self-employment, income paid in dollars)? French banks treat these differently and the app needs to know which income to count and in which currency.
- Which score sources do you already have access to (a card that shows a FICO score, a bureau account, Credit Karma), and are you content to type scores in by hand?
- Are you willing to open free accounts directly with the bureaus (which brings marketing and more of your data held by them), or do you want to stay with AnnualCreditReport.com only?
- Do you want the app to help draft and track dispute letters, or only to flag things for you to handle yourself?
- Do you already have a Banque de France personal space or FranceConnect login, and have you ever had an FICP or FCC listing that the app should track through to its removal date?
- How often do you realistically want to pull US reports: monthly rotation, quarterly, or only before a major application?

## Findings

### 1. Free US credit reports are available once a week from each of Equifax, Experian and TransUnion at AnnualCreditReport.com, with online, phone and mail channels; the extra Equifax allowance ends 31 December 2026.

**Confidence:** high

Read directly on CFPB (page last reviewed 15 Oct 2026): "once a week at AnnualCreditReport.com" plus the statutory right to one free report per company every 12 months. Channels: online; phone (877) 322-8228; or mail the Annual Credit Report Request form to Annual Credit Report Request Service, P.O. Box 105281, Atlanta, GA 30348-5281. Extra free reports apply after an adverse-action notice (request within 60 days), fraud alert, unemployment, public assistance or state law; otherwise a bureau may charge up to $16. CFPB's "Understand your credit score" page says Equifax offers six additional free reports every 12 months until 31 Dec 2026. FTC (search result, not read) says phone and mail requests are mailed within 15 days. Design impact: a pull-reminder schedule (weekly is allowed; monthly or quarterly is realistic) and no cost to model.

Sources:

- <https://www.consumerfinance.gov/ask-cfpb/how-do-i-get-a-free-copy-of-my-credit-reports-en-5/>
- <https://www.consumerfinance.gov/consumer-tools/credit-reports-and-scores/understand-your-credit-score/>
- <https://consumer.ftc.gov/articles/free-credit-reports>

### 2. AnnualCreditReport.com cannot be used from outside the United States and cannot be automated; retrieval has to be a manual step by the owner on a US connection, or a mail request.

**Confidence:** medium

The site's own foreign-location page (quoted in search results, not opened by me) says: "The AnnualCreditReport.com website is not currently available at your location" and points to mail requests. A plain non-browser HTTPS request from this cloud container returned HTTP 403 (I observed this; whether the cause is geography or bot protection is not established). Each bureau also runs its own identity verification (security questions or one-time codes) per law-firm guides. Design impact for someone who lives between the US and France: the app must only import files the owner fetched by hand, must support a paper report (mailed, then photographed or scanned), and no build agent should ever try to script the site.

Sources:

- <https://www.annualcreditreport.com/foreignLocation.action>
- <https://www.kiplinger.com/article/credit/T017-C001-S001-credit-report-access-denied.html>
- <https://www.carolinalaw.com/wp-content/uploads/2026/04/How-to-Request-Download-Your-Credit-Report.pdf>

### 3. The bureaus deliver the online report as a web page that the consumer saves as PDF; I found no CSV, JSON or XML export for consumers. Mail and phone requests arrive on paper.

**Confidence:** medium

From law-firm walkthroughs (search snippets only; labels vary by year): Experian shows a "Print or Save Report" / "Print Your Report" control and the user chooses "Save as PDF" in the browser print dialog; TransUnion has "Print or Save My Report" (older guides: "Save & Print"), again via the print dialog, and one guide warns the TransUnion output can be cut off at the page edge unless scaled to 85-90 percent; Equifax offers a download/print option (a 2023 guide describes a download button that saves a file). Guides insist on a computer rather than a phone and on saving before leaving the session, because the view may not be reachable again without a new request. So the PDFs are browser-rendered, text-based, and their pagination depends on the browser and print scale used. The absence of a machine-readable export is a negative result from searching, not a statement by the bureaus. Exact current button labels could not be verified because the site was unreachable.

Sources:

- <https://www.christiearkovich.com/files/how-to-pull-your-credit-report.pdf>
- <https://www.carolinalaw.com/wp-content/uploads/2026/04/How-to-Request-Download-Your-Credit-Report.pdf>
- <https://www.consumerrights.law/blog/how-to-get-all-three-credit-reports-free-annualcreditreport>
- <https://hicklepllc.com/2021/02/19/how-to-pull-your-credit-report-and-save-it-as-a-pdf/>

### 4. All three reports carry the same five kinds of content (personal information, accounts, collections, public records, inquiries), but the bureaus group and label them differently, so one normalised schema with three bureau-specific readers is needed.

**Confidence:** high

Read directly on CFPB (reviewed 29 Oct 2026): personal information (names used, current and former addresses, birth date, Social Security number, phone numbers); credit accounts (type such as mortgage/installment/revolving, status, credit limit or amount, balance, payment history, dates opened and closed, creditor name); collection items (missed payments, loans sent to collections, overdue child support); public records (bankruptcies); inquiries. CFPB inquiry page (reviewed 20 Nov 2026): soft inquiries are shown only on the consumer's own copy, hard inquiries are visible to lenders. Retention: most negative items 7 years, bankruptcies up to 10. Layout differences (secondary sources, medium confidence): Equifax splits accounts into revolving, mortgage, installment and other, groups bankruptcies with collections under negative information, and separates hard from soft inquiries; TransUnion labels the status field "Pay Status" where Experian and Equifax use "Status" and may show an estimated removal date; Equifax shows the original delinquency date more prominently. Reports contain no income or asset data and no score.

Sources:

- <https://www.consumerfinance.gov/ask-cfpb/what-is-a-credit-report-en-309/>
- <https://www.consumerfinance.gov/ask-cfpb/whats-a-credit-inquiry-en-1317/>
- <https://www.consumerfinance.gov/ask-cfpb/how-long-does-negative-information-remain-on-my-credit-report-en-323/>
- <https://www.experian.com/blogs/ask-experian/credit-education/report-basics/understanding-your-experian-credit-report/>
- <https://www.smartdispute.ai/how-to-read-a-credit-report/>

### 5. There is no established open-source library for parsing US credit-report PDFs; the closest reference is one small in-browser project, so the app needs its own per-bureau parsers with a manual-correction fallback.

**Confidence:** medium

Searches found owieguy/credit-card-tracker on GitHub: it turns AnnualCreditReport.com PDFs into a private dashboard, runs entirely in the browser, and (per search snippets) keeps Experian, Equifax and TransUnion parsers in docs/js/parse.js, ported from a Python build script. I could not open GitHub from this session, so its quality, licence and maintenance are unverified. Other hits are for UK reports (mintsgroupltd-coder/Creditreport, validated only against an Experian UK report), Indian bureaus, or bank and card statements; one project notes that the bureaus publish no schemas. Commercial hosted parsers exist but would send the report to an outside service, which the project rules forbid. Reliability expectation: text extraction works because these are text PDFs, but section detection is brittle to layout changes, print scale and page breaks, and the payment-history grids are the hardest part. Tests should use synthetic fixture PDFs so cloud build agents never see a real report.

Sources:

- <https://github.com/owieguy/credit-card-tracker>
- <https://github.com/mintsgroupltd-coder/Creditreport>
- <https://github.com/manojkhanwalkar/creditagent/pull/6>

### 6. No API lets an individual pull their own bureau report or score; bureau and reseller APIs are for credentialed businesses with an FCRA permissible purpose. Card data from the bank-connection service can stand in for utilisation tracking.

**Confidence:** medium

FCRA section 604(f) (per FDIC and Experian material in search results) bars obtaining a consumer report without certifying a permissible purpose to the bureau. Resellers state their credit APIs are "designed for companies that have a permissible purpose" and describe business vetting, possible on-site inspection and a multi-month approval; Experian Connect terms require the business end user to certify its purpose. These are vendor pages, not bureau documentation, and I found no bureau page that says "individuals excluded" in those words. Separately, I read Plaid's Liabilities documentation directly: for credit cards it returns last_statement_balance, last_statement_issue_date, minimum_payment_amount, next_payment_due_date, is_overdue and APRs, and the account balance object carries the credit limit; Plaid says Liabilities data is "available primarily for US financial institutions". For European current accounts the same limit field is the pre-arranged overdraft limit. That is enough to compute per-card and overall utilisation locally without any bureau.

Sources:

- <https://www.experian.com/connect/legal/terms>
- <https://www.experian.com/blogs/ask-experian/fcra-restricts-who-can-get-your-credit-report/>
- <https://crscreditapi.com/resources/credit-api>
- <https://blog.supergood.ai/p/credit-bureau-apis>
- <https://plaid.com/docs/api/products/liabilities/>

### 7. The free reports contain no credit score; scores come from card issuers and lenders, nonprofit counselors, or score services, and a person has many different scores, so the app should record scores with their model and source rather than compute one.

**Confidence:** high

Read directly on CFPB (reviewed 15 Oct 2026): free scores are available "from many credit card companies or other lenders you use, and from nonprofit credit and housing counselors"; FICO scores can be bought at myfico.com; some services give an "educational" score. CFPB's older page (2024) says a CFPB study found a meaningful difference between educational and lender scores for one in four people, and lists scores disclosed on mortgage, adverse-action and risk-based-pricing notices. Specific free offers found by search only: TransUnion's free Credit Essentials plan (daily TransUnion report and VantageScore 3.0, no card required), Experian's free account (FICO Score 8 on Experian data), myFICO's free plan (FICO Score 8 on Equifax data). Secondary sources disagree about what Capital One CreditWise and Discover currently show, so those are unconfirmed.

Sources:

- <https://www.consumerfinance.gov/ask-cfpb/where-can-i-get-my-credit-scores-en-316/>
- <https://www.consumerfinance.gov/ask-cfpb/do-i-have-to-pay-for-my-credit-score-en-1265/>
- <https://www.transunion.com/free-credit-report>
- <https://www.joinkudos.com/blog/how-and-where-to-get-your-free-fico-r-score-6-reliable-sources-in-2025>

### 8. Published factor weights: FICO is 35% payment history, 30% amounts owed, 15% length of history, 10% new credit, 10% credit mix; VantageScore 4.0 is 41% payment history, 20% depth of credit, 20% utilisation, 11% recent credit, 6% balances, 2% available credit. The exact formulas are not public.

**Confidence:** high

FICO weights are from myFICO as reported consistently by several sources. VantageScore 4.0 weights are from VantageScore's own consumer guide and fact sheet (search results). VantageScore 3.0 is commonly given as 40% payment history, 21% depth, 20% utilisation, with the remainder reported inconsistently (about 11% balances, 5% recent credit, 3% available credit), so treat the 3.0 tail as approximate. VantageScore 4.0 looks at utilisation over up to two years (trended data), whereas 3.0 looked at the latest month, which reduces the value of one-month balance timing under 4.0. Mortgage context: FHFA approved VantageScore 4.0 for Fannie Mae and Freddie Mac loans in July 2025 and, with HUD, announced in April 2026 that it is accepted from all approved lenders and for FHA loans; lenders may still use Classic FICO; FICO 10T is not yet implemented. Design impact: show weights as education and attach each logged score to its model; do not build a score simulator.

Sources:

- <https://www.myfico.com/credit-education/whats-in-your-credit-score>
- <https://vantagescore.com/consumers/blog/the-complete-guide-to-your-vantagescore>
- <https://cdn.vantagescore.com/uploads/dlm_uploads/2023/09/VantageScore-4.0-Fact-Sheet-Aug-2023.pdf>
- <https://www.chase.com/personal/credit-cards/education/credit-score/vantagescore-3-0-vs-4-0>
- <https://www.fhfa.gov/credit-scores>
- <https://newslink.mba.org/mba-newslinks/2026/april/mba-newslink-thursday-april-23-2026/breaking-advocacy-update-fhfa-hud-announce-next-steps-for-vantagescore-4-0-fico-10t-adoption/>

### 9. CFPB gives specific, citable actions: pay every bill on time; keep utilisation under 30% of total limits (the best scorers are under 10%); do not carry a balance on purpose; keep old accounts in mind when closing; apply only for credit you need; mortgage rate shopping within 45 days counts as one inquiry; checking your own credit never hurts.

**Confidence:** high

All read directly on CFPB pages reviewed Aug-Nov 2026. "Most credit scores consider repayment history as the number one factor." "Many experts recommend using less than 30 percent of your total credit limit. Consumers with the highest credit scores often use less than 10 percent." "You don't need to carry a balance... Paying off the balance in full each month helps get you the best scores." Closing cards and concentrating balances can hurt by raising utilisation. "Within a 45-day window, multiple credit checks from mortgage lenders are recorded on your credit report as a single inquiry." Hard inquiries have a small negative effect; soft inquiries and your own checks have none. Credit-builder products named by CFPB: secured cards and credit-builder loans. Two points are NOT from CFPB answer pages: statement-date timing (card issuers usually report the balance once a month around the statement closing date, so paying before the closing date lowers reported utilisation; Experian, Credit Karma, NerdWallet) and authorised-user accounts (CFPB education material says they can build history but not every issuer reports them; CFPB lists "reported as the owner when you are just an authorized user" as a common error). The app can turn these into local checks: per-card and total utilisation at statement close, a reminder a few days before each closing date, due-date reminders, a count of hard inquiries in the last 12 and 24 months, and account ages.

Sources:

- <https://www.consumerfinance.gov/ask-cfpb/how-do-i-get-and-keep-a-good-credit-score-en-318/>
- <https://www.consumerfinance.gov/consumer-tools/credit-reports-and-scores/understand-your-credit-score/>
- <https://www.consumerfinance.gov/ask-cfpb/what-exactly-happens-when-a-mortgage-lender-checks-my-credit-en-2005/>
- <https://www.consumerfinance.gov/ask-cfpb/whats-a-credit-inquiry-en-1317/>
- <https://www.consumerfinance.gov/ask-cfpb/what-are-some-ways-to-start-or-rebuild-a-good-credit-history-en-2155/>
- <https://www.experian.com/blogs/ask-experian/when-do-credit-card-payments-get-reported/>
- <https://www.consumerfinance.gov/ask-cfpb/what-are-common-credit-report-errors-that-i-should-look-for-on-my-credit-report-en-313/>

### 10. Disputing errors is free and has a defined process the app can track; CFPB's red lines for guidance are: never dispute accurate information, never promise a score increase, never pay up front for "repair".

**Confidence:** high

Read directly on CFPB. Dispute process (reviewed 2 Sep 2026): dispute in writing with the bureau and with the furnisher; include name, address, phone, report confirmation number, each error with account number, the reason, the requested correction, a marked copy of the report section and copies of evidence; certified mail with return receipt is suggested; furnishers generally must investigate and respond within 30 days; a bureau may reject a dispute as frivolous but must say so within five business days; if the item stands, the consumer can add a statement to the file. Common errors to check: wrong identity data, mixed files, accounts from identity theft, closed accounts shown open, wrong late marks, wrong dates, duplicated debts, wrong balances or limits. Credit-repair warning signs (reviewed Nov 2023): upfront fees (illegal under the Credit Repair Organizations Act), promises to remove accurate negative information ("No one can do this"), advice to dispute everything, guaranteed score increases. The Act's definition (15 U.S.C. 1679a, seen only in search snippets) covers people who sell or perform credit-improvement services for others; an app someone runs for their own file is not obviously within it, but that is my reading, not legal advice. Practical rules for the app: label content as general education with its CFPB source and review date; offer a dispute only for an item the owner marks as inaccurate; show no predicted point gains.

Sources:

- <https://www.consumerfinance.gov/ask-cfpb/how-do-i-dispute-an-error-on-my-credit-report-en-314/>
- <https://www.consumerfinance.gov/ask-cfpb/what-are-common-credit-report-errors-that-i-should-look-for-on-my-credit-report-en-313/>
- <https://www.consumerfinance.gov/ask-cfpb/how-can-i-tell-a-credit-repair-scam-from-a-reputable-credit-counselor-en-1343/>
- <https://www.consumerfinance.gov/ask-cfpb/what-is-the-difference-between-credit-counseling-and-debt-settlement-debt-consolidation-or-credit-repair-en-1449/>
- <https://www.law.cornell.edu/uscode/text/15/1679a>

### 11. France has no consumer credit score and no positive credit registry; the only central files are three negative registers kept by the Banque de France: FICP (credit repayment incidents and over-indebtedness), FCC (cheque bans and card withdrawals) and FNCI (irregular cheques).

**Confidence:** high

The planned positive registry (registre national des crédits aux particuliers) was struck down by the Conseil constitutionnel in decision 2014-690 DC of 13 March 2014 as a disproportionate intrusion on privacy. Each bank uses its own internal scoring, which is never disclosed. Durations (Banque de France and CNIL pages in search results): FICP up to 5 years for a repayment incident, removed early on regularisation, and up to 7 years for an over-indebtedness procedure; FCC 5 years for an unpaid cheque if not regularised and 2 years for a card withdrawn for misuse; FNCI holds bank account details (accounts under a cheque ban, lost or stolen cheques, closed accounts, forged cheques) and no holder names. FICP listing follows a formal notice and a 30-day window to regularise; an ACPR article gives "two unpaid instalments" as the typical trigger. The consumer-credit directive transposed by ordonnance 2025-880 applies to offers from 20 Nov 2026 and did not create a positive registry. Design impact: the French side has nothing to import or parse like a US report; a clean result is simply the absence of a listing.

Sources:

- <https://www.banque-france.fr/fr/a-votre-service/particuliers/fichiers-incident-bancaire>
- <https://www.banque-france.fr/fr/a-votre-service/particuliers/fichiers-incident-bancaire/fichier-incidents-remboursement-credits>
- <https://www.cnil.fr/fr/fnci-fichier-national-des-cheques-irreguliers>
- <https://www.banquedesterritoires.fr/prevention-du-surendettement-le-fichier-positif-ne-verra-jamais-le-jour>
- <https://acpr.banque-france.fr/system/files/import/acpr/medias/documents/20230706_article_revue_acpr_ficp.pdf>
- <https://scorecredit.fr/en/credit-score-france>

### 12. An individual checks the Banque de France registers free of charge online through a personal space on the Banque de France site, by signed letter with a copy of an identity document, or in person at a branch; the answer is a "relevé" naming the type of incident and the reporting institution, and nothing is given by phone.

**Confidence:** medium

Banque de France's own page (search result) says the right is exercised "par courrier, directement au guichet de l'une de nos agences ou en ligne" and that a registered person receives a relevé stating the type of incident and the institution it is attached to. Service-Public says the online route is the personal space on the Banque de France site (request titled "droit d'accès aux fichiers d'incidents de paiement") and that the reply is sent by post; the postal route needs a signed letter and a two-sided copy of an identity document. Third-party guides add FranceConnect login and a branch visit by appointment, and disagree on whether the online answer is immediate or posted, so the app should not assume a downloadable file. For FNCI, CNIL says the access right reveals which bank made the entry, when and why. The request is personal and cannot be made by someone else. Design impact: store the relevé as a scanned or photographed document with the date checked and the result, plus a periodic reminder; the iPhone capture path fits here.

Sources:

- <https://www.banque-france.fr/fr/a-votre-service/particuliers/fichiers-incident-bancaire>
- <https://www.service-public.gouv.fr/particuliers/vosdroits/F17608?lang=en>
- <https://www.service-public.gouv.fr/particuliers/vosdroits/F2411?lang=en>
- <https://www.cnil.fr/fr/fnci-fichier-national-des-cheques-irreguliers>
- <https://www.jechange.fr/credit/news/donnees-80-pourcent-francais-fichier-banque-de-france-credit-pris-a-votre-nom>

### 13. The HCSF rule for French home loans is binding and unchanged in 2026: debt-service ratio (taux d'effort) at most 35% including borrower insurance, loan term at most 25 years (27 with a deferral), with banks allowed to deviate on 20% of quarterly lending.

**Confidence:** high

Decision D-HCSF-2021-7 of 29 September 2021, binding on banks since 1 January 2022 (official FAQ and press release on economie.gouv.fr, seen in search results). The ratio is annual loan charges (capital, interest and borrower insurance, on all loans) divided by annual net income before income tax. A deferral of up to two years is allowed when taking possession is delayed (off-plan purchase, or works of at least 10% of the project cost), giving 27 years in total. The 20% flexibility is measured on quarterly new lending by amount; since decision D-HCSF-2023-2 at least 70% of it is reserved for main residences (previously 80%) and at least 30% for first-time buyers. For rental property, expected rent is added to income after a discount rather than netted against the payment. Broker press reports the HCSF confirmed the rules in March and September 2026; observed averages in mid-2026 were about 30.9% and 22.7 years. Design impact: compute the ratio exactly this way and show headroom to 35% and 25 years.

Sources:

- <https://www.economie.gouv.fr/files/files/directions_services/hcsf/HCSF_FAQ_decisions_octroi_credits_immobiliers.pdf>
- <https://www.economie.gouv.fr/files/files/directions_services/hcsf/HCSF%2020210914%20CP%20immo.pdf>
- <https://www.cafpi.fr/credit-immobilier/actualites/le-hcsf-maintient-les-regles-du-credit-immobilier-en-2026-ce-que-ca-change-pour-vous>
- <https://www.magnolia.fr/actualites/immobilier/credit-immobilier-fin-2026-taux-endettement-duree-emprunt-hcsf>
- <https://www.moneyvox.fr/credit/actualites/85654/credit-immo-faut-il-calculer-le-taux-endettement-de-35-avant-ou-apres-impot>

### 14. The taux d'usure is the legal maximum all-in annual rate (TAEG) a French lender may charge, reset every quarter by the Banque de France; for 1 October to 31 December 2026 it is 5.40% for fixed-rate home loans of 20 years or more.

**Confidence:** medium

The cap equals the average effective rate charged in the previous quarter increased by one third, and it covers interest, fees and borrower insurance. Q4 2026 values reported consistently by several sites citing the Journal officiel notice of 26 September 2026: fixed-rate home loans under 10 years 4.09%, 10 to under 20 years 4.68%, 20 years and over 5.40% (up from 5.29% in Q3); variable-rate 5.52%; bridging loans 6.49%. Consumer credit: over 6,000 euros 8.56%; 3,000 to 6,000 euros 15.76%; 3,000 euros or less 23.60% (the two smaller bands come from one search summary of the Banque de France table and are less certain). One site gave 5.83% for 20-year loans, contradicted by all others. I could not open the Banque de France page itself. Design impact: keep a small dated table of caps in a local data file, updated quarterly from the public Banque de France page (a request that carries no personal data), and flag any loan offer whose TAEG is close to the cap.

Sources:

- <https://www.banque-france.fr/fr/statistiques/taux-et-cours/taux-dusure-2026-q4>
- <https://www.moneyvox.fr/credit/actualites/110544/credit-immobilier-voici-les-nouveaux-taux-usure-a-partir-du-1er-octobre-2026>
- <https://ymanci.fr/credit-immobilier/actualites/taux-usure-quatrieme-trimestre-2026/>
- <https://www.jechange.fr/credit/credit-immo/taux-usure>

### 15. Beyond the HCSF ratio, French lenders judge "reste à vivre", income stability, the last three months of bank statements, savings and down payment; none of these has a legal threshold, and all can be computed locally from transactions and debts.

**Confidence:** medium

From broker and bank-education sources (commercial, consistent with each other): banks read the last three statements (sometimes six) for overdrafts, rejected direct debits, incident fees, regular saving, and undeclared loans; "reste à vivre" is income minus loan payments and fixed charges, with bank-specific minimums (one source cites 700 to 1,000 euros a month for a single person; treat as indicative); a down payment of about 10% is customary to cover notary and guarantee fees, with 15-20% earning better terms, and remaining savings after the down payment matter; permanent-contract seniority and stable income are favoured; a file under 35% can still be refused. New since 20 November 2026: overdraft facilities, including those under 200 euros or under one month, fall under consumer-credit rules and require a solvency check before any new authorisation (FBF and press), which makes overdraft behaviour more visible to banks. What the app can compute per month and over a rolling three months: HCSF debt-service ratio now and with a simulated new loan; maximum borrowing at 35% and 25 years for a given rate; reste à vivre; days overdrawn and lowest balance; counts of rejected debits and bank incident fees; salary regularity; savings rate; down payment as a share of price plus fees; savings left afterwards; the jump from current rent to the future payment; and the offer's TAEG against the usury cap.

Sources:

- <https://www.lesclesdelabanque.com/particulier/lexamen-de-votre-demande-de-credit/>
- <https://www.hestia.fr/blog/que-verifie-banque-pret-immobilier>
- <https://place-immobilier.fr/apport-credit-immobilier-10-pourcent-repere/>
- <https://fbf.fr/fr/autorisation-de-decouvert-bancaire-ce-qui-change-a-partir-du-20-novembre-2026/>
- <https://www.legifiscal.fr/actualites-fiscales/4702-decouvert-bancaire-interdiction-20-novembre-2026-encadrement-renforce.html>
- <https://www.lafinancepourtous.com/2025/09/19/credit-a-la-consommation-de-nouvelles-regles-en-2026/>
