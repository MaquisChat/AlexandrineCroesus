# Budgeting, debts, saving and investing

Research date: 2026-12-10. See `README.md` in this folder for how to read confidence marks.

## Summary

Coverage is partial, and the split matters. No web search ran: the shared search budget was already used up before my first query. WebFetch could not resolve the permitted hosts, so I read them with curl through the session proxy, which allows them. I read pages on actualbudget.org, www.consumerfinance.gov, www.annualcreditreport.com and plaid.com, and nothing else.

What that means for the findings:
- **Verified today:** how Actual Budget models envelopes, fill rules, forecasts and reports; Regulation Z rules on card interest, payment allocation and promotional rates; CFPB guidance on debt payoff, credit scores and emergency funds; Plaid's debt and holdings schemas.
- **From my own prior knowledge (to mid-2026), marked low:** every 2026 contribution limit, French ceiling and regulated rate; ECB rates and quote sources; FBAR, FATCA, PFIC and form 3916; the legal line; the academic research on debt payoff and charts.
- **Not found at all:** any 2027 US limit, the Livret A/LEP rate set on 1 August 2026 or announced for February 2027, current YNAB pricing, and research on which charts personal-finance users actually use.

A follow-up message (or a higher CLAUDE_CODE_MAX_WEB_SEARCHES_PER_SESSION) would let the low-confidence items be checked.

The main design conclusions: build one envelope engine with structured fill rules; keep one schedules table that drives forecasts and scenarios; model debts as rate tranches with a rate-convention field; keep all limits and rates in a dated, sourced table; and expect French loans and French investment accounts to be entered or imported by hand.

## Recommendation

Build a local calculation core with no screen dependencies, tested in the headless container against published examples, and put the Mac interface on top. For this person I would build the following.

1. **Ledger.** Store every amount in its native currency with its date, plus a dated EUR/USD series from the ECB daily file. Reporting currency is a toggle. This is needed because neither Actual nor (from memory) YNAB handles two currencies.

2. **Budget.** Use one envelope engine with Actual's documented rules, and keep one envelope pool per currency with explicit FX transfers, so exchange-rate moves never change "money to budget". Add a structured fill-rule table (fixed, refill-to-cap, save-by-date, percent of income, average, remainder, priorities). That one table covers sinking funds and pay-yourself-first. Show 50/30/20 as a report overlay, not a second engine.

3. **Schedules.** One table of recurring items feeds the bill calendar, the low-balance forecast and up to four named scenarios.

4. **Debts.** One debt record with rate tranches, a rate-convention field (US APR or French TAEG, normalised to an effective annual rate), promo type and expiry, and either a computed schedule (US fixed-rate loans) or an imported lender schedule (French loans, with insurance and prepayment indemnity). The planner shows avalanche, snowball and a threshold hybrid side by side, with deferred-interest deadlines always first. Use the Regulation Z commentary examples as test fixtures.

5. **Capital.** Owner-set emergency-fund months, an explicit savings-rate formula, and an investable-surplus figure. Add a rule-based "next dollar/euro" ordering that stops at account-type level.

6. **Limits and rates.** Keep them in a dated, sourced parameter table and re-verify before first use. Every 2026 and 2027 figure in this report that is marked low needs a primary-source check.

7. **Holdings.** Own security master; OFX and French CSV importers; prices from statements first. Any per-ticker quote lookup is off by default, because it reveals the holdings list to the provider. Compute time-weighted return and XIRR in both currencies.

8. **Cross-border and credit.** Flags and trigger numbers only, with a US credit panel and a separate French one.

9. **Charts, in build order.** Budget-versus-actual bars, category trend lines, net worth with debt below the axis, payoff projection per strategy, forecast line with low-balance markers; then Sankey, treemap drill-down and calendar heatmap for review. I would show savings rate as a trend line with a target band instead of a gauge, since a gauge shows one number and no direction; that is my judgement, not a sourced finding.

Word every output as the consequence of the owner's own rules, with assumptions and verification dates visible.

## Questions only the owner can answer

