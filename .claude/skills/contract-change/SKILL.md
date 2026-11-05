---
name: contract-change
description: Use whenever a Protobuf message, a REST endpoint, a NATS subject, a database schema or a log/report format changes — keeps producers, consumers and docs consistent.
---

# Changing a Contract

Contracts: `proto/**/*.proto` (NATS payloads), the gateway's OpenAPI (terminal API), NATS
subject names, sqlx migrations, the JSON-lines log format, Qdrant collection schemas.

1. Name the contract and every producer and consumer (Kotlin app, each service).
2. Prefer additive changes: new optional fields, new endpoints, new subjects. Never
   reuse a field number or rename a field in place.
3. Breaking change → new version (`facepay.<domain>.v2`, `/api/v2/...`, a new Qdrant
   collection) and an owner decision recorded in `docs/__arch__/open-questions.md`.
4. Edit the contract, then:
   - `buf format -w proto && buf lint proto`;
   - `buf breaking proto --against '.git#branch=main,subdir=proto'` — a reported break
     must be intentional and versioned;
   - regenerate types (cargo build) and update every consumer in the same task;
   - database: a new migration only — never edit an applied one.
5. Add or update tests on both sides of the contract.
6. Name the change, and whether it is breaking, in the final report.
