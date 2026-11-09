# Task: denial-of-service limits (threat model rows B6 and E4)

`+` done, `-` not done or partly done (with a note).

## Preparation

[+] Branch security/dos-limits from main
[+] Read threat-model rows B6 and E4, the gateway TLS listener, NatsTransport::serve, worker photo.rs

## Implementation

[ ] B6 gateway: maximum connection age in TlsConnection/TlsLimits (max_connection_seconds)
[ ] B6 gateway: request timeout layer on the terminal and the bank routers, config keys, startup validation
[ ] B6 gateway: plain bank listener bounded (request timeout, connection cap if feasible)
[ ] E4 NATS serve: bounded concurrent handlers (semaphore), saturation warning, in-memory transport parity, config wiring
[ ] E4 worker: bounded photo queue (max_waiting_photos) and wait timeout (photo_queue_timeout_ms), fail closed

## Tests

[ ] Gateway: trickling client closed at max age; 408 on both routers; config validation
[ ] Messaging: limit 2 with blocking handlers, nothing lost
[ ] Worker: queue full, wait timeout, normal flow

## Documentation

[ ] threat-model B6, E4 and 7.x status text; secure-deployment.md; overview.md

## Verification and completion

[ ] cargo xtask fmt, clippy, nextest (gateway, biometric-worker, facepay-messaging, facepay-e2e), cargo xtask gate --quick
[ ] Checklist marked, final commit, target directory removed