- What is your tax status: are you a US citizen or green-card holder, and in which country are you tax-resident? This decides which cross-border flags (FBAR, Form 8938, PFIC, French form 3916) apply to you.
- Where do you earn and spend: mostly dollars, mostly euros, or both? Which currency should totals and net worth be shown in by default, and do you accept one envelope pool per currency?
- Which debts do you have today (US cards with promotional or deferred-interest balances, federal or private student loans, auto loan, US mortgage, French crédit immobilier with borrower insurance, crédit à la consommation or crédit renouvelable), and do you have the lenders' amortisation tables?
- Which savings and investment accounts do you hold or plan to open, and at which institutions (for example 401(k), IRA, HSA, brokerage; Livret A, LDDS, LEP, PEL, PEA, assurance-vie, PER)? This sets which importers are built first.
- Is the app for you alone, or should it model a partner or children? Joint thresholds, per-person French ceilings and children's accounts differ.
- Does your employer offer a retirement-plan match, and what is the formula?
- How many months of essential expenses do you want as an emergency fund, and at what interest rate do you consider a debt worth paying off before investing?
- Are you willing to let the app request prices for your specific tickers from an outside quote service (which reveals what you hold, though not how much), or should prices come only from statements and manual entry?
- Do you want item-level detail from photographed receipts in the spending drill-down, or is category and merchant level enough?
- Will anyone else ever use or receive this app? If so, the wording and the advice boundary need to be stricter.

## Findings

### 1. Envelope budgeting has a precise, portable ruleset (as implemented in Actual Budget 26.12.0, released 2026-12-01), and sinking funds, pay-yourself-first and month-ahead are fill rules on top of it, not separate budget engines.

**Confidence:** high

Read in Actual's docs. You can only budget money already received ("To Budget"). Unspent category money rolls into the same category next month. Overspending is by default taken out of next month's To Budget and the category reset to zero, with optional per-category rollover of overspending. Income can be held for next month. A separate Tracking mode budgets expected income and expenses with no automatic rollover; the Actual team recommends envelope. Fill rules ("budget templates", still marked experimental) cover: a fixed monthly amount, refill "up to" a cap, save X "by YYYY-MM" with automatic re-spreading and yearly repeat (sinking funds), percent of income, average of past months (26.12 adds average of previous weeks), and priorities so that prioritised rules never allocate more than is available. Two pitfalls: the rules live as text in category notes, and decimal commas ("123,45") are not supported, which is wrong for a French user. Design consequence: one envelope engine plus a structured, locale-safe rules table. 50/30/20 can be a needs/wants/savings tag on categories reported against after-tax income (that definition is from my prior knowledge, unchecked).

Sources:

- <https://actualbudget.org/docs/budgeting/>
- <https://actualbudget.org/docs/getting-started/envelope-budgeting>
- <https://actualbudget.org/docs/getting-started/tracking-budget>
- <https://actualbudget.org/docs/experimental/goal-templates>
- <https://actualbudget.org/docs/releases>

### 2. Cash-flow forecasting in the leading open-source app is driven entirely by a table of scheduled (recurring) transactions, and what-if comparison is limited to a few named forecast lines.

**Confidence:** high

Actual's Balance Forecast report (experimental) starts from the posted balance, expands each schedule into simulated occurrences up to the forecast end date, applies rules and both legs of transfers, and plots a daily or monthly running balance. Its docs warn: "The forecast is only as accurate as your schedules". Release 26.12.0 adds comparing up to four named forecast lines with separate filters, listing the largest scheduled inflows and outflows behind a forecast, and budgeting up to five years ahead. Two long-range reports ship: Crossover Point (projected expenses against portfolio income at a safe withdrawal rate, default 4%, with Hampel-filtered median, median or mean expense projection) and Monte Carlo (5,000 runs by default; random returns or historical US returns from 1928). Design consequence: make one schedules table (recurring income, bills, minimum debt payments, planned transfers) the single input for the bill calendar, the low-balance forecast and scenarios. A scenario is a named set of changes to schedules and parameters, and the screen compares at most about four lines.

Sources:

- <https://actualbudget.org/docs/experimental/balance-forecast-report>
- <https://actualbudget.org/docs/reports/>
- <https://actualbudget.org/docs/reports/monte-carlo-analysis>
- <https://actualbudget.org/docs/releases>

### 3. Actual Budget (26.12.0) does not model a two-currency household or investment holdings, so its budget rules can be copied but its ledger cannot be adopted as-is.

**Confidence:** medium

In the docs index and release notes I read, Actual's currency features are display-level: "Currency display in budget" (26.1.0), an "experimental currency support" flag, extra currency symbols, and an optional exchange-rate multiplier at import (24.1.0). I found no per-account currency, stored exchange rates or revaluation; this is absence of evidence, not a statement from Actual. Its accounts page says off-budget accounts "are meant to track stuff like investments and mortgages" and "simply track balances over time": no securities, lots or loan terms. That YNAB is also single-currency per budget is from my prior knowledge, unchecked. Design consequence: store every amount in its native currency with its date, keep a dated EUR/USD rate series, and treat reporting currency as a view. Because an envelope budget only allocates money that exists, a pooled USD+EUR envelope would change "To Budget" whenever the rate moves. One envelope pool per currency, with explicit FX transfers between them and consolidated reports at dated rates, avoids that.

