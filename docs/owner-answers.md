# Owner's answers

Questions only the owner can answer. Each has a fallback, so the build never
waits on an answer. (It does wait on hands-on testing at the Mac in some
stages; see the design, section 16.)

**This repository is public as of 2026-12-10.** Until it is made private, give
these answers in the conversation with your coding tool and leave the Answer
column empty: naming the banks you use in public makes targeted scam messages
easier.

**Even in a private repository, write institution names only. Never account
numbers, card numbers, balances, passwords or tokens in this file.**

## Already answered

| Question | Answer |
|---|---|
| Countries | United States and France |
| Computer | Mac |
| Phone for receipts | iPhone |
| Purpose | See spending visually, strategise better, free up money to invest as capital |

## Needed before stage 2 (file import)

| # | Question | Why it matters | If unanswered | Answer |
|---|---|---|---|---|
| 1 | Which US banks, card issuers and brokerages do you use, and which download formats does each offer (CSV, OFX/QFX, QIF)? | Decides which file layouts are built first and whether the US connection covers them | Generic import with a mapping screen | |
| 2 | Which French banks, and which download formats does each offer? For Crédit Agricole, Caisse d'Epargne or Banque Populaire, which regional bank? | Same; French connections are listed per regional bank | Generic import with a mapping screen | |
| 3 | Are any French cards deferred-debit (*débit différé*)? | They need their own account so purchases are not counted twice | Assumed possible; handled when first seen | |

## Needed before stage 3 (the app)

| # | Question | Why it matters | If unanswered | Answer |
|---|---|---|---|---|
| 4 | Which Mac model, and which macOS version? | Decides which text-recognition method is available and confirms the app can run | Built for current macOS on Apple silicon | |
| 5 | Should reports open in USD or EUR? | The default view | USD | |
| 16 | When you use your recovery key, should the app also replace the vault's inner key (the data key), as "Rotate keys" does? | A recovery gives you a new passphrase and a new recovery key, but the inner key stays. Someone holding an old backup and your old passphrase could then also open copies made later, if they got hold of them. Replacing it closes that gap; the recovery takes a little longer and lists your older backups to delete (stage 1 security review, findings F1 and F35). The builder recommends replacing it | The inner key is kept; the app says so and points to "Rotate keys" | |
| 17 | May one sentence of the design (section 9.2) be corrected? It says changing the passphrase "does not protect copies made earlier"; it should also say that someone holding an older copy and the old passphrase can open copies made later too | The design is your approved text. The app's own warning already says the fuller thing (finding F3) | The sentence stays as it is; the review record notes the gap | |
| 18 | May another sentence of section 9.2 be corrected? It says every database encryption setting is "recorded in the header"; four settings that the database's file format fixes are checked every time the vault opens but are not recorded | Same; the check is as strong either way (finding F9) | The sentence stays as it is; the review record notes the difference | |

## Needed before stage 4 (bank connections)

| # | Question | Why it matters | If unanswered | Answer |
|---|---|---|---|---|
| 6 | Where do you live most of the year: the US or France? | Some services are open only to US residents; also affects how you can get US credit reports | Assumed US | |
| 7 | Are you comfortable with SimpleFIN Bridge for US accounts ($15 a year; its data provider holds your bank sign-in and keeps your transactions)? | It is the designer's pick but a privacy trade-off that is yours to make | Built, but you decide whether to switch it on | |
| 8 | Are you comfortable with Enable Banking for French accounts (free; a Finnish licensed company relays your transactions and knows which accounts are linked)? | Same | Built, but you decide whether to switch it on | |
| 9 | Are all the French accounts personal and in your own name? | The free mode covers only the registrant's own personal accounts | Assumed yes | |

## Needed before stage 6 (debts)

| # | Question | Why it matters | If unanswered | Answer |
|---|---|---|---|---|
| 10 | Which kinds of debt do you have (cards, student loan, car loan, mortgage, French loans)? No amounts here. | Decides which debt types get built and tested first | All types built generically | |

## Needed before stage 7 (receipts and invoices)

| # | Question | Why it matters | If unanswered | Answer |
|---|---|---|---|---|
| 11 | Which email service holds your invoices, and do you use Apple Mail on the Mac? | Decides whether a save-to-inbox rule is worth building | Drag-and-drop only | |
| 12 | How much item detail do you want: every line of every receipt, or full lines only for selected receipts? | Sets how much reviewing you will be asked to do | Every line, with a review screen when the sums do not add up | |

## Needed before stage 8 (credit)

| # | Question | Why it matters | If unanswered | Answer |
|---|---|---|---|---|
| 13 | Do you have credit files at the three US bureaus, and a US mailing address? | Decides whether reports arrive as downloads or by post | Download assumed | |
| 14 | Are you planning a loan in either country? Which, and roughly when? | Decides whether the French borrowing view or the US pre-application checks come first | US view first | |

## Needed before stage 9 (investments, optional)

| # | Question | Why it matters | If unanswered | Answer |
|---|---|---|---|---|
| 15 | Do you want the app to track investment holdings and their performance, or is "how much is free to invest" plus balances typed in by hand enough? | Stage 9 is large and optional | Not built | |
