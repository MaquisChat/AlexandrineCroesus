# Connecting US bank and card accounts

Research date: 2026-12-10. See `README.md` in this folder for how to read confidence marks.

## Summary

For one individual's US accounts there are two realistic aggregator routes in December 2026, SimpleFIN Bridge and Plaid's new free Trial plan; Teller's free tier is a weaker third, and nothing gives an individual direct bank API access.

- **SimpleFIN Bridge:** $15/year, read-only, one secret to store, about 90 days of history, refreshed daily. MX is the aggregator behind it and holds the bank credentials and data.
- **Plaid Trial plan:** free since April 2026 and aimed at hobby projects. It includes Transactions (up to 24 months), Liabilities and Investments, and reaches Chase and the other OAuth banks without the security questionnaire. It is capped at 10 Items for life.
- **Teller:** the free tier is the "development" environment, with 100 lifetime enrollments. Production requires business verification.
- **Everything else:** OFX Direct Connect is gone at the big institutions, Akoya/MX/Finicity appear to contract with businesses only, and the Section 1033 rule is enjoined and being rewritten.

None of these routes covers French banks, so the French accounts need a separate connector.

How I gathered this: WebFetch could not resolve any host in this session, so I read the allowed hosts (plaid.com, simplefin.org, beta-bridge.simplefin.org, teller.io, actualbudget.org, consumerfinance.gov) with read-only curl requests. I also queried SimpleFIN's public institution search and its published demo credentials. Other sites are cited from search-result summaries only. Nothing was signed up for and nothing personal was sent.

## Recommendation

Build the US side behind a small provider-neutral connector interface, with SimpleFIN Bridge as the default, Plaid's Trial plan as an optional second connector, and file import as the fallback. The interface should cover: list connections and accounts, fetch transactions since a date, report per-connection health and re-consent due dates, and revoke.

**1. SimpleFIN Bridge first.**
- It is the lowest-risk fit for one person: $15/year, no developer registration, and read-only by protocol.
- There is exactly one secret to protect, the Access URL.
- It is a four-endpoint open spec that any tool or agent can re-implement.
- It can be built and tested in a headless Linux container against the public demo token.
- It is what Actual Budget's self-hosters use for North America.
- Its limits are daily refresh, about 90 days of history, no account types or card liability details, and two intermediaries (SimpleFIN in transit, MX holding credentials and data).

**2. Plaid Trial second, enabled only where the owner wants more.**
- It adds credit-card liabilities (APR, statement balance, due date), investment holdings and transactions, and 24 months of history.
- At the big banks the password goes only to the bank, not the aggregator.
- Use Hosted Link with polling so nothing needs a public server.
- Hard-code safeguards for the lifetime 10-Item cap: always request 730 days, repair only through update mode, require an explicit confirmation and show a counter before creating an Item, and never let agents or tests use Production keys.
- Do not make it the only route: it is a "Trial", Plaid has changed its free tier three times in two years, and a paid upgrade brings company registration and a security questionnaire.

**3. File import (OFX/QFX/CSV) as a first-class feature.** It backfills history beyond what either service returns and covers any institution that breaks.

**4. Skip Teller and OFX Direct Connect.** Teller's free tier is a testing environment with no individual production path, undocumented rate limits, and Teller holds the password. OFX Direct Connect is dead at the major institutions.

**Cross-cutting design points.**
- Keep all connection secrets in the macOS Keychain or inside the encrypted database: the SimpleFIN Access URL, and for Plaid the client ID, secret, access tokens and sync cursors. Real tokens are created only on the Mac, never in the cloud build container.
- Sync at most a few times a day at a random minute, with a 5-day overlap window.
- De-duplicate on account and transaction ID, with a fallback on date, amount and description.
- Show provider errors and "re-consent due" states in the interface.
- Neither service covers French banks, so the same interface should anticipate a separate European connector with its own consent expiry.

## Questions only the owner can answer

