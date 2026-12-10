# Receipts and email invoices, on-device

Research date: 2026-12-10. See `README.md` in this folder for how to read confidence marks.

## Summary

Research was cut short, so read the confidence marks carefully. The shared web-search budget ran out after 8 searches, and WebFetch could not resolve any of the three allow-listed hosts I tried (actualbudget.org, plaid.com, developer.gocardless.com); those hosts have to be allowed in the session's network settings before they can be read. I did not look for mirrors.

What I could confirm:
- Apple documents Continuity Camera ("Import from iPhone") as a native AppKit menu feature, and Finder offers it on any folder.
- Apple Vision's RecognizeDocumentsRequest (macOS 26 and later) reads tables and lists in 26 languages and is Swift-only.
- Current package versions, read today (2026-12-10) from the PyPI, crates.io and npm registries.
- This Linux build container has no Swift, Tesseract or Ollama, so the Apple Vision path cannot be built or tested in it.

Everything about Gmail and iCloud IMAP rules, French TVA and receipt layout, Factur-X regulation, Amazon exports, bank-transaction matching and local-model accuracy comes from my prior knowledge (cutoff mid-2026) and is marked low.

The design I would build: every capture route drops a file into one local inbox folder; Apple Vision runs through a small Swift helper behind an OCR interface; receipts are parsed with deterministic rules plus arithmetic checks; email import is file-based by default, with no mailbox credentials.

## Recommendation

Build one local "receipt inbox" and make every capture route write a file into it, so the capture method stays swappable and almost everything is testable on Linux.

**Capture**
- **Default: a watched inbox folder plus drag-and-drop.** This gives Continuity Camera through Finder's own "Import from iPhone", and also takes AirDrop, USB imports and scanner output, with no native code and no network listener.
- **Second route: a QR-code capture page.** The Mac serves it only while an "Add from iPhone" dialog is open, with a single-use random token, a plain file input with the capture attribute, and one upload per photo. Check on the real iPhone that this works over plain http; offer a locally trusted certificate as an option.
- **Leave the in-app "Import from iPhone" menu item for later.** It needs Mac-only native code that the build container cannot compile.

**OCR and parsing**
- Put OCR behind an interface that returns lines with boxes.
- On the Mac, use a small Swift command-line helper that calls RecognizeDocumentsRequest (falling back to VNRecognizeTextRequest) with French and English and prints JSON.
- On Linux, test the parser from saved JSON fixtures, plus one smoke test with Tesseract or PP-OCR.
- Parse with deterministic, locale-aware rules: US pre-tax lines plus sales tax and tip; French TTC lines plus the TVA table.
- Accept a result only when the arithmetic reconciles; otherwise send it to a review screen.
- Keep a local language model optional and off by default. If used, give it OCR text only, over a loopback address, with a fixed JSON schema and model files pinned in advance.

**Email and invoices**
- Default to file import only (.eml, .mbox, PDF). Try embedded Factur-X XML first, then email markup, then the PDF text layer, then OCR.
- Offer an Apple Mail rule that saves receipts into the inbox folder as the convenience route.
- Make IMAP opt-in: an app password in the Keychain, read-only, limited to one folder.
- Import Amazon's order-history CSV for both sites.

**Matching**
- Score candidates on amount, date window, merchant and card last four; link automatically only when the match is unique.

This suits one person with two countries' receipts: nothing leaves the Mac, no credentials are held by default, and the agents can build and test everything except the Swift helper in the Linux container.

## Questions only the owner can answer

