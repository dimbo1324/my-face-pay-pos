# Task: MVP scope in the documents and the assistant rules (MVP step 1)

Owner instruction 2026-11-20: the project goes into MVP mode — a working, fast, fully open-source
demo of payment by face and smile for the owner's investors and sponsors, on the owner's own
server. Record the MVP boundaries (now / later / frozen), the owner's decisions of 2026-11-20,
the model licence rule, the lighter MVP process and every place where ISO 8583 will replace the
simulator later. Documents and rules only; code changes are comments at the payment seams.
Branch docs/mvp-scope; merged into main and pushed on the owner's instruction (2026-11-20:
"everything current must be in main"). `+` done, `-` not done or partly.

## Preparation

[+] Orientation: git state, ROADMAP, overview, open questions, the general audit, the rule tooling
[+] Licence checks of YuNet, SFace and MiniFASNet against their primary sources (GitHub API and raw files; Hugging Face did not answer, so AuraFace stays unchecked)

## Decisions and plan (Russian internal documents)

[+] open-questions.md: decisions D-29…D-37 (audience, simulator, smile, licence rule, MiniFASNet, MVP steps, process, AGENTS.md budget, latency target) and question 32 to the customer about their payment imitation service
[+] ROADMAP.md: MVP section with steps M1–M7, their audit items, the stop criteria, what comes later and what is frozen; the stale "Статус line means done" sentence replaced; S9 and S10 rows renamed
[+] BLUEPRINT.md: MVP bounds, smile confirmation, payment-adapter row, ISO 8583 later, the licence rule, the latency target (owner agreed)
[+] General audit: a note that items outside the MVP list are frozen, with the items closed or started before 2026-11-20

## Assistant rules

[+] New project module 17-mvp-scope.md (inline in AGENTS.md)
[+] 11-commands.md moved to the extended tier (owner decision D-36) and its command list gained pki, backup, restore, audit-verify, audit-export; AGENTS.md is 30 398 of 30 720 bytes
[+] 10-project-map.md and 13-progress-tracking.md facts corrected (payment-adapter, MVP phase, ISO 8583, status line)
[+] 15-biometric-security.md: the licence rule for model weights
[+] CLAUDE.md imports the new module; stage planner and quality reviewer check the MVP scope; .ai/README.md lists it
[+] .ai/CHANGELOG.md entry; cargo xtask sync-agents, --check in sync
[-] Not done: open question 22 still says assistants may not change `.ai/` without the owner, which contradicts 08-rules-evolution (audit Г-39); frozen by D-34

## ISO 8583 notes

[+] payments.md and overview.md: the simulator is the MVP processor, ISO 8583 replaces it later, the JSON stand is a placeholder
[+] Comments at the code seams: PaymentProcessor trait, simulator, bank placeholder, ProcessorMode, docker-compose
[-] Not touched: `.env.example` (closed to assistants by the settings) and the proto contract (internal gateway–adapter contract, no ISO 8583 in it)

## Models

[+] models-storage/README.md: the rule, the 2026-11-20 checks, MiniFASNet cleared (anti-spoofing weights only, RetinaFace excluded), SFace training-data note
[-] MiniFASNet SHA-256 and ONNX conversion are not recorded yet: they belong to MVP step M2

## Verification and completion

[+] cargo xtask gate green at 2026-11-20T19:44:19Z: all eight stages, 413 Rust tests passed (1 skipped). The first run failed in clippy while building `aws-lc-sys` (cl.exe exit 2) because a pre-push gate was building in parallel; the rerun alone passed with no change to the code
[+] CodeQL reports of 2026-11-17 (sent by the owner) triaged: 24 Rust findings false (23 in tests, one SHA-256 of a random API key), 8 unpinned third-party Actions real and recorded for after the MVP in ROADMAP
[+] Checklist filled with `+` / `-`
[+] Merged into main by fast-forward, pushed, local branch deleted; the six remote Dependabot branches deleted on the owner's instruction (their pull requests close with them)
[+] Short report to the owner
