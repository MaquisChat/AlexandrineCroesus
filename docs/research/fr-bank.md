# Connecting French bank accounts

Research date: 2026-12-10. See `README.md` in this folder for how to read confidence marks.

## Summary

For French accounts, the only option I found that an individual can actually sign up for today is Enable Banking's free "restricted" production mode; every other route is closed, business-only, or needs a licence.

- **GoCardless Bank Account Data (ex-Nordigen):** closed to new accounts since July 2025, and its product pages are gone from gocardless.com.
- **Enable Banking:** its Terms (last updated 9 Jan 2026) allow free production use on your own linked accounts "for the personal use of private individuals". Its public list has 132 French institutions, covering every bank named in the brief.
- **Plaid:** lists 97 French institutions, but EU/UK use is "Custom plans" only and the free Trial is US/Canada only.
- **Powens, Bridge, Tink, TrueLayer, Salt Edge:** free sandboxes, production behind a sales contract or business verification; no personal-use tier found.
- **Direct bank PSD2 APIs:** reserved for licensed providers holding eIDAS certificates.

PSD2 rules that shape the design: the owner authenticates at the bank itself, consent lasts at most 180 days and then needs a full re-authentication, deep history is only available right after authorising, and data is balances plus transaction lines with no item-level detail.

How this was checked: WebFetch failed with DNS errors on every host, so I read the allowed hosts with curl through the session proxy (actualbudget.org, enablebanking.com, plaid.com, gocardless.com). developer.gocardless.com redirects to docs.gocardless.com, which is blocked, so GoCardless's developer docs were not read; those figures come from Actual Budget's docs and search snippets. Temporary downloads went to the scratchpad and were deleted; the project was not touched.

## Recommendation

Build the French side on Enable Banking's free restricted production mode, behind a provider-neutral connector interface, with manual file import as a permanent fallback.

Why this for this owner: it is the only route found that is open to new sign-ups, free, explicitly permitted for a private individual's own accounts, and covers all the named French banks. The bank password is entered only at the bank, and the app stores everything locally. The cost is that transaction data transits Enable Banking's servers (it states it does not store it) and that Enable Banking knows the owner's email and which accounts are linked.

Do not plan on GoCardless unless the owner already holds a pre-July-2025 account, and even then treat it as legacy. Do not plan on Plaid, Powens, Bridge, Tink, TrueLayer or Salt Edge for France.

What I would build:
- **Connector interface:** link, list accounts, fetch balances, fetch transactions, consent expiry. Enable Banking is the first implementation; a file importer is the second. The free mode can be changed or withdrawn at any time and the number of linked accounts can be capped, so nothing else in the app should depend on Enable Banking's data shapes.
- **Keys:** generate the RSA key on the Mac with OpenSSL and upload only the certificate. Keep the private key in the Keychain or the encrypted store, never in the repository or a cloud container. Mint short-lived RS256 JWTs per sync.
- **Build environment:** agents in the Linux container work against a separate sandbox application with its own throwaway key, mock banks, and recorded fixtures. Real linking is done only by the owner on the Mac.
- **Linking flow:** the owner first whitelists each account in the Control Panel, then the app runs the authorisation in the default browser. Verify early whether an https://localhost callback is accepted; if not, have the owner paste the returned URL.
- **Consent tracking:** store valid_until per bank, warn about two weeks ahead, handle early expiry, and re-match accounts by identification_hash after each re-authorisation (at most every 180 days per bank).
- **Sync policy:** backfill the longest available history immediately after every linking or re-authorisation. Then run at most a few unattended syncs a day, plus a user-triggered sync that sends the PSU headers.
- **Data handling:** store the raw provider payloads encrypted so they can be re-parsed later. Dedup on entry_reference with a fallback fingerprint, let pending transactions be replaced by booked ones, and treat deferred-debit card accounts so the monthly settlement is not double-counted.
- **Out of scope for the connector:** savings, loans, investments and item-level detail. Plan manual entry or file import for those, and receipts for item detail.

Bank export file formats and the open-source woob scraper were not researched in depth and should not be assumed.

## Questions only the owner can answer

