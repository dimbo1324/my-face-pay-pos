# Task: complete `.env.example` for the base compose stack

The CI step "Validate docker-compose.yml" failed because `.env.example` lacked the
biometric-worker variables that docker-compose.yml requires. The owner edited the file
(assistants may not read it) and asked for the commit and push on 2026-11-09.
`+` done, `-` not done (with a note).

[+] Branch chore/env-example-worker-vars from main
[+] Commit the owner's `.env.example` edit (seven worker variables; the file was not opened by the assistant)
[+] cargo xtask gate: all stages PASS on 2026-11-09T14:45:30Z
[+] Merge into main and push
[-] Compose configuration on GitHub green: waits for the run, checked by the owner
