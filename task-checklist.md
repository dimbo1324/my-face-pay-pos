# Task: blockers from the general audit — Г-02, Г-36, Г-13, Г-05, Г-38, Г-01

Owner instruction 2026-11-16: proceed with the next items of
docs/__arch__/audit/output/general.md. One branch per item from main, no merge into main and
no push until the owner asks. `+` done, `-` not done or partly done (with a note).

## Г-02: the app trusts the gateway CA (branch fix/android-gateway-trust, 84b4979)

[+] A configured CA is the only server trust anchor; blank means the system store; a bundle with no certificate stops the configuration
[+] Gradle: -PgatewayCaFile, debug defaults to out/pki/ca.crt when it exists
[+] Tests: MockWebServer over TLS (reached with the CA, refused without it, refused for another CA), trust manager, config validation
[+] Android unit tests, lint and ktlint pass; pki.md and terminal-dev-certificate.md corrected
[-] Not done: not exercised on a device; a release build has no CA source other than the property; the checklist was committed before the commit but after the code was written

## Г-36: xtask sets the JVM workaround itself (branch fix/xtask-jvm-loopback)

[+] On Windows Gradle gets -Djdk.net.unixdomain.tmpdir=<home>\.android\tmp in JAVA_TOOL_OPTIONS unless the owner already set it; four unit tests
[+] Verified: cargo xtask fmt --check passes with JAVA_TOOL_OPTIONS unset (it failed before)
[+] A failing Gradle run now names the workaround; command reference and .ai/CHANGELOG.md updated, sync-agents in sync
[-] Not done: the pre-commit hook of this repository still runs ktlint through the same code path, so it benefits; Linux and macOS are untouched on purpose

## Г-13 and Г-05: payment seam (not started)

## Г-38 and Г-01 (not started)