- Which app shell are you committed to: native Swift, Tauri or Electron? An in-app "Import from iPhone" menu item is simple in native Swift and needs extra Mac-only code in the other two.
- Which Mac model, how much memory, and which macOS version do you run, and is Apple Intelligence switched on? This decides whether RecognizeDocumentsRequest and Apple's on-device model are available and how large a local model is practical.
- Are the iPhone and Mac signed in to the same Apple Account, and do you accept Apple's Continuity features (which need that sign-in but, as far as I know, do not upload the photo) under your no-outside-service rule?
- Is an unencrypted transfer over your home Wi-Fi acceptable for receipt photos, or do you want encryption even if it means installing a certificate profile on the iPhone once?
- Do you need to capture receipts while away from the Mac (for example while travelling between the US and France), so that photos must queue on the phone until you are home?
- How much item-level detail do you want: every grocery line, or only merchant, total and tax for most receipts with full lines for selected ones? And do you need French TVA broken out at all, given an individual cannot reclaim it?
- Which mail providers hold your invoices (personal Gmail, iCloud, a French provider), do you use Apple Mail on the Mac, and would you ever give the app a mailbox-wide app password, or should email stay file-import only?
- Do you buy on both amazon.com and amazon.fr, and are you willing to request the data export by hand every month or quarter?
- How much manual review will you tolerate per receipt, and are you willing to give several GB of disk and memory to a local model to reduce it?
- Do you want the original photos and PDFs kept permanently (for warranties or tax records), or deleted once the data is extracted?

## Findings

### 1. Continuity Camera's "Import from iPhone" (Take Photo / Scan Documents) is a documented AppKit feature: a native Mac app gets it with one menu item and two responder methods.

**Confidence:** high

Apple's AppKit article "Supporting Continuity Camera in your Mac app" (seen through search summaries, not fetched) says the user starts it from a menu-bar or contextual menu item. The app adds a menu item whose identifier is NSMenuItem.importFromDeviceIdentifier, or lets AppKit add it to a contextual menu. AppKit then calls validRequestor(forSendType:returnType:) along the responder chain and delivers the image through readSelection(from:). SwiftUI has an ImportFromDevicesCommands type, but a 2024 blog post titled "SwiftUI Breaks Continuity Camera" exists; I saw only its title. Apple support threads in the results report "Device timed out" and "Device was disconnected" failures, and say both devices must be on the same Apple Account with Wi-Fi and Bluetooth on. Not confirmed today: my understanding that the photo travels device to device and is not stored in iCloud.

Sources:

- <https://developer.apple.com/documentation/appkit/supporting-continuity-camera-in-your-mac-app>
- <https://developer.apple.com/documentation/swiftui/importfromdevicescommands>
- <https://mjtsai.com/blog/2024/08/30/swiftui-breaks-continuity-camera/>
- <https://support.apple.com/102332>
- <https://discussions.apple.com/thread/256071953>

### 2. Finder already offers "Import from iPhone" on any folder, so an app that watches a "Receipts Inbox" folder gets Continuity Camera with no native code, whatever shell it is built with.

**Confidence:** medium

Apple's Mac Help page (search summary) says you can Control-click the desktop or a Finder folder and choose Import from iPhone, then Take Photo or Scan Documents. The rest is from prior knowledge and not re-verified. The file is saved into that folder; a scan arrives as a PDF and a photo as JPEG or HEIC, so the inbox must accept all three. AirDrop from the iPhone saves into ~/Downloads and the destination cannot be changed, so the app should also accept drag-and-drop. The Image Capture app, or Apple's ImageCaptureCore framework, can pull photos over USB with no cloud. An iOS Shortcut can run "Scan Document" and POST the file to a local URL on the Mac.

Sources:

- <https://support.apple.com/en-ie/guide/mac-help/insert-photos-documents-iphone-ipad-mchl9aebdc99/12/mac>
- <https://support.apple.com/102332>

### 3. I found no evidence that a file input inside a WKWebView app (Tauri 2.13) or Electron (45.7) offers Continuity Camera; expect to need a macOS-only native menu item if you want it inside the app.

**Confidence:** low

