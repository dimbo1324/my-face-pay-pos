# Task: denial-of-service limits (threat model rows B6 and E4)

`+` done, `-` not done or partly done (with a note).

## Preparation

[+] Branch security/dos-limits from main
[+] Read threat-model rows B6 and E4, the gateway TLS listener, NatsTransport::serve, worker photo.rs

## Implementation

[+] B6 gateway: maximum connection age in TlsConnection/TlsLimits (max_connection_seconds)
[+] B6 gateway: request timeout layer on the terminal and the bank routers, config keys, startup validation
[+] B6 gateway: plain bank listener bounded (request timeout and a 256-connection cap through a semaphore, no new dependency; no idle timeout or age limit there, documented)
[+] E4 NATS serve: bounded concurrent handlers (semaphore, 256 per subject by default, builder with_max_concurrent_handlers, one warning per saturation episode). Not done: the in-memory transport has no serve loop (handlers run inline), and no service config key (services keep the default)
[+] E4 worker: bounded photo queue (max_waiting_photos) and wait timeout (photo_queue_timeout_ms), fail closed

## Tests

[+] Gateway: trickling client closed at max age; 408 on both routers; config validation
[+] Messaging: (unit test of the dispatch loop; the real NATS loop itself has no Docker test of the limit) limit 2 with blocking handlers, nothing lost
[+] Worker: queue full, wait timeout, normal flow

## Documentation

[+] threat-model B6, E4 and 7.x status text; secure-deployment.md; overview.md

## Verification and completion

[+] cargo xtask fmt (Rust, Protobuf, dprint pass; only the Kotlin step fails on the known Gradle loopback error), clippy --workspace -D warnings green, nextest gateway + biometric-worker + facepay-messaging + facepay-e2e 120 passed 1 skipped (--test-threads 2), gate --quick: agents, clippy, buf lint pass; formatting fails only in the Kotlin step
[+] Checklist marked, final commit, target directory removed
