# Task: MVP scope in the documents and the assistant rules (MVP step 1)

Owner instruction 2026-11-20: the project goes into MVP mode — a working, fast, fully open-source
demo of payment by face and smile for the owner's investors and sponsors, on the owner's own
server. Record the MVP boundaries (now / later / frozen), the owner's decisions of 2026-11-20,
the model licence rule, the lighter MVP process and every place where ISO 8583 will replace the
simulator later. Documents and rules only; code changes are comments at the payment seams.
Branch docs/mvp-scope; no merge or push until the owner asks. `+` done, `-` not done or partly.

## Preparation

[ ] Orientation: git state, ROADMAP, overview, open questions, the general audit, the rule tooling
[ ] Licence checks of YuNet, SFace and MiniFASNet against their primary sources

## Decisions and plan (Russian internal documents)

[ ] open-questions.md: owner decisions of 2026-11-20 (audience, simulator, smile, licence rule, MiniFASNet, process, frozen items) and the question to the customer about their payment imitation service
[ ] ROADMAP.md: MVP section with the seven steps, their audit items, the stop criteria, what comes later and what is frozen; the stale "Статус line means done" sentence fixed
[ ] BLUEPRINT.md: MVP bounds, smile confirmation, simulator now and ISO 8583 later, the licence rule, the latency target (owner agreed)
[ ] General audit: a note that items outside the MVP list are frozen

## Assistant rules

[ ] New project module 17-mvp-scope.md (MVP mode, boundaries, lighter process)
[ ] 11-commands.md moved to the extended tier (owner decision on the AGENTS.md budget) and its stale command list fixed
[ ] 10-project-map.md and 13-progress-tracking.md facts corrected (payment-adapter, processing, status line)
[ ] 15-biometric-security.md: the licence rule for model weights
[ ] CLAUDE.md imports the new module; stage planner and quality reviewer check the MVP scope
[ ] .ai/CHANGELOG.md entry; cargo xtask sync-agents

## ISO 8583 notes

[ ] payments.md and overview.md: the simulator is the MVP processor, ISO 8583 replaces it later
[ ] Comments at the code seams (processor trait, simulator, bank placeholder, processor mode, compose, env example)

## Models

[ ] models-storage/README.md: the rule, the 2026-11-20 checks, MiniFASNet cleared for use (anti-spoofing weights only)

## Verification and completion

[ ] cargo xtask gate green
[ ] Checklist filled with `+` / `-`
[ ] Short report to the owner