On macOS a web file input is handed to the host app through WKUIDelegate's runOpenPanelWithParameters method (WebKit bug tracker). Tauri's web-view layer, wry (0.58.2 today), has a UI delegate class for this, so the input opens an ordinary file panel. From prior knowledge, the standard open panel has no "Import from iPhone" entry, and Electron's documented menu roles do not include one; neither was confirmed today. The only Electron result was about the separate webcam mode: an Obsidian user saw the iPhone appear as a camera but deliver no frames until NSCameraUseContinuityCameraDeviceType was added to the Info.plist of the app and its helper apps. Adding the native menu item in Tauri would need a small Swift or objc2 shim that cannot be compiled or tested in the Linux container. A 20-line test on the real Mac should settle this before anything depends on it.

Sources:

- <https://bugs.webkit.org/show_bug.cgi?id=280537>
- <https://docs.rs/crate/wry/latest/source/src/wkwebview/mod.rs>
- <https://developer.apple.com/documentation/webkit/wkopenpanelparameters>
- <https://forum.obsidian.md/t/macos-continuity-camera-is-detected-by-getusermedia-but-delivers-zero-video-frames-in-obsidian/116834>
- <https://crates.io/api/v1/crates/wry>
- <https://registry.npmjs.org/electron>

### 4. A capture page served by the Mac and opened on the iPhone by QR code can use a plain file input with the capture attribute; live-camera APIs need HTTPS, but the file-input route should not.

**Confidence:** medium

web.dev's article on capturing images says Safari on iOS honours <input type="file" accept="image/*" capture="environment"> and opens the camera. That getUserMedia works only on HTTPS or localhost is standard browser behaviour, stated here from prior knowledge. No search result explicitly confirmed that the file input works over plain http on a LAN address, so test it on the actual iPhone first. An Apple forum thread reports that in iOS Safari, taking several photos into one multi-file input replaces the previous capture, so upload each photo as soon as it is taken. On certificates, from prior knowledge: a self-signed certificate gives a Safari warning to click through; a private certificate authority needs a one-time profile install and trust toggle on the iPhone; publicly trusted certificates for LAN addresses need an outside service. The browser's built-in crypto (crypto.subtle) is also unavailable on plain-http pages.

Sources:

- <https://web.dev/articles/media-capturing-images>
- <https://developer.apple.com/forums/thread/826732>
- <https://developer.apple.com/forums/thread/835720>

### 5. Apple Vision's RecognizeDocumentsRequest (macOS 26 and later) returns document structure (paragraphs, lists, tables with row and column cells, barcodes) and recognises text in 26 languages; it belongs to the Swift-only Vision API.

**Confidence:** medium

WWDC25 session 272 and Apple's Vision overview (search summaries) give the 26-language figure and describe tables built from cells that can span rows or columns, which suits receipt line items and tax tables. The older VNRecognizeTextRequest returns only text lines with boxes. The results did not list the 26 languages by name. From prior knowledge, French and English have been supported by VNRecognizeTextRequest for years; check supportedRecognitionLanguages at runtime. The apple-vision crate's README (read today) says it wraps the VN* Objective-C requests only and "the Swift-only Vision API is not covered", so RecognizeDocumentsRequest cannot be reached through Objective-C bindings such as objc2-vision. I recall the session also showing data detection on recognised text; whether it tags money amounts and dates is worth checking.

Sources:

- <https://developer.apple.com/videos/play/wwdc2025/272/>
- <https://developer.apple.com/documentation/vision/recognizedocumentsrequest>
- <https://developer.apple.com/documentation/vision/recognize-tables-within-a-document>
- <https://crates.io/api/v1/crates/apple-vision/0.18.0/readme>

### 6. As of macOS 27 (WWDC 2026), Apple's on-device Foundation Models framework can call Vision OCR and barcode reading as tools, which opens a route to structured receipt extraction without shipping model weights.

**Confidence:** medium

