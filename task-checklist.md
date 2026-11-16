# Task: payment seam for ISO 8583, slices 1 and 2 (audit item Г-05)

Owner instruction 2026-11-16: do Г-05 first. Branch feat/payment-seam-trace from
test/payment-safety-net (the tests of Г-13 are the safety net, so that branch must merge first).
No merge into main and no push until the owner asks. `+` done, `-` not done or partly done.

## Slice 1: the seam types

[+] Stan (six digits, never zero), Trace, Resolution, ReversalOrder, ReversalVerdict; SaleOrder carries an optional Trace
[+] PaymentProcessor gains reverse, resolution, ready with safe defaults (Unknown, StatusQuery, true); a test pins the defaults
[+] Existing implementations unchanged in behaviour: 167 adapter and gateway tests pass, clippy --all-features is clean

## Slice 2: trace persistence

[ ] Migration: nullable stan and transmitted_at on payments, a cycling STAN sequence; up and down
[ ] TraceAllocator trait with in-memory and PostgreSQL implementations
[ ] The engine writes the trace in the same INSERT as pending, before the processor is asked

## Not in this task (stays open, see general.md Г-05)

[-] Reversal states (reversal_pending, reversed), trigger, proto, terminal mapping, reversal queue
[-] Response-code table, payer abstraction, acceptor table, ISO 8583 codec, transport and mock host
[-] Anything that needs the customer's specification

## Completion

[ ] Checklist filled; final report in Russian
