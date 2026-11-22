# Task: Vlad's answers of 2026-11-21 and the SM3000 processing API v2

Owner instruction 2026-11-21: study Vlad's answers and the attached document thoroughly, put
the document into the project if it matters, take the answers into account in the project, then
delete the folder from the desktop once everything is recorded. `+` done, `-` not done.

## Preparation

[+] Read the answers (text and screenshot: the same text) and the whole PDF "SM3000 API v2", contract v6.2 of 2026-10-16, 185 pages (Cyrillic text extracted with pdfminer in a container)

## Recording

[+] The PDF in `docs/__arch__/reference/2026-11-21-sm3000-api-v2/` with a Russian README: what the API is, the operations that matter to us, the client link (`clientIdExt`), terminal registration, rules of the exchange
[+] Vlad's answers verbatim in the same folder (the screenshot only repeats the text and is not kept)
[+] Decision log: answers to questions 32-38 recorded, new open questions on the architecture he proposes (terminal to processing, keys in the terminal) with our analysis and recommendation; D-22 marked as under review, not changed
[+] Questions list for Vlad: status of every question and the agenda for the call he proposed
[+] Payments and overview documents, ROADMAP, project map: where the future ISO 8583 leg may live is open

## Verification and completion

[+] No code change needed for the MVP (the simulator stays, D-30); the code comments on D-22 stay true until the owner decides question 39
[+] `cargo xtask gate` green (2026-11-22T00:26:54Z UTC, all eight stages); merged into `main` locally
[+] The desktop folder deleted (by the owner, after everything was recorded)