- Which US institutions do you use (banks, card issuers, brokerages), and how many separate logins is that? Ten or fewer matters for Plaid's free Trial.
- Do you need credit-card details such as APR, statement balance and due date, or investment holdings and trades, or are balances and transactions enough?
- How far back should history go on first setup: about 90 days, 24 months, or everything via statement or file import?
- Is a once-a-day refresh enough, or do you want same-day or pending transactions?
- Are you comfortable with MX (through SimpleFIN) holding your bank credentials and transaction data, or do you prefer Plaid, where the big banks use bank-hosted login but Plaid stores the transactions? Is $15/year acceptable?
- Do you already have a Plaid developer account created before April 15, 2026? Such accounts appear not to qualify for the Trial plan.
- Are you resident in the United States? Plaid's Trial is for US and Canada teams, and Plaid restricts EU and UK-based customers to custom contracts.
- Do you have an Apple Card? SimpleFIN lists it as updated monthly only, and Apple's own API needs an organization developer account.

## Findings

### 1. Plaid has a free Trial plan that an individual can use for a hobby project, capped at 10 Production Items.

**Confidence:** high

Plaid's billing docs describe the Trial as "Best for exploring Plaid or building a hobby project. Free access, with a limit of 10 Production Items." It is open to new Plaid teams in the US and Canada created on or after April 15, 2026. The changelog (April 16, 2026) says it uses "a streamlined approval questionnaire that is more user-friendly for non-business users" and replaces Limited Production. The CLI docs say approval "usually takes under a minute". Products on the Trial: Transactions (with Refresh), Liabilities, Investments (with Refresh), Balance, Auth, Identity, Assets, Statements. I found no time limit in the docs, only the Item cap. A search summary of Plaid's help center says teams that already have Production or Limited Production access do not qualify, and that support tickets are for paid plans only; I did not read those pages. Plaid's free tier has changed three times in about two years (Development retired June 2024, then Limited Production, then Trial), so the terms may change again.

Sources:

- <https://plaid.com/docs/account/billing/>
- <https://plaid.com/docs/changelog/>
- <https://plaid.com/docs/resources/cli/>
- <https://plaid.com/pricing/>
- <https://support.plaid.com/hc/en-us/articles/39994173227159-What-is-the-Plaid-Trial-plan>

### 2. On the Trial plan, Plaid gives access to Chase and the other OAuth banks without the security questionnaire or company registration; those requirements start when you move to a paid plan.

**Confidence:** high

The OAuth guide says: "If you are on a Trial plan, you do not need to complete these requirements until you upgrade to a paid plan" (company profile, Master Services Agreement, security questionnaire). It also says: "Unless you are on a Trial plan, you must complete the Security Questionnaire before gaining access to Chase in Production." The changelog (May 2026) adds: "Trial plan customers can now get immediate access to all OAuth institutions." On Pay-as-you-go, Fidelity access must be requested manually and Schwab can take up to 5 business days. Plaid is not currently enforcing the Legal Entity Identifier requirement "as the CFPB is revising the section 1033 rule". The older Limited Production tier could not reach Chase, Bank of America or Wells Fargo, so advice written before April 2026 that individuals cannot get Chase through Plaid is out of date.

Sources:

- <https://plaid.com/docs/link/oauth/>
- <https://plaid.com/docs/changelog/>
- <https://plaid.com/docs/investments/>
- <https://plaid.com/docs/quickstart/glossary/>
- <https://plaid.com/docs/sandbox/>

### 3. The Plaid Trial's 10 Items are a lifetime allowance, and the transaction history depth is fixed when an Item is first linked.

**Confidence:** high

Billing docs: "Removing Items created on a Trial plan (using /item/remove) will not allow you to create more Items" and "All access tokens created in Production will count against your Trial plan Item limit." The CLI docs warn that re-linking an institution instead of using update mode "creates a new Item, which counts against a Trial plan's Item limit." Hitting the cap returns the error TRIAL_CONNECTION_LIMIT. For history, `transactions.days_requested` defaults to 90 and has a maximum of 730, and "Once Transactions has been added to an Item, this value cannot be updated." Design consequences:
- Always request 730 days on the first link.
- Repair broken connections with update mode, never by re-linking.
- Keep a hard guard and counter in the app before any Production link.
- Let build agents and tests touch only Sandbox, which is free and needs no browser.

