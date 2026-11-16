# Task: blockers from the general audit — Г-02, Г-36, Г-13, Г-05, Г-38, Г-01

Owner instruction 2026-11-16: proceed with the next items of
docs/__arch__/audit/output/general.md. One branch per item from main, no merge into main and
no push until the owner asks. `+` done, `-` not done or partly done (with a note).

## Г-02: the app trusts the gateway CA (branch fix/android-gateway-trust)

[+] Checklist committed before the fix (the fix was written first, then verified, then committed as two commits)
[+] A configured CA is the only server trust anchor; blank means the system store; a bundle with no certificate stops the configuration
[+] Gradle: -PgatewayCaFile, debug defaults to out/pki/ca.crt when it exists
[+] Tests: MockWebServer over TLS (reached with the CA, refused without it, refused for another CA), trust manager, config validation
[+] Android unit tests, lint and ktlint pass
[+] pki.md and terminal-dev-certificate.md corrected
[-] Not done: pins and the CA are not yet exercised on a device; a release build has no CA source other than the property

## Г-36: xtask sets the JVM workaround itself (not started)

## Г-13 and Г-05: payment seam (not started)

## Г-38 and Г-01 (not started)
