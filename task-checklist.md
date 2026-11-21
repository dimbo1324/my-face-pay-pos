# Task: record the owner's confirmation of the `void_unknown` rule (D-40)

Owner instruction 2026-11-21: keep the stricter `void_unknown` rule from the sanitizing pass
(commit `2d73830`). Nothing in the code changes; the decision log is made true. `+` done, `-` not
done.

## Implementation

[+] Decision D-40 added to `docs/__arch__/open-questions.md`
[+] Item 5 of "Записано по ходу работы" marked as confirmed
[+] Customer question 20 no longer says an `approved` status returns `void_unknown` to `approved`

## Verification and completion

[+] `cargo xtask gate` green
[+] Fast-forward merge into `main`; branch deleted