- Which French banks and account types do you hold? For Crédit Agricole, Caisse d'Epargne and Banque Populaire, which regional bank? Do you need savings (Livret A/LDDS), assurance-vie, PEA or loans tracked, which the bank connection will probably not provide?
- Are any French accounts business/professional, joint, or held by someone else (for example a spouse)? Enable Banking's free terms cover only personal accounts belonging to the person who registers.
- Do you already have a GoCardless Bank Account Data (Nordigen) account created before July 2025?
- Are you comfortable with a Finnish licensed intermediary (Enable Banking) relaying your French transactions and knowing your email, your IP address during syncs, and which accounts are linked, under terms that can change or end at any time?
- Is re-authenticating each French bank on your phone about every 180 days acceptable, and how many years of past French transactions do you need on day one?
- Are your French cards deferred-debit (débit différé), and do you hold an American Express France card?
- Are you resident in the US or in France? Plaid's plan eligibility depends on where the customer is based.

## Findings

### 1. GoCardless Bank Account Data (formerly Nordigen) cannot be used for a new build: it stopped accepting new accounts in July 2025 and its product pages have been removed.

**Confidence:** high

Actual Budget's GoCardless page (read directly) says: "From July 2025 onwards, GoCardless has stopped accepting new Bank Account Data accounts... if you are an existing user, your account should continue to work." Its provider list labels GoCardless "European Banks, not accepting new accounts". On 2026-12-10, gocardless.com/bank-account-data redirected to the generic /open-banking page and the /pricing and /personal-finance sub-pages returned 404. Mollie completed its acquisition of GoCardless on 1 Sep 2026 (GoCardless blog, read directly). I found no official end date for existing accounts. Not read directly (docs.gocardless.com is blocked): the old free tier was 50 bank connections a month and about 4 fetches per day per account (Actual docs); default agreement 90 days of access and 90 days of history, up to 24 months of history, with a 180-day EEA access option (search snippets only). French coverage on GoCardless was not verified.

Sources:

- <https://actualbudget.org/docs/advanced/bank-sync/gocardless/>
- <https://actualbudget.org/docs/advanced/bank-sync/>
- <https://gocardless.com/bank-account-data>
- <https://gocardless.com/blog/mollie-and-gocardless-combine>
- <https://dev.to/johnfrandsen/gocardless-bank-account-data-alternatives-what-to-use-when-signups-are-disabled-326d>
- <https://docs.firefly-iii.org/how-to/data-importer/import/gocardless/>

### 2. Enable Banking offers a free production mode that its Terms explicitly permit for a private individual's own accounts.

**Confidence:** high