Chase and PNC also invalidate an existing Item if a new one is created with a different set of accounts.

Sources:

- <https://plaid.com/docs/account/billing/>
- <https://plaid.com/docs/api/link/>
- <https://plaid.com/docs/resources/cli/>
- <https://plaid.com/docs/errors/rate-limit-exceeded/>
- <https://plaid.com/docs/link/oauth/>

### 4. Plaid's paid tier for individuals is Pay-as-you-go with no minimum, but unit prices are not public and the per-Item subscriptions bill until the Item is deleted.

**Confidence:** high

Plaid calls Pay-as-you-go "Best for individuals and solo developers" with no minimum spend or commitment. It includes Transactions, Liabilities and Investments. Prices are shown only inside the Dashboard's Production request flow ("To view pricing, apply for Production access"), so I could not confirm a per-Item figure. Transactions, Liabilities and Investments are monthly per-Item subscriptions that run "as long as a valid access_token exists". They are charged even when the Item is in an error state, are not pro-rated, and end only with /item/remove. A product added during the Trial starts billing on upgrade. Per a search summary of Plaid's help center, submitting a Production application is one-way, and the OAuth registration requirements then apply.

Sources:

- <https://plaid.com/docs/account/billing/>
- <https://plaid.com/pricing/>
- <https://support.plaid.com/hc/en-us/articles/39917307426967-How-do-I-upgrade-from-the-Trial-plan-to-a-paid-Production-plan>

### 5. A local Mac app can use Plaid without any public server, by using Hosted Link and polling; it must store the client ID, secret, and one non-expiring access token per Item.

**Confidence:** high

Hosted Link returns a Plaid-hosted URL to open in the browser. The result can be read by polling /link/token/get, where the public token stays available for six hours, so the webhook is optional. Plaid's own CLI does this: `plaid link` "opens Plaid Link in your browser" and saves the access token and Item ID locally. The CLI installs with Homebrew, has `--json` output, and `plaid agent setup` installs a skill for Claude Code or Cursor. Production redirect URIs must be HTTPS (localhost is allowed only in Sandbox), but desktop-web OAuth works through a pop-up with no redirect URI. Token facts from the glossary:
- An access token "does not expire" and is useless without the client ID and secret.
- A link token lasts 4 hours and a public token 30 minutes.
- Ongoing sync is cursor-based through /transactions/sync, so the cursor must be stored too.
- A compromised access token can be rotated with /item/access_token/invalidate.

Sources:

- <https://plaid.com/docs/link/hosted-link/>
- <https://plaid.com/docs/resources/cli/>
- <https://plaid.com/docs/quickstart/glossary/>
- <https://plaid.com/docs/transactions/>
- <https://plaid.com/docs/link/oauth/>

### 6. With Plaid, Plaid's servers hold the transaction data, and Plaid collects the bank password only at institutions that do not use OAuth.

**Confidence:** high

At OAuth institutions the user signs in on the bank's own site and Plaid receives a token; the OAuth guide lists Chase, Bank of America, Wells Fargo, Capital One, American Express, Citi, Schwab, Fidelity, U.S. Bank, PNC, TD, USAA and Navy Federal. For other institutions, Plaid's End User Privacy Policy says it collects "login data when required by the provider of your account, like your username and password", plus security answers and one-time passwords. On data, the Transactions docs say "Plaid retains every new transaction it sees" for as long as the Item is connected. The privacy policy says Plaid's systems are designed to delete personal data when the developer removes the connection, with listed exceptions, and that Plaid uses aggregated or de-identified data for its own purposes. The user can inspect and delete connections at my.plaid.com. The local app never sees bank credentials.

Sources:

- <https://plaid.com/legal/>
- <https://plaid.com/docs/transactions/>
- <https://plaid.com/docs/link/oauth/>

