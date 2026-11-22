# Task: several workers share the requests instead of each answering every one

Owner instruction 2026-11-22, last step of the resource-aware work (D-47): the overload alert
advises adding a worker, but `NatsTransport::serve` subscribed with a plain subscription, so a
second instance of a service received every request too and computed it again. Served subjects
join a queue group, so NATS hands each request to one instance. Then all checks, merge into
`main`, push, every other branch deleted. `+` done, `-` not done.

## Implementation

[+] `serve` subscribes in a queue group named after the subject
[+] Test against a real NATS: two instances, each request handled exactly once, both take part; with the plain subscription put back it fails with 80 handler calls for 40 requests, so the fault was real
[+] The secure configuration's permissions accept the queue subscription: the four `secure_nats` tests pass under `nats.secure.conf`

## Verification and completion

[+] Documents: overview (scaling the worker), D-47
[+] `cargo xtask gate` green (2026-11-22T17:51:55Z UTC, ten stages, 671 Rust tests, 1 skipped as before); merge into `main`, push, branches deleted (right after this commit)