Apple's WWDC26 macOS guide (search summary) says Vision is integrated with Foundation Models so the on-device model can call OCR and barcode readers, all on the device. The tauri-plugin-device-ai-apis README (read today) says the on-device language model needs macOS 26 or later and Apple Intelligence, and that Linux is not supported. So this is Mac-only, depends on the owner having Apple Intelligence switched on, and cannot be exercised in the Linux container; it should be an optional backend, not the core. I could not find the API details or a marketing name for macOS 27, and I have no evidence about its accuracy on receipts.

Sources:

- <https://developer.apple.com/wwdc26/guides/macos/>
- <https://crates.io/api/v1/crates/tauri-plugin-device-ai-apis/0.4.0/readme>

### 7. None of the ways to call Apple Vision from Rust or Tauri can be built in this Linux container, so OCR has to sit behind an interface with recorded fixtures.

**Confidence:** high

Read from crates.io today: objc2-vision 0.3.2 (last published 2025-10-04) binds the Objective-C Vision API. swift-rs 1.0.9 (2026-10-10) links a static Swift package through build.rs, and its README says Tauri's minimum macOS version must be 10.15 or higher. apple-vision 0.18.0 needs "Xcode with the macOS SDK" and macOS 13 or later. rightkit-ocr 0.3.0 and tauri-plugin-device-ai-apis 0.4.0 also wrap Vision but have only a few hundred downloads. Tauri is at 2.13.0. I inspected the container: Ubuntu 24.04 on x86_64 with cargo, Node 22 and Python, and no Swift toolchain. A standalone Swift command-line helper that prints JSON is the option least tied to one toolchain; it can be rebuilt on the Mac by any tool, and parser tests on Linux can run from saved JSON output.

Sources:

- <https://crates.io/api/v1/crates/objc2-vision>
- <https://crates.io/api/v1/crates/swift-rs/1.0.9/readme>
- <https://crates.io/api/v1/crates/apple-vision/0.18.0/readme>
- <https://crates.io/api/v1/crates/rightkit-ocr/0.3.0/readme>
- <https://crates.io/api/v1/crates/tauri>

### 8. Cross-platform OCR engines that run on both the Mac and in Linux tests are current and maintained: PaddleOCR 3.8.0 (PP-OCRv6), RapidOCR 3.10.1 and tesseract.js 7.0.0.

**Confidence:** high

Read from PyPI and npm today. PaddleOCR 3.8.0 (2026-12-03): its README says PP-OCRv6 is one model for 50 languages ("Chinese, English, Japanese, and 46 Latin-script languages"), with a 34.5M-parameter medium tier and ONNX Runtime inference; French is not named but is a Latin-script language. Accuracy figures there are the vendor's own. rapidocr is at 3.10.1 (2026-12-08); from prior knowledge it runs these models on ONNX Runtime without PaddlePaddle. tesseract.js 7.0.0 is a WebAssembly build of Tesseract for browsers and Node 16 or later. From prior knowledge, it fetches language data from a CDN by default, so the English and French files must be bundled locally. pytesseract is 0.3.13, unchanged since 2024-08. The Tesseract binary is not installed in this container and I could not read its current version (from memory 5.5.x). From prior knowledge, Tesseract is weaker than Vision on crumpled thermal receipts.

Sources:

- <https://pypi.org/pypi/paddleocr/json>
- <https://pypi.org/pypi/rapidocr/json>
- <https://pypi.org/pypi/pytesseract/json>
- <https://registry.npmjs.org/tesseract.js>

### 9. Small local vision-language models for documents are readily available on Apple Silicon through MLX-VLM 0.8.4, but I could not verify their accuracy, speed or memory use on receipts.

**Confidence:** medium