### 7. Plaid connections at the big US institutions need the user to re-consent about once a year, and data has institution-specific gaps.

**Confidence:** high

The OAuth guide lists consent refresh every 12 months at American Express, Bank of America (new API), Capital One, Charles Schwab, Citibank, Fidelity, Navy Federal, PNC and TD Bank; USAA is 18 months. At Chase the user picks 6 months, 1 year or "always", and "always" is offered only if the app is enabled for Auth. Expired consent puts the Item in ITEM_LOGIN_REQUIRED, fixed through update mode. /item/get returns `consent_expiration_time`, and a PENDING_DISCONNECT webhook fires a week ahead. Capital One returns no pending transactions and sometimes redacts descriptions. Bank of America finished an API migration on October 15, 2026. The app needs a visible "reconnect due" state per connection and a local check of the expiry date, since a local app will usually not receive webhooks.

Sources:

- <https://plaid.com/docs/link/oauth/>

### 8. SimpleFIN Bridge costs $1.50/month or $15/year, is sold directly to individuals, and gives the app a single read-only Access URL to store.

**Confidence:** high

The home page: "Connect up to 25 institutions and 25 apps for either: $1.50 + tax per month, or $15.00 + tax per year." There is no developer account or approval; the user subscribes, links banks on the Bridge website, and creates a Setup Token. The flow in the developer guide:
1. The Setup Token is a Base64-encoded claim URL.
2. The app POSTs to it once and receives an Access URL with HTTP Basic credentials embedded.
3. The app GETs `{ACCESS_URL}/accounts?version=2`.

The token can be claimed only once, and a 403 on claim may mean it was compromised. The user can disable an Access Token at any time. The protocol has no write operations. The spec requires storing the Access URL "at least as securely as the user's financial data". The app never sees bank credentials; re-authentication happens on the Bridge website. A public demo token and demo credentials exist, so the client can be built and tested in a headless container with no account.

Sources:

- <https://beta-bridge.simplefin.org/>
- <https://beta-bridge.simplefin.org/info/developers>
- <https://www.simplefin.org/protocol.html>
- <https://actualbudget.org/docs/advanced/bank-sync/simplefin>

### 9. Behind SimpleFIN Bridge, MX holds the bank credentials and keeps the account and transaction data; SimpleFIN says it stores neither.

**Confidence:** high

Privacy policy (effective 2026-10-27): credentials "are sent to a third-party service. We do not store or have access to this information", and "The App does not retain any banking data. Our provider, MX, retains banking data (such as accounts and transactions) indefinitely so that you can continue to request it. When you delete an account or connection, the associated data is automatically removed from MX within 2 weeks." The operator is One Part Rain, LLC, hosted on DigitalOcean; Stripe handles billing and Postmark email. Data passes through SimpleFIN's servers in transit. The security page says the user is notified when data is accessed from a new IP address, and staff need a user grant to view data. It discloses one incident: on May 28, 2026 an MX bug meant "up to 39 users may have seen data belonging to each other" for 4 hours (transactions, balances, names; no credentials).

Sources:

- <https://beta-bridge.simplefin.org/info/privacy>
- <https://beta-bridge.simplefin.org/info/security>
- <https://beta-bridge.simplefin.org/info/terms>

### 10. SimpleFIN Bridge is a once-a-day feed with about 90 days of history and no account-type or credit-card liability fields.

**Confidence:** high

Limits from the developer guide:
- "24 requests or fewer per day"; exceeding it leads to warnings and then "Access Tokens being disabled".
- Each request's date range is "limited to 90 days at a time", and "the number of days of history available varies for each institution".
- It recommends a 5-day overlap between fetch windows and a random minute for scheduled fetches.

Actual Budget's docs say it pulls at most 90 days and that data updates roughly once per 24 hours. Fields I saw in the public demo response:
- Transactions: id, posted, amount, description, payee, memo, transacted_at, mcc (the spec also defines pending and extra).
- Accounts: name, currency, balance, available-balance, balance-date, holdings (symbol, shares, market_value, cost_basis).