Sources:

- <https://actualbudget.org/docs/accounts/>
- <https://actualbudget.org/docs/releases>
- <https://actualbudget.org/docs/reports/>

### 4. A workable debt data model is one debt record with typed sub-records and child rate tranches; US debts can be filled by an aggregator but French loans cannot (Plaid Liabilities and Investments cover the US and Canada only).

**Confidence:** high

Plaid's /liabilities/get schema, read today, is a practical field list. Credit cards carry an aprs[] array, each entry with apr_percentage, apr_type (balance_transfer_apr, cash_apr, penalty_apr, purchase_apr, special), balance_subject_to_apr and interest_charge_amount, plus last_statement_balance, last_statement_issue_date, minimum_payment_amount, next_payment_due_date and is_overdue. Mortgages carry interest_rate {percentage, type}, loan_term, maturity_date, origination_date, origination_principal_amount, escrow_balance, has_pmi, has_prepayment_penalty, next_monthly_payment, past_due_amount, ytd_interest_paid and ytd_principal_paid. Student loans add loan_status.type (repayment, deferment, in school and others), repayment_plan, outstanding_interest_amount, expected_payoff_date and pslf_status. Plaid states Liabilities "is supported in the US and Canada", and its account-subtype list has no French product types. Design consequence: French crédit immobilier and crédit à la consommation must be entered by hand or imported from the lender's amortisation table, with extra fields for borrower insurance and early-repayment indemnity (those French fields are from prior knowledge).

Sources:

- <https://plaid.com/docs/api/products/liabilities/>
- <https://plaid.com/docs/liabilities/>
- <https://plaid.com/docs/api/products/investments/>

### 5. A US credit-card payoff simulator must encode four regulatory mechanics: daily interest on average daily balance, grace-period loss, highest-APR-first allocation of anything above the minimum, and the difference between a 0% promotional rate and deferred interest.

**Confidence:** high

Read today on consumerfinance.gov.
- CFPB: many issuers charge interest daily on the average daily balance; the grace period applies only if the balance is paid in full, and if lost, interest runs on new purchases from the purchase date, for that month and the month after; cash advances usually accrue from day one.
- 12 CFR 1026.53(a): any amount above the required minimum must go "first to the balance with the highest annual percentage rate", then in descending order; the issuer chooses how the minimum itself is applied.
- 1026.53(b)(1): for deferred-interest balances, the excess must go to that balance first in the two billing cycles before expiry. The commentary separates deferred interest (accrued interest is owed if not paid in full by expiry) from a temporary 0% rate.
- 1026.55(b)(1): a temporary rate must last six months or longer.
- 1026.7(b)(12): statements must show a minimum-payment warning, a repayment estimate and a 36-month payment.
Design consequence: each tranche needs promo_type (zero_apr or deferred_interest), expires_on and post_promo_apr; a deferred-interest balance is a hard deadline that overrides avalanche ordering; the worked examples in the 1026.53 commentary can serve as test fixtures.

Sources:

- <https://www.consumerfinance.gov/rules-policy/regulations/1026/53/>
- <https://www.consumerfinance.gov/rules-policy/regulations/1026/55/>
- <https://www.consumerfinance.gov/rules-policy/regulations/1026/7/>
- <https://www.consumerfinance.gov/ask-cfpb/what-is-a-grace-period-for-a-credit-card-en-47/>
- <https://www.consumerfinance.gov/ask-cfpb/how-does-my-credit-card-company-calculate-the-amount-of-interest-i-owe-en-51/>

### 6. The CFPB frames payoff strategy as a choice between the highest-interest-rate method (cheapest) and the snowball method (fastest visible progress), chosen by motivation, so the planner should compute both and a hybrid side by side.

**Confidence:** medium

