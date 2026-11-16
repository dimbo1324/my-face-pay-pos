# Task: payment seam for ISO 8583, slices 1 and 2 (audit item Г-05)

Owner instruction 2026-11-16: do Г-05 first. Branch feat/payment-seam-trace from
test/payment-safety-net (the tests of Г-13 are the safety net, so that branch must merge first).
No merge into main and no push until the owner asks. `+` done, `-` not done or partly done.

## Slice 1: the seam types

[+] Stan (six digits, never zero), Trace, Resolution, ReversalOrder, ReversalVerdict; SaleOrder carries an optional Trace
[+] PaymentProcessor gains reverse, resolution, ready with safe defaults (Unknown, StatusQuery, true); a test pins the defaults
[+] Existing implementations unchanged in behaviour; the Г-13 tests still pass

## Slice 2: trace persistence

[+] Migration 20261116120000: nullable stan and transmitted_at (both or neither), sequence payment_stan_seq cycling 1..999999, payments_guard makes the trace immutable, USAGE on the sequence for facepay_payments; the down migration restores the previous guard
[+] TraceAllocator (store crate) with in-memory and PostgreSQL implementations; Stan and Trace moved to facepay-store
[+] The engine draws the trace before the row is written and stores it in the same INSERT; no allocator or a failing sequence means unavailable and nothing is stored or sent; a status-settled processor draws nothing
[+] Verified on a real PostgreSQL: trace stored and read back, immutable and never half written, sequence counts from 1 and wraps, migration reverts and applies again with data, the restricted payments role draws numbers and cannot change the trace, no other role can draw
[+] 206 tests in the affected packages pass (Docker running); clippy --workspace --all-targets --all-features is clean; payments.md documents the seam

## Not in this task (stays open, see general.md Г-05)

[-] Reversal states (reversal_pending, reversed), trigger, proto, terminal mapping, reversal queue: the engine does not call reverse yet, so Resolution::Reversal is declared but unused
[-] Response-code table, payer abstraction, acceptor table, ISO 8583 codec, transport and mock host
[-] A retry of a stored sale burns one trace number (the draw is before the key lookup); harmless at a million numbers, noted
[-] The full cargo xtask gate was not re-run on this branch
[-] Anything that needs the customer's specification

## Completion

[+] Checklist filled; final report in Russian

# Merged together with (each was its own branch, now in main)

Г-02 (84b4979): the Android app trusts the gateway CA; tested over TLS with MockWebServer. Not exercised on a device.
Г-36 (dc57d41): xtask sets the JVM socket workaround for Gradle on Windows.
Г-13 (6a7644d): 46 tests pinning the money rules of the payment path.
Г-38 (7ba722a): the meeting of 2026-11-13 recorded in open-questions.md and ROADMAP.md.
Г-05 slices 1 and 2 (b386587, 2ee6c4d): the seam types and the trace stored before sending.

[-] Each of those branches carried its own checklist; they were merged one after another and only the last one survived the conflicts, so this section is the record of the rest. Their detailed notes are in the commit messages.
