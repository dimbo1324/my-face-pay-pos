# Task: S1 — contracts (proto, terminal OpenAPI, PostgreSQL schema, Qdrant collection)

## Preparation

+ Orientation: ROADMAP S1, open-questions (crop to the server is allowed, owner 2026-11-06)

## Implementation

+ Protobuf: common types (decision, model reference, quality), biometrics (extract), identity (identify, enroll, revoke, delete), audit event
+ NATS subjects and JetStream streams as typed constants in facepay-proto, with tests
+ OpenAPI 3.1 of the terminal API (identify, enroll, health, error format), mTLS and anti-replay headers
+ PostgreSQL migrations (tenants, terminals, users, templates, audit events), reversible
+ Qdrant collection schema and naming per model version
+ docs/architecture/contracts.md, overview, invariants, ROADMAP status, open questions

## Verification

+ buf lint, buf breaking against main, cargo build and tests
+ OpenAPI validated by a spec validator
+ Migrations applied, reverted and re-applied on a clean PostgreSQL in Docker
+ Qdrant collection created from the schema in Docker
+ cargo xtask gate green

- Android client not migrated to the new contract: it cannot produce a real crop yet, so it moves in S5-S6 (named in contracts.md)
- Qdrant payload indexes were created but not read back (asynchronous); verify in S3 with real points

## Completion

+ Commit on feat/s1-contracts; merge into main only on the owner's go-ahead