Read today (the page is flagged archived, last modified June 2026). The highest-interest-rate method "can save you money in the long run". With snowball "you'll see progress quickly" but "may end up paying more". The CFPB says to pick by whether you are motivated by saving the most or by seeing progress. From prior knowledge, unchecked: Gal and McShane (2012) and Kettle et al. (2016) found that closing accounts or concentrating payments on one account sustains motivation; Gathergood et al. (2019) found people tend to split payments in proportion to balances instead of by rate, which is where a tool adds value. Design consequence: for the same monthly budget, show total interest, debt-free date and date of first account closed for avalanche, snowball and a hybrid (snowball unless the rate gap exceeds a threshold the owner sets). Deadline-constrained balances (deferred interest, promo expiry) come first in every strategy. The app displays the cost difference; the owner picks.

Sources:

- <https://www.consumerfinance.gov/about-us/blog/how-reduce-your-debt/>
- Academic papers named in the detail were not read this session (prior knowledge only)

### 7. A US APR and a French TAEG are not the same quantity: the US closed-end APR is a nominal rate (periodic rate times periods per year), while the TAEG is an effective, compounded annual rate that includes mandatory costs.

**Confidence:** medium

Read today in Regulation Z Appendix J (b)(1): "The annual percentage rate shall be the nominal annual percentage rate determined by multiplying the unit-period rate by the number of unit-periods in a year." From prior knowledge, unchecked (EU consumer-credit and mortgage-credit directives; Code de la consommation): the TAEG is computed by the equivalence (actuarial) method and includes compulsory borrower insurance, file fees and guarantee costs. So 1% a month is 12.00% as a US APR and 12.68% as a TAEG. French mortgage interest is itself computed at the nominal rate divided by 12. Early-repayment indemnities are capped (about six months' interest or 3% of outstanding capital for mortgages; 1% or 0.5% of the amount repaid for consumer credit above a threshold). Design consequence: store nominal_rate, compounding, disclosed_cost_rate and rate_convention (US_APR or EU_TAEG) separately, convert everything to an effective annual rate before ranking debts across countries, and include insurance and prepayment indemnity in the French pay-early calculation.

Sources:

- <https://www.consumerfinance.gov/rules-policy/regulations/1026/j/>
- French and EU rules not read this session (prior knowledge); verify on legifrance.gouv.fr (Code de la consommation, TAEG and remboursement anticipé articles)

### 8. "Improve credit" needs two different panels: a US one built on score factors the CFPB names (on-time payment, utilisation under 30% and ideally under 10%, history length, few applications, report checks) and a French one built on debt-service ratio and payment incidents, since France has no comparable credit score.

**Confidence:** medium

Read today. CFPB: repayment history is "the number one factor"; "Many experts recommend using less than 30 percent of your total credit limit. Consumers with the highest credit scores often use less than 10 percent"; carrying a balance is not needed. CFPB defines debt-to-income as monthly debt payments divided by gross monthly income. AnnualCreditReport.com states reports from all three bureaus are free once every week and that checking does not affect scores. From prior knowledge, unchecked: France has no positive credit bureau or score; lenders look at the Banque de France incident files (FICP, FCC), recent overdrafts, and a debt-service ratio capped at about 35% of income, with a 25-year term limit for mortgages. Design consequence: the US panel computes per-card and total utilisation at statement date, on-time streak, account ages and an application log, and reminds the owner to pull reports by hand (the app never fetches them). The French panel shows the debt-service ratio against 35% and months without overdraft or incident.

Sources:

- <https://www.consumerfinance.gov/ask-cfpb/how-do-i-get-and-keep-a-good-credit-score-en-318/>
- <https://www.consumerfinance.gov/ask-cfpb/what-is-a-debt-to-income-ratio-en-1791/>
- <https://www.annualcreditreport.com/index.action>
- French lending rules not read this session (prior knowledge); verify on banque-france.fr

### 9. The CFPB gives no fixed emergency-fund size, so the target, the savings-rate formula and the investable-surplus formula must be explicit owner-set parameters, not built-in constants.

**Confidence:** medium

Read today: "The amount you need to have in an emergency savings fund depends on your situation"; the CFPB suggests sizing from past unexpected expenses, keeping the fund safe and accessible, and automating transfers ("pay yourself first"). The 3-to-6-months-of-expenses rule of thumb is from prior knowledge. The rest is my design reasoning, not a sourced fact. Emergency target = N months of categories flagged essential, per currency. Savings rate = (income minus spending) / income, with a visible choice of gross or net income and whether debt principal and employer match count. Investable surplus = income minus essentials, discretionary spending, minimum debt service, sinking-fund fills and emergency-fund top-up. For pay-down-versus-invest, show three numbers per debt: its effective after-tax annual rate, the after-tax risk-free rate in the same currency (a certain comparison), and an owner-entered expected-return range for risky assets (shown as a range). Any employer match ranks ahead of both.

Sources:

- <https://www.consumerfinance.gov/an-essential-guide-to-building-an-emergency-fund/>

### 10. US contribution limits for 2026 are known to me only from memory and the 2027 figures are unconfirmed, so limits must live in a dated, sourced parameter table; one new US account type (Trump Accounts, Section 530A) is confirmed live.

**Confidence:** low

From prior knowledge of the IRS notices published in 2025; irs.gov was not reachable. For 2026:
- 401(k)/403(b) employee deferral $24,500; catch-up at 50+ $8,000; ages 60-63 $11,250.
- IRA and Roth IRA $7,500 plus $1,100 catch-up; Roth phase-out $153,000-$168,000 single, $242,000-$252,000 joint.
- HSA $4,400 self-only, $8,750 family, plus $1,000 at 55+.
- Annual gift exclusion $19,000 (the practical 529 yardstick; 529 plans have no federal annual limit).
- I bonds $10,000 per person per year, electronic only.
I could not confirm any 2027 figure. Verified today: the CFPB's 2 December 2026 release describes Trump Accounts as a type of traditional IRA with special rules before age 18 and a one-time $1,000 Treasury contribution for US-citizen children born 2025-2028, and Plaid lists a 530a account subtype. Design consequence: a parameters table keyed by jurisdiction, account type and tax year, with value, source link and last-verified date; the screen shows that date and treats unverified rows as provisional.

Sources:

- <https://www.consumerfinance.gov/about-us/newsroom/cfpb-expands-financial-education-resources-to-support-families-use-of-trump-accounts/>
- <https://plaid.com/docs/api/products/investments/>
- IRS limits not read this session (prior knowledge); verify on irs.gov (annual cost-of-living notice for retirement plans; HSA revenue procedure)

### 11. French ceilings and regulated rates are from memory only, and the rates change on 1 February and 1 August, so each product needs a dated rate series and each account needs opening date, holder and contributions-to-date.

**Confidence:** low

From prior knowledge; service-public.fr and banque-france.fr were not reachable.
- Ceilings: Livret A €22,950; LDDS €12,000; LEP €10,000 (income-tested); PEL €61,200; PEA €150,000 of contributions; PEA-PME €225,000 combined with the PEA; assurance-vie and compte-titres uncapped.
- PER: contributions uncapped, deductible up to 10% of prior-year professional income within 8 times the social-security ceiling (PASS 2026 = €48,060).
- Rates: Livret A and LDDS 1.5% and LEP 2.5% from 1 February 2026; PEL opened from 1 January 2026 at 2.0%.
Unconfirmed: the rates set on 1 August 2026, anything announced for 1 February 2027, the 2027 PASS, and the 2026 change to social levies on investment income (I believe the flat tax rose from 30% to 31.4% for some products but not assurance-vie or PEL). Livret interest accrues by fortnight and is credited at year end. Design consequence: ceilings are per person, so the account record needs a holder; the opening date drives the PEA 5-year and assurance-vie 8-year tax clocks and the PEL rate generation.

Sources:

- Not read this session (prior knowledge); verify on service-public.fr (Livret A, LDDS, LEP, PEL, PEA, PER pages) and banque-france.fr (regulated savings rates)

### 12. An aggregator will not supply usable security identifiers or French holdings: Plaid returns ISIN and CUSIP as null by default, limits investment history to 24 months, and covers only the US and Canada, so the app needs its own security master and file importers.

**Confidence:** medium

Read today in Plaid's Investments reference. isin and cusip require "a verified CUSIP Global Services license" and are null by default (for existing customers since 12 March 2024). Holdings carry quantity, institution_price, institution_value, cost_basis and tax_lots. Securities carry ticker_symbol, market_identifier_code, type and close_price. Transactions have types buy, sell, cancel, cash, fee and transfer with about 45 subtypes; history is "up to 24 months"; coverage is the United States and Canada. Design consequence: a security table with an internal id and optional aliases (ISIN, CUSIP, ticker plus market code); importers for OFX investment statements and for French broker CSV (semicolon-separated, decimal comma, ISIN-keyed), which are first-class, not fallbacks; prices taken first from statements or the aggregator. From prior knowledge, unchecked: the ECB publishes one daily euro reference-rate file (about 16:00 CET) with history, so fetching it reveals no personal data, whereas per-ticker quote requests reveal the list of holdings to the provider, and free quote services' limits and terms change often. Compute both time-weighted return and XIRR, in native and reporting currency.

Sources:

- <https://plaid.com/docs/api/products/investments/>
- <https://plaid.com/docs/investments/>
- ECB reference rates not fetched this session (prior knowledge): https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml

### 13. The cross-border obligations worth flagging are threshold- and account-based, so the app can compute the trigger numbers itself (maximum aggregate foreign balance, year-end values, list of foreign accounts) without attempting any tax calculation.

**Confidence:** low

All from prior knowledge; none of irs.gov, fincen.gov or impots.gouv.fr was reachable. These rules have been stable for years but were not re-checked.
- US persons: FBAR (FinCEN 114) when foreign accounts exceed $10,000 in aggregate at any time in the year. Form 8938 above $50,000 at year end or $75,000 at any time for a single US resident (double for joint filers; $200,000/$300,000 single when living abroad).
- French and other EU-domiciled funds and ETFs are generally PFICs (Form 8621), including when held inside a PEA or assurance-vie; neither wrapper is tax-advantaged for US purposes; tax-free Livret interest remains US-taxable.
- French tax residents: every account opened, held, used or closed abroad goes on form 3916 (3916-bis for digital assets), with a fine of about €1,500 per undeclared account.
Design consequence: per-account flags (US-reportable, FR-3916, possible PFIC from fund type and ISIN country prefix), an annual report of maximum and year-end balances in USD and EUR at stated rates, and a checklist with links. Which flags apply depends on the owner's citizenship and tax residence.

Sources:

- Not read this session (prior knowledge); verify on irs.gov (Form 8938 and Form 8621 instructions), fincen.gov (FBAR) and impots.gouv.fr (formulaire 3916)

### 14. A self-built app used only by its owner sits outside investment-adviser regulation in both countries, because there is no client and no compensation; the line would matter only if the app were shared with other people.

**Confidence:** low

From prior knowledge, unchecked. The US Investment Advisers Act defines an adviser as someone who, for compensation, is in the business of advising others. EU rules (MiFID II, applied in France through the Code monétaire et financier and the CIF status) define investment advice as a personal recommendation to a client about specific financial instruments. A tool whose only user is its author meets neither test. The real risk is the owner over-trusting the output, so wording should be chosen for accuracy. Verified example of sensible wording from Actual's Monte Carlo docs: "This report is a planning aid, not financial advice, and not a prediction." Suggested rules: phrase outputs as consequences of rules the owner set ("With your 6% threshold, extra payments go to card X first; this saves about $N in interest"); show assumptions and the date parameters were last verified; stay at account-type level and never name a security to buy or sell; label projections as scenarios; mark tax items "check with a professional".

Sources:

- <https://actualbudget.org/docs/reports/monte-carlo-analysis>
- Statutes not read this session (prior knowledge); verify on sec.gov (Advisers Act section 202(a)(11)) and amf-france.org (conseil en investissement, CIF)

### 15. The report set that Actual Budget ships is the best evidence I could verify for what users ask for: cash flow, net worth, spending analysis, calendar, summary cards and bar/line/area/donut custom reports are standard, while Sankey arrived only in May 2026 and remains experimental with stated limits.

**Confidence:** medium

Read today. Built in: Cash Flow, Net Worth (trend or stacked by account), Spending Analysis, Summary card, Calendar card (daily income and expenses), Custom Reports (table, bar, line, area, donut; split by category, group, payee, account or month), Crossover Point and Monte Carlo. Experimental: Budget Analysis (budgeted, spent, overspending adjustment and running balance), Balance Forecast, and Sankey (added in 26.5.0 with Spent and Budgeted views). The Sankey docs warn it "cannot directly represent negative numbers", folds small nodes into "Other", and is limited on small screens. I could not search for research on which charts personal-finance users actually use, and I know of no rigorous study of that. From prior knowledge: graphical-perception research (Cleveland and McGill, 1984) finds position and length (bars, lines) are read more accurately than angle or area (pies, treemaps, Sankey widths). Design consequence: bars and lines for anything compared or tracked over time; Sankey and treemap for periodic review and drill-down; calendar heatmap for daily patterns.

Sources:

- <https://actualbudget.org/docs/reports/>
- <https://actualbudget.org/docs/reports/custom-reports>
- <https://actualbudget.org/docs/experimental/sankey-report>
- <https://actualbudget.org/docs/experimental/budget-analysis-report>
- <https://actualbudget.org/docs/releases>