There is no account type, credit limit, APR, statement balance or due date, so the app must let the user classify accounts and cannot get card liability details this way. Protocol v2 (2026-03-19) made breaking changes (structured `errlist`, `connections`, `conn_id`). The Bridge's /info endpoint reported only "1.0" when I checked, so pass `version=2` explicitly. Older history has to come from file import.

Sources:

- <https://beta-bridge.simplefin.org/info/developers>
- <https://www.simplefin.org/protocol.html>
- <https://www.simplefin.org/CHANGELOG.html>
- <https://actualbudget.org/docs/advanced/bank-sync/simplefin>
- <https://beta-bridge.simplefin.org/simplefin/info>

### 11. SimpleFIN Bridge lists the large US banks, card issuers and brokerages, but covers only the US and Canada, and there are third-party reports of data-quality problems.

**Confidence:** medium

The public institution search returned Chase Bank, American Express, Capital One, Bank of America, Wells Fargo, Citibank, Discover (bank and card), U.S. Bank, Charles Schwab US, Fidelity Investments, Vanguard and "Apple Card (Updated Monthly)". The page states: "we only support the US/Canadian versions of internationally established institutions." A listing does not prove a connection is reliable. Reported problems, which I could not check against the Bridge's issue tracker: a third-party site (ownpurse.com) says Capital One transaction IDs were reissued in blocks in September 2026, causing duplicates in clients that key on ID, and that descriptions were truncated to 32 characters in April 2026. Other projects' issue threads show one bank needing re-authentication surfaces as a `con.auth` error while other accounts keep working. The app should de-duplicate with a fallback on date, amount and description, not on ID alone, and show per-connection errors. The reliability reports are low confidence; the listing is high.

Sources:

- <https://beta-bridge.simplefin.org/search-institutions>
- <https://ownpurse.com/landscape/simplefin/>
- <https://github.com/securo-finance/securo/pull/1269>

### 12. An individual can use Teller only in its free "development" environment, which is capped at 100 lifetime enrollments and requires a client certificate; Teller receives the bank password.

**Confidence:** high

Teller's site: "Teller is free for independent developers and teams prototyping ideas. Our developer tier includes 100 live connections." The development environment uses real bank data, and "Deleting an enrollment does not restore your enrollment count." Production requires business verification (company URL, beneficial owners, business documents), so there is no paid path for an individual. Production list price for Transactions is $0.30 per enrollment per month. All real-data calls need mutual TLS: Teller issues a certificate and private key, and "Access tokens are useless without a Teller client certificate." The app would store the certificate, private key, application ID and one access token per enrollment. Teller's privacy policy says it collects "your username and password", security answers and one-time passwords. Free-tier rate limits are "not publicly documented and cannot be adjusted". Teller polls each bank at least once per 24 hours. The docs show only accounts, balances, transactions and identity, so no investments or liabilities. It claims more than 7,000 institutions. I could not verify coverage of specific issuers such as American Express or Fidelity, and my understanding that it is US-only is from memory.

Sources:

- <https://teller.io/>
- <https://teller.io/docs/guides/environments>
- <https://teller.io/docs/api/authentication>
- <https://teller.io/docs/api>
- <https://teller.io/docs/api/webhooks>
- <https://teller.io/legal/user/privacy>
- <https://teller.io/docs/guides/connect>

### 13. Actual Budget's self-hosters use SimpleFIN Bridge for North American banks; Actual offers no Plaid or Teller integration, and its token storage is a pattern to avoid.

**Confidence:** high

Actual's bank-sync page lists exactly five providers: Akahu (New Zealand), Enable Banking (European banks), "GoCardless BankAccountData (European Banks, not accepting new accounts)", SimpleFIN Bridge (North American banks) and Pluggy.ai (Brazil). It warns: "The API secrets and keys for bank sync are stored on the server and are not covered by end-to-end encryption." For this app, bank-connection secrets belong in the macOS Keychain or inside the encrypted store, never in plain config files or the repository. Firefly III's importer also has SimpleFIN and Teller tutorials, per a search summary I did not read directly. SimpleFIN's ecosystem page lists "Synci", described as bank sync "for Europe and New Zealand via the SimpleFIN protocol", which I did not verify.

