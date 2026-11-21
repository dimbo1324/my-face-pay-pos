# Task: add the customer's SM3000 ISO 8583 materials to the repository

Owner instruction 2026-11-21: study the protocol materials Vlad sent (a specification, three
traces, a Secure8583 walkthrough and a screenshot explaining them), delete the screenshot, move
the folder into the project with clear names and a README, commit, merge into `main`, push, and
report whether the materials change current development. `+` done, `-` not done.

## Study

[+] Specification, traces and walkthrough read; the walkthrough reproduced independently
[+] Impact on the MVP and on the ISO 8583 seam of `payment-adapter` assessed

## Implementation

[+] Screenshot deleted from the source folder
[+] Materials moved to `docs/__arch__/reference/` with descriptive names and a README
[+] Card data (PAN, track 2) redacted in the purchase trace before it reaches git
[+] New questions for the customer recorded in `docs/__arch__/open-questions.md`

## Verification and completion

[+] `cargo xtask gate` green
[+] Fast-forward merge into `main`, push, branch deleted
