//! The command line of `cargo xtask`: the usage text and the dispatch to each command.

use crate::admin_docs;
use crate::agents;
use crate::android_logs;
use crate::audit_chain;
use crate::backup;
use crate::calibration;
use crate::ci_logs;
use crate::commit_message;
use crate::database;
use crate::demo_timing;
use crate::device_report;
use crate::dist;
use crate::doctor;
use crate::formatter;
use crate::gate;
use crate::hooks;
use crate::load_test;
use crate::log_level;
use crate::log_terminal;
use crate::pki;
use crate::stand;
use crate::web_console;
use crate::workspace::Workspace;
use std::process::ExitCode;

const USAGE: &str = "\
FacePay POS task runner

Usage: cargo xtask <command> [options]

Commands:
  gate [--quick]          Full quality gate; --quick skips tests, Android lint and cargo-deny
  fmt [--check]           Format (or verify) Rust, Kotlin, Protobuf, TOML, Markdown, YAML, JSON
  fmt --staged            Format only fully staged files and re-stage them (pre-commit hook)
  lint                    Clippy, buf lint, ktlint and Android lint
  test                    Rust tests (nextest, JUnit in out/) and Android unit tests
  deny                    cargo-deny: advisories, licenses, bans, sources
  sync-agents [--check]   Regenerate AGENTS.md and .codex/ from internal/ai/ and .claude/
  sync-admin-docs [--check]
                          Regenerate (or verify) docs/architecture/facepay-admin-cli.md from clap
  install-hooks           Point git at .githooks/ (format on commit, gate on push)
  commit-msg <file>       Validate a commit message (commit-msg hook)
  doctor                  Read-only diagnostics of the installed toolchain
  device-report [--serial id]  Collect the device passport (S2) through adb into out/reports/devices/
  db-migrate [--revert]  Apply (or revert the last) PostgreSQL migration from db/migrations
  audit-verify            Walk the audit hash chain; non-zero exit on the first broken link
  audit-export            Write new audit chain segments to FACEPAY_AUDIT_CHAIN__EXPORT_DIRECTORY
  audit-anchor            Sign and append the current audit chain head to FACEPAY_AUDIT_CHAIN__ANCHOR_DIRECTORY
  audit-verify-anchors    Verify all signed audit chain anchors against the live database
  android-logs            Copy the POS app's logs from the connected device into out/logs/android/
  calibration [--events <file>] [--marks <file>]
                          Threshold report from labelled stand sessions into out/reports/calibration-*
  demo-timing [--since <RFC3339>] [--device <name>]
                          M7 timing report from the copied logs into out/reports/demo-timing-*
  dist [--services] [--android]
                          Release server programs and the debug APK into dist/<UTC stamp>/ with checksums
  load-test [--cpus <n>] [--limit <n>] [--no-docker] [--keep] [--steps 1,2,4] [--seconds <n>] [--target-p90-ms <n>]
                          Load the biometric worker step by step and report a model slot limit (out/reports/load-test-*)
  log-level <off|important|all> [--no-device] | --show
                          How much services and the terminal app log (out/logs/log-level, adb)
  log-terminal [--bind <addr>] [--out <dir>] [--disabled]
                          Interactive local web log and flow terminal on http://127.0.0.1:8086
  ci-logs [--run <id>] [--limit N]
                          Latest GitHub Actions runs (gh CLI) into out/logs/ci/ and out/reports/ci-latest.md
  pki <init|server|terminal|pin|show>  Dev-only PKI under out/pki/ (see docs/architecture/pki.md)
  stand <env|pki|register>  Demo stand secrets, certificates, terminals (docs/architecture/deployment.md)
  backup [--list]         Encrypted backup of PostgreSQL and Qdrant into out/backups/ (or list them)
  restore --identity <key> (--erasures <file> | --no-later-erasures) [--backup <stamp>] [--replace]
                          Verified restore with erasures re-applied (docs/architecture/operations.md)
  web-console <build|check>
                          Rebuild the console bundle embedded in log-terminal, or run the gate's console checks

Every command writes a transcript to out/logs/xtask/.
";

/// Runs one `cargo xtask` command; `arguments` are the words after `cargo xtask`.
pub fn run(arguments: &[String]) -> ExitCode {
    let Some((command, options)) = arguments.split_first() else {
        println!("{USAGE}");

        return ExitCode::SUCCESS;
    };
    let has = |flag: &str| options.iter().any(|option| option == flag);

    let workspace = match Workspace::open(command) {
        Ok(workspace) => workspace,
        Err(error) => {
            eprintln!("xtask: {error:#}");

            return ExitCode::FAILURE;
        }
    };

    let result = match command.as_str() {
        "gate" => gate::Gate::new(&workspace, has("--quick")).run(),
        "fmt" if has("--staged") => formatter::Formatter::new(&workspace).format_staged(),
        "fmt" => formatter::Formatter::new(&workspace).run(has("--check")),
        "lint" => gate::Gate::new(&workspace, false).lint(),
        "test" => gate::Gate::new(&workspace, false).test(),
        "deny" => gate::Gate::new(&workspace, false).deny(),
        "sync-agents" => agents::AgentSync::new(&workspace).run(has("--check")),
        "sync-admin-docs" => admin_docs::AdminDocsSync::new(&workspace).run(has("--check")),
        "install-hooks" => hooks::Hooks::new(&workspace).install(),
        "commit-msg" => commit_message::CommitMessage::check_file(options.first()),
        "doctor" => doctor::Doctor::new(&workspace).run(),
        "device-report" => device_report::DeviceReport::new(&workspace).run(options),
        "db-migrate" => database::Database::new(&workspace).migrate(has("--revert")),
        "audit-verify" => audit_chain::AuditChain::new(&workspace).run("verify"),
        "audit-export" => audit_chain::AuditChain::new(&workspace).run("export"),
        "audit-anchor" => audit_chain::AuditChain::new(&workspace).run("anchor"),
        "audit-verify-anchors" => audit_chain::AuditChain::new(&workspace).run("verify-anchors"),
        "android-logs" => android_logs::AndroidLogs::new(&workspace).pull(),
        "calibration" => calibration::Calibration::new(&workspace).run(options),
        "demo-timing" => demo_timing::DemoTiming::new(&workspace).run(options),
        "dist" => dist::Dist::new(&workspace).run(options),
        "load-test" => load_test::LoadTest::new(&workspace).run(options),
        "log-level" => log_level::LogLevelSwitch::new(&workspace).run(options),
        "log-terminal" => log_terminal::LogTerminal::new(&workspace).run(options),
        "ci-logs" => ci_logs::CiLogs::new(&workspace).run(options),
        "pki" => pki::Pki::new(&workspace).run(options),
        "stand" => stand::Stand::new(&workspace).run(options),
        "backup" => backup::Backups::new(&workspace).backup(options),
        "restore" => backup::Backups::new(&workspace).restore(options),
        "web-console" => web_console::WebConsole::new(&workspace).run(options),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");

            Ok(())
        }
        unknown => Err(anyhow::anyhow!("unknown command `{unknown}`\n\n{USAGE}")),
    };

    workspace.finish(result)
}