Sources:

- <https://actualbudget.org/docs/advanced/bank-sync/>
- <https://actualbudget.org/docs/advanced/bank-sync/simplefin>
- <https://www.simplefin.org/ecosystem.html>
- <https://docs.firefly-iii.org/tutorials/data-importer/teller/>

### 14. The CFPB Section 1033 open-banking rule is not in force and gives individuals no direct API access to their bank today.

**Confidence:** medium

The CFPB's own page shows the October 2024 final rule and, as its latest action, the August 22, 2025 Advance Notice of Proposed Rulemaking on reconsideration; the page was last modified in August 2025 and shows no new proposed or final rule. Search summaries of law-firm and tracker pages say a federal court in the Eastern District of Kentucky enjoined enforcement on October 29, 2025 pending reconsideration, that compliance dates are suspended, that a revised proposal went to the White House regulatory office (OIRA) in August 2026, and that a final rule is unlikely before 2027; whether banks may charge fees is one of the issues under reconsideration. Plaid's docs confirm "rule enforcement is not in effect". Even as written, the 2024 rule obliges banks to serve consumers and "authorized third parties" that certify to obligations; it does not create an API key for an individual's own software. That last point is my reading of the CFPB summary and prior knowledge, not a quoted statement.

Sources:

- <https://www.consumerfinance.gov/personal-financial-data-rights/>
- <https://www.consumerfinance.gov/rules-policy/rules-under-development/>
- <https://www.consumerfinance.gov/rules-policy/final-rules/required-rulemaking-on-personal-financial-data-rights/>
- <https://www.cozen.com/news-resources/publications/2026/section-1033-compliance-date-open-banking-rule-enjoined-and-under-reconsideration>
- <https://www.consumerfinancemonitor.com/2026/08/06/cfpb-sends-new-section-1033-open-banking-proposal-to-oira-for-review/>
- <https://plaid.com/docs/link/oauth/>

### 15. The remaining direct routes are effectively closed to an individual: OFX Direct Connect is gone at the major institutions, and Akoya, MX and Finicity appear to contract only with businesses.

**Confidence:** medium

All of this comes from search summaries, not pages I read.
- **OFX Direct Connect:** Bank of America shut OFX off on September 30, 2025. American Express ended Direct Connect, per Banktivity and Moneydance support. Chase, Schwab, Vanguard and USAA are reported as having dropped it. Intuit is reported to be retiring Direct Connect for Quicken and QuickBooks Desktop on October 30, 2026. I found nothing current on Fidelity; a December 2025 mailing-list post said its OFX was not working.
- **File downloads:** OFX/QFX/CSV files downloaded from bank websites still import, so file import is the universal fallback and the way to backfill history.
- **Akoya, MX, Finicity:** Akoya's production access needs a security screening and signed agreement. Reseller-hosted MX and Finicity terms license use for "internal business purposes". I found no self-serve individual path, and no big-bank developer portal offering individuals API access to their own accounts.
- **Apple FinanceKit (Apple Card):** requires an organization-level developer account and a managed entitlement.
- **Lunch Flow:** a newer paid bridge covering the US and Europe that turned up; its pricing and US aggregator are unverified.

Sources:

- <https://community.quicken.com/discussion/7966609/9-30-25-bank-of-america-ofx-discontinued>
- <https://www.banktivity.com/support/articles/tag/american-express/>
- <https://github.com/aqbanking/aqbanking/pull/22>
- <https://csvqbo.com/blog/banks-discontinuing-direct-connect-quickbooks>
- <https://groups.google.com/g/beancount/c/t2Xf9NFcCwM>
- <https://docs.akoya.com/discuss/66e4a00bc9e3a7005c8ddd2f>
- <https://www.quiltt.io/termsofservice/mx>
- <https://developer.apple.com/financekit>
- <https://lunchflow.featurebase.app/changelog>
