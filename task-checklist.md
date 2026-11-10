# Task: S11 waves 1 and 2 — operations foundation and audit integrity

Owner instruction 2026-11-09: implement waves 1 and 2 of stage S11 in
docs/__arch__/ROADMAP.md at once. Agents work on separate branches; the lead reviews and
merges into feat/s11-ops-and-audit. `+` done, `-` not done or partly done (with a note).

## Preparation

[+] Integration branch feat/s11-ops-and-audit from main
[+] Agent briefs with disjoint file ownership

## Wave 1 — operations foundation

[+] Metrics: Prometheus endpoint on every service, instrumentation (liveness refusals, mTLS failures, stuck payments, outbox size, latencies, B6/E4 limit hits), Grafana dashboards and alert rules
[+] Backups: encrypted PostgreSQL and Qdrant backups, verified restore, erasures re-applied after a restore

## Wave 2 — audit integrity

[+] Bank-channel audit through the acknowledged publish and the outbox; audit dedup by event_id (proto, column, ON CONFLICT DO NOTHING)
[+] Tamper evidence: hash chain over audit rows, verification command, export of chain segments to write-once storage
[+] Terminal admin API (register, block, revoke) with audit and operator identity; bank operator attribution in bank-channel audit events

## Review and completion

[+] Security review of the combined diff, fixes (one High and four Medium findings; M3 stored-row comparison and the M4 enrollment intent are not done, see threat-model 7.9)
[+] Docs: overview, threat model, contracts, secure deployment, ROADMAP S11 status
[+] cargo xtask gate: all stages PASS on 2026-11-10T02:32:37Z (313 Rust tests including the Docker ones)
[+] Merge into main and push (owner: merge into main and push, last commit is the current project, 2026-11-09)

## Not done or not verified

- Restore of a revoked terminal was never run against a real database (open-questions 31).
- Backups were verified on a real stack only before the review fixes; the S11 audit scheduling and write-once export mount are deployment work.
- Metrics alert thresholds are starting values; Alertmanager routing is not configured.
- `.ai/project/16-command-reference.md` is not updated (rules-evolution process).
