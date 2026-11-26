# Task: rename web/log-terminal to web/console, remove legacy archive, and create dev branches

Owner instruction 2026-11-26: review and remove legacy `docs/__arch__/proj/web-terminal/`,
rename `web/log-terminal/` to `web/console/` across code/configs/docs (without starting frontend
feature implementation), work directly on `main`, push to `origin/main`, verify `main` is the
sole up-to-date branch locally and remotely, then create and push `main_dev_1` and `main_dev_2`
from the latest commit of `main`.
`+` done, `-` not done / partially done.

## Execution

[+] Review `docs/__arch__/proj/ui-ux-prototypes-collection/` and legacy `docs/__arch__/proj/web-terminal/`
[+] Remove `docs/__arch__/proj/web-terminal/` after capturing full feature inventory
[+] Rename `web/log-terminal/` to `web/console/` (`@facepay/web-console`) and update all configs, rules, and docs
[+] Regenerate `AGENTS.md` (`cargo xtask sync-agents`), verify `pnpm --dir web/console run check` (PASS) and formatting
[+] Commit and push directly to `origin/main`, verify `main` is the sole up-to-date branch locally and remotely, and create/push `main_dev_1` and `main_dev_2`