Read from PyPI today: mlx-vlm 0.8.4 (2026-12-07, "macOS · Apple silicon", MIT) lists PaddleOCR-VL, DeepSeek-OCR-2, DOTS-OCR, GLM-OCR, Granite Docling V2 (500M and 2B), MiniCPM-V 4.6 and 4.7, Gemma 4 and Qwen3.5 2B/4B, and ships a local server. The PaddleOCR README describes PaddleOCR-VL-1.8 as a 0.9B-parameter model that outputs Markdown or JSON. Ollama's Python client is at 0.6.5; I could not check Ollama itself. From prior knowledge only: 4-bit models of 1 to 4 billion parameters need roughly 1 to 4 GB of memory and take seconds per receipt, and image-to-JSON models sometimes drop, merge or invent line items on long receipts. That is why I would feed OCR text, not the image, to a local model with a fixed JSON schema and then check the arithmetic. Model weights are a one-time download that sends no personal data.

Sources:

- <https://pypi.org/pypi/mlx-vlm/json>
- <https://pypi.org/pypi/paddleocr/json>
- <https://pypi.org/pypi/ollama/json>

### 10. US and French receipts need different parsing rules: US lines are pre-tax with sales tax added at the end, while French lines are tax-inclusive with a TVA summary table per rate (20%, 10%, 5.5%, 2.1%).

**Confidence:** low

All from prior knowledge; not verified today, though these rules have been stable for years. US receipts show pre-tax prices, a subtotal, sales tax that varies by state and locality (some items exempt, often marked with a letter), then the total; dates are month-first. Restaurants add a tip after printing, so the card charge exceeds the printed total. French receipts show TTC prices with decimal commas and day-first dates, tag each line with a retailer-specific code for its rate, and end with a table of rate, HT, TVA and TTC. Since 1 August 2023 French shops no longer print receipts automatically, so paper receipts are scarcer in France and emailed receipts and PDF invoices matter more there. Store each line's gross amount and tax rate, derive the net, and check that lines sum to the total and the tax table reconciles.

Sources:

- No source retrieved in this session (prior knowledge, cutoff mid-2026)

### 11. Matching a receipt to a bank transaction should score amount, date window, merchant similarity and card last-four digits, with explicit allowances for tips, foreign currency and split charges.

**Confidence:** low

From prior knowledge; I meant to check the Plaid, GoCardless and Actual Budget documentation, but those hosts were unreachable. The receipt date is the purchase date, and banks usually post a card payment some days later, so allow a window of several days. Bank descriptors are truncated and often differ from the shop name, so merchant matching must be fuzzy. Receipts usually print the card's last four digits, which identifies the account. Allow a posted amount above the printed total for US restaurant tips. For a US card used in France or the reverse, match on the original-currency amount if the bank feed provides it, otherwise allow a tolerance of a few percent. One order can produce several charges and refunds arrive separately. Link automatically only when exactly one candidate scores high; otherwise ask the owner.

Sources:

- No source retrieved in this session (prior knowledge, cutoff mid-2026)

### 12. Importing .eml, .mbox and PDF files by drag-and-drop can be built and tested entirely in the Linux container with current libraries, with no mailbox access.

**Confidence:** medium

Read from the registries today. mail-parser 1.0.4 (Rust, 2026-12-03): its README states conformance with RFC 5322 and MIME, 41 character sets, attachments and nested messages. postal-mime 4.2.1 and mailparser 3.15.4 are current for JavaScript. mbox readers exist on crates.io (mailbox-formats 0.1.3, io-mbox 0.2.0). For PDF text, pdfjs-dist 6.5.438 and pdf-extract 0.12.1 are current, and pdftotext (poppler 24.02) is already installed here. The rest is from prior knowledge and unverified. Dragging a message from Apple Mail to Finder creates a .eml; Mail's Export Mailbox and Google Takeout produce .mbox. Dragging straight from Mail into a web-view app may not deliver a file, so a watched folder is safer. A Mail rule can run an AppleScript that saves matching messages into the inbox folder without any credentials. Reading ~/Library/Mail directly needs Full Disk Access and relies on an undocumented format.

Sources:

- <https://crates.io/api/v1/crates/mail-parser/1.0.4/readme>
- <https://registry.npmjs.org/postal-mime>
- <https://registry.npmjs.org/mailparser>
- <https://registry.npmjs.org/pdfjs-dist>
- <https://crates.io/api/v1/crates/pdf-extract>
- <https://crates.io/api/v1/crates?q=mbox&per_page=6>

### 13. Reading a mailbox over IMAP is possible for Gmail and iCloud with app passwords, but Gmail OAuth for a self-built personal app carries real setup friction, so IMAP should be opt-in rather than the default.

**Confidence:** low

The Gmail and iCloud rules here are from prior knowledge and could not be re-verified today; Google changes them often, so check before building. Gmail: an app password requires 2-Step Verification, is unavailable under Advanced Protection, and grants full mailbox access. For OAuth, the IMAP scope (https://mail.google.com/) and gmail.readonly are "restricted" scopes. A public app needs Google verification; a personal-use app with under 100 users can stay unverified, but the owner must create their own Google Cloud project and OAuth client and click through an "unverified app" warning. If the project is left in Testing status, refresh tokens expire after 7 days. iCloud Mail: IMAP at imap.mail.me.com port 993 with an app-specific password, which requires two-factor authentication and is revoked when the Apple Account password changes; there is no OAuth for third-party apps. Client libraries are current (read today): imapflow 2.12.2 and async-imap 0.12.0.

Sources:

- <https://registry.npmjs.org/imapflow>
- <https://crates.io/api/v1/crates/async-imap>
- No source retrieved in this session for the Gmail and iCloud rules (prior knowledge, cutoff mid-2026)

### 14. French and EU PDF invoices that embed Factur-X or ZUGFeRD XML can be read exactly, with no OCR, using maintained open-source tooling; check for the embedded XML before anything else.

**Confidence:** medium

Read from PyPI today: factur-x 7.10 (2026-11-19) extracts the XML from a Factur-X or Order-X PDF (command facturx-pdfextractxml), validates it against the official schemas, and partly supports ZUGFeRD 1.0. Rust crates exist (en16931-formats 0.13.0, zugferd-rs 0.2.2, factur-x 0.3.1) but have small download counts. The rest is from prior knowledge and unverified. The attachment is named factur-x.xml (older files: zugferd-invoice.xml). The MINIMUM and BASIC WL profiles carry totals but no line items; BASIC, EN 16931 and EXTENDED carry lines with a VAT rate each. France's e-invoicing mandate (receiving from September 2026, issuing phased in to September 2027) covers business-to-business invoices, so expect embedded XML on some personal invoices, not most. schema.org Order or Invoice markup in HTML emails is optional and inconsistently present. Suggested order: embedded XML, then email markup, then the PDF text layer, then OCR.

Sources:

- <https://pypi.org/pypi/factur-x/json>
- <https://crates.io/api/v1/crates?q=zugferd&per_page=6>
- <https://crates.io/api/v1/crates?q=factur-x&per_page=6>

### 15. For Amazon purchases the item-level source is Amazon's "Request My Data" export (Retail.OrderHistory CSV) for both amazon.com and amazon.fr, not the confirmation emails.

**Confidence:** low

All from prior knowledge; not verified today, and Amazon changes this area. The downloadable order-history report was removed for consumer accounts in 2023. The replacement is a data request in the account's privacy pages (on amazon.fr, "Demander mes informations"), which delivers a ZIP after hours to days. It contains Retail.OrderHistory.1.csv with one row per item: order date, order ID, currency, unit price, unit price tax, shipping charge, total owed, ASIN, product name, quantity and payment instrument type. Card charges are made per shipment, so one order can equal several bank transactions, and gift-card balance can cover part of an order. Confirmation emails often omit item detail. amazon.fr also offers per-order PDF invoices for items sold by Amazon itself. The importer should group rows by order and ship date and match sums against charges.

Sources:

- No source retrieved in this session (prior knowledge, cutoff mid-2026)