Terms of Service, last updated 9 Jan 2026 (text read from the site's script bundle): "Use of the API in the Production Environment is limited to Linked Accounts and is available solely for evaluation purposes or for the personal use of private individuals. The number of Linked Accounts per Application may be limited." and "Use of the Control Panel and the API under these Terms is free of charge." Excluded: business accounts, any commercial use, and accounts that do not belong to the Control Panel user who linked them. No numeric limit on linked accounts is published. Risks stated in the same Terms: "Enable Banking may modify or discontinue any functionality at any time", service is "AS IS", and liability is capped at EUR 100. The docs describe this restricted mode as enabling "individual non-commercial use"; full unrestricted access needs a contract and company KYB with volume-based pricing and a monthly minimum.

Sources:

- <https://enablebanking.com/terms/>
- <https://enablebanking.com/docs/api/linked-accounts/>
- <https://enablebanking.com/docs/faq/>
- <https://enablebanking.com/docs/api/control-panel/>
- <https://docs.firefly-iii.org/tutorials/data-importer/eb/>

### 3. Enable Banking's public bank list for France has 132 institutions and includes every bank named in the brief.

**Confidence:** high

Fetched from enablebanking.com/api/aspsps?country=FR on 2026-12-10. Present for personal accounts: BNP Paribas, Hello Bank, Société Générale, 39 Crédit Agricole regional banks (listed separately, so the owner must pick their own caisse), La Banque Postale, Boursorama Banque (BoursoBank), Crédit Mutuel, Crédit Mutuel de Bretagne and du Sud-Ouest, CIC, LCL, 15 Caisse d'Epargne regions, 12 Banque Populaire regions, Fortuneo, Monabanq, AXA Banque, Revolut, N26, Wise, bunq, Trade Republic, PayPal and American Express. Many are flagged beta, including BNP Paribas, Société Générale (personal), all Crédit Agricole and Caisse d'Epargne entries, La Banque Postale and Fortuneo. Not beta: Boursorama, Crédit Mutuel, CIC, LCL, Banque Populaire, Hello Bank, Revolut, N26, American Express. Enable Banking's FAQ says beta only means the integration has not yet seen enough traffic. Real-world reliability per bank was not tested.

Sources:

- <https://enablebanking.com/api/aspsps?country=FR>
- <https://enablebanking.com/open-banking-apis/FR>
- <https://enablebanking.com/docs/faq/>

### 4. Enable Banking authenticates the app with a JWT signed by an RSA private key that can be generated and kept entirely on the owner's Mac; sandbox and production are separate applications.

**Confidence:** high

API reference: generate an RSA key (docs example: openssl genrsa 4096) and a self-signed certificate, upload the certificate in the Control Panel, and receive an application ID (UUID). Alternatively the browser generates the key and downloads it as <app-id>.pem, "not transmitted". Every API call carries a JWT with header alg RS256 ("only RS256 is supported") and kid = application ID, body iss "enablebanking.com", aud "api.enablebanking.com", iat and exp, with a maximum lifetime of 86400 seconds. Control Panel sign-in is by one-time email link. Sandbox applications are activated automatically and cannot be moved to production. Production registration asks for an app description, a data-protection email, and privacy-policy and terms URLs; the FAQ says these are "not checked" for restricted activation. Design consequence: build agents in a cloud container can work against a sandbox app with its own key and mock banks, while the production key never leaves the Mac.

Sources:

- <https://enablebanking.com/docs/api/reference/>
- <https://enablebanking.com/docs/api/control-panel/>
- <https://enablebanking.com/docs/faq/>
- <https://enablebanking.com/docs/api/quick-start/>

### 5. Each account must be authorised twice with Enable Banking, and the app needs a whitelisted redirect URL that is reportedly required to be https.

**Confidence:** medium

Step 1: in the Control Panel, "Activate by linking accounts" whitelists the account. Step 2: the app runs the API flow itself, because "This process won't handle authorization on behalf of the app. Access needs to be authorized through API". The API flow is POST /auth (bank name, country, valid_until, redirect_url, state), then the browser goes to the bank, then returns to the redirect URL with ?code=, then POST /sessions. Accounts not whitelisted first are stripped, giving an empty list. Redirect URLs must be pre-registered (error REDIRECT_URI_NOT_ALLOWED). Actual Budget's docs say Enable Banking "only sends you back to addresses that start with https://" and rejects the desktop app's app:// scheme. I did not find the https-only rule in Enable Banking's own docs, and whether https://localhost is accepted is untested. A local Mac app therefore needs either an https loopback listener or a flow where the owner pastes the returned URL.

Sources:

- <https://enablebanking.com/docs/api/linked-accounts/>
- <https://enablebanking.com/docs/api/reference/>
- <https://enablebanking.com/docs/faq/>
- <https://actualbudget.org/docs/advanced/bank-sync/enable-banking>

### 6. Consent lasts at most 180 days for nearly all French banks, and renewal is a full new bank authentication that changes the account IDs.

**Confidence:** high

131 of the 132 French entries return maximum_consent_validity = 15552000 seconds (180 days); Trade Republic returns 90 days. Enable Banking FAQ: the app sets valid_until in POST /auth, and "There is no separate consent 'refresh' process"; the app starts a new authorisation when the session ends. Sessions can end early (bank allows one session per user, yearly KYC prompts, certificate changes), signalled by an EXPIRED_SESSION error. After re-authorisation the session ID and account IDs are different; accounts are matched across sessions by the stable identification_hash (or IBAN / masked card number). Plaid's docs agree: "in Europe... consent typically expires after 180 days". Actual Budget's own integration says access "lasts for 90 days at most", which looks like its own setting. The move from 90 to 180 days comes from Delegated Regulation (EU) 2022/2360, applied from 25 July 2023; that citation is from my prior knowledge plus search snippets, not from reading the regulation.

Sources:

- <https://enablebanking.com/docs/faq/>
- <https://enablebanking.com/api/aspsps?country=FR>
- <https://plaid.com/docs/link/oauth/>
- <https://actualbudget.org/docs/advanced/bank-sync/enable-banking>
- <https://eur-lex.europa.eu/eli/reg_del/2018/389/2023-07-25/eng>

### 7. Deep transaction history is typically only available for about an hour after the owner authorises; afterwards many banks serve only the last 90 days.

**Confidence:** high

Enable Banking FAQ: "full history is typically available only for a short period of time after the initial authorisation... generally around one hour. Once this time has elapsed, many ASPSPs restrict access to transaction data to just the past 90 days." It also says "Most ASPSPs provide access to at least one year of transactions", some two to three years or more. The transactions endpoint has strategy=longest for the first fetch and strategy=default for later syncs; pages are followed with continuation_key until it is null, and an empty page with a key still means more may follow. Design consequence: backfill everything immediately after each linking or re-authorisation, then sync incrementally with an overlap window. History depth for specific French banks is only visible in the logged-in Control Panel (Data Insights), so I could not check it.

Sources:

- <https://enablebanking.com/docs/faq/>
- <https://enablebanking.com/docs/api/reference/>

### 8. Unattended background syncs are limited by many banks to about 4 per day; syncs triggered by the user are exempt if the app sends the user's IP address and user agent.

**Confidence:** high

Enable Banking FAQ: "many ASPSPs have the limit of 4 times a day for data fetches when PSU (i.e. the end-user) is not online". Presence of the owner is signalled by PSU headers (Psu-Ip-Address, Psu-User-Agent and others); either all headers a bank requires are sent or none, otherwise the API returns 422 PSU_HEADER_NOT_PROVIDED. On 429 ASPSP_RATE_LIMIT_EXCEEDED the FAQ recommends waiting 6 hours. Actual Budget's docs confirm the device IP is passed on to the bank. Design consequence: scheduled syncs at most a few times a day without headers; a "sync now" button with headers. Sending the owner's IP to Enable Banking and the bank is inherent to this.

Sources:

- <https://enablebanking.com/docs/faq/>
- <https://actualbudget.org/docs/advanced/bank-sync/enable-banking>

### 9. The data available is account details, balances and transaction lines; there is no item-level detail, no historic balance lookup, and no categorisation.

**Confidence:** high

Transaction fields in the Enable Banking reference: amount and currency, credit/debit indicator, status (booked or pending), booking, value and transaction dates, creditor and debtor name and account, remittance text, bank transaction code, optional merchant category code, optional original amount and exchange rate for foreign card purchases, optional balance after transaction, and entry_reference. entry_reference is the dedup key but some banks omit it or duplicate it, and pending transactions often lack it, so the app needs a fallback fingerprint. Balances come in several types (most commonly closing booked, interim available, expected). FAQ: no categorisation service, and no balance for a past date.

Sources:

- <https://enablebanking.com/docs/api/reference/>
- <https://enablebanking.com/docs/faq/>

### 10. PSD2 access generally covers payment accounts only, and French deferred-debit cards appear as separate card accounts tied to the current account.

**Confidence:** medium

Mastercard's open-banking help pages and Tink's explainer say loan, savings and securities accounts are generally not payment accounts and so are not exposed, with variation by country and bank. For a French user that likely means Livret A/LDDS, assurance-vie, PEA and loans will not come through Enable Banking and need manual entry or file import; I did not confirm this per French bank. BPCE's API documentation (search snippets) says providers can retrieve "deferred debit cards linked to current accounts" with their outstandings. Enable Banking models a CARD account type. Design consequence: card accounts must be handled so that card purchases and the monthly settlement debit on the current account are not double-counted.

Sources:

- <https://www.mastercard.com/gb/en/business/open-finance/help-articles/loans-and-supported-account-types.html>
- <https://tink.com/blog/open-banking/psd2-and-payment-accounts/>
- <https://apistore.groupebpce.com/api/account-information-services>
- <https://enablebanking.com/docs/api/reference/>

### 11. With Enable Banking the owner's bank password is entered at the bank, not in the app; transaction data passes through Enable Banking, which says it does not store it.

**Confidence:** high

131 of 132 French entries use the REDIRECT approach, meaning strong customer authentication happens on the bank's own site or app. Enable Banking Oy (Finland) is the licensed account-information provider (its Terms cite its entry in the EBA register) and holds the bank-side tokens. FAQ: "Enable Banking does not store, cache, or process data for any purpose other than delivering it to the application authorised by the user." It does keep the owner's email, the application record, and request logs and statistics that include bank, session ID, account ID and account hash. The owner can review and revoke consents at enablebanking.com/data-sharing-consents. The local app would store: application ID, the RSA private key, session IDs with valid_until, account IDs with identification_hash, and the downloaded balances and transactions. I did not read Enable Banking's privacy notice or end-user terms.

Sources:

- <https://enablebanking.com/docs/faq/>
- <https://enablebanking.com/terms/>
- <https://enablebanking.com/docs/api/control-panel/>
- <https://enablebanking.com/api/aspsps?country=FR>

### 12. Plaid covers French banks but is not realistically available to an individual for them: EU/UK use is restricted to sales-negotiated Custom plans.

**Confidence:** high

Plaid's billing docs: "If your business is based in the EU or UK, or serves end users there, only Custom plans are available." and "Free Trial plans are available to new Plaid teams (US/Canada only) created on or after April 15, 2026" (10 production Items). The Link API docs add that in Production "only the countries you have requested access for are shown". Plaid's official European coverage CSV (generated 24 Nov 2026) lists 97 French institutions, all with data access, including BNP Paribas, Hello bank!, Société Générale, Crédit Agricole (39), La Banque Postale, BoursoBank, Crédit Mutuel, CIC, LCL, Caisse d'Epargne (15), Banque Populaire (11), Revolut, N26, Wise and American Express. That an individual cannot obtain a Custom plan is my inference from these terms, not a statement by Plaid. With Plaid, the data would pass through Plaid's servers.

Sources:

- <https://plaid.com/docs/account/billing/>
- <https://plaid.com/docs/api/link/>
- <https://plaid.com/docs/institutions/europe/>
- <https://plaid.com/documents/eu_institution_coverage.csv>
- <https://plaid.com/docs/link/oauth/>

### 13. Powens (ex-Budget Insight) and Bridge are business-to-business: both have a free sandbox, but production needs a sales contract, and I found no offer for individuals.

**Confidence:** low

Search results only; I could not read their sites. Powens advertises a free self-service sandbox; a third-party GitHub project reports the console says "contact sales" for production and lists as unresolved whether personal use of the sandbox with real accounts is allowed. Another project warns sandbox connectors break more often because paying customers are prioritised. Bridge's docs say sandbox apps are "exclusively for testing" with a user limit, pricing is by quote, and its onboarding mentions a signed contract and company KYB. From my prior knowledge, unconfirmed here: both are French-licensed aggregators that also reach savings and investment accounts through credential-based connectors, in which case they would hold the bank login.

Sources:

- <https://www.powens.com/platform/>
- <https://docs.powens.com/documentation/integration-guides/quick-start>
- <https://github.com/francoisgn/ios-app_wealth-suite_backend/issues/21>
- <https://github.com/Mincka/PowUI>
- <https://docs.bridgeapi.io/reference/get-started>
- <https://www.openbankingtracker.com/bridgeapi-io>

### 14. Tink, TrueLayer and Salt Edge are also sandbox-only without a business relationship; none showed a personal or own-account production mode.

**Confidence:** low

Search snippets only. Tink: developers test with demo data in Console, then "contact us to get verified for production access"; a competitor's comparison calls it enterprise-gated. TrueLayer: its docs describe verifying "your business" before going live (seen in payments-oriented pages; data-only rules not confirmed, and French coverage not checked). Salt Edge: its partner docs say registered partners start in pending status with access only to fake and sandbox providers, and the programme is aimed at companies without their own PSD2 licence. I found no explicit statement from any of the three that individuals are refused.

Sources:

- <https://tink.com/open-banking-developer-console/>
- <https://blog.finexer.com/open-banking-sandbox/>
- <https://docs.truelayer.com/docs/set-up-your-truelayer-account-for-plugins>
- <https://docs.saltedge.com/partners/v1/>
- <https://docs.saltedge.com/v6/api_reference>

### 15. French banks' own PSD2 APIs are reserved for licensed payment service providers holding eIDAS certificates; an individual cannot connect directly.

**Confidence:** medium

BNP Paribas's PSD2 API page (search snippet) says the APIs are for authorised payment service providers equipped with an eIDAS certificate, and that access is reserved to providers licensed by a national authority in an EU member state. BPCE's API store (Banque Populaire, Caisse d'Epargne) describes mutual authentication by exchanging eIDAS QWAC certificates, with the provider's national authorisation number carried in the certificate. French banks implement the STET PSD2 standard. I found no French retail bank offering individuals a personal API; that is an absence of evidence from a limited search, not a confirmed negative. Rule change horizon: the EU Payment Services Regulation had its Parliament second-reading plenary vote indicatively scheduled for 14 Dec 2026 and would apply 21 months after entry into force, so current PSD2 rules hold until roughly late 2028 or later (search snippets).

Sources:

- <https://group.bnpparibas/les-api-dsp2>
- <https://group.bnpparibas/en/psd2-apis>
- <https://apistore.groupebpce.com/api/account-information-services>
- <https://stet.eu/en/psd2>
- <https://thepaypers.com/regulations/news/eu-parliament-committee-backs-psd3-and-psr-ahead-of-plenary-vote>
