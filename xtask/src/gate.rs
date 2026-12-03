use crate::admin_docs::AdminDocsSync;
use crate::agents::AgentSync;
use crate::clean_safe::CleanSafe;
use crate::entry_points::EntryPoints;
use crate::formatter::Formatter;
use crate::resources::BuildBudget;
use crate::shell::Invocation;
use crate::shell::Shell;
use crate::strip_manifest::MANIFEST_PATH;
use crate::strip_manifest::StripManifestCheck;
use crate::web_console::WebConsole;
use crate::workspace::Workspace;
use anyhow::bail;
use serde::Serialize;
use std::cell::Cell;
use std::time::Duration;
use std::time::Instant;

/// The quality gate: every check the repository promises, in a fixed order, with a
/// summary table at the end and a JSON report in `out/reports/`.
///
/// All steps run even after a failure, so one run names every problem. A step that needs a
/// path a stripped copy lacks (`.git`, `internal/`, the assistant folders) is skipped, named
/// and explained instead of failing, so the gate also checks the project left by
/// `python internal/strip.py`.
#[derive(Debug)]
pub(crate) struct Gate<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
    quick: bool,
    android_used: Cell<bool>,
}

#[derive(Debug, Serialize)]
struct StepOutcome {
    name: &'static str,
    passed: bool,
    seconds: f64,
    error: Option<String>,
    skipped: Option<String>,
}

#[derive(Debug, Serialize)]
struct GateReport<'a> {
    finished_at: String,
    quick: bool,
    passed: bool,
    steps: &'a [StepOutcome],
}

const ANDROID_UNIT_TESTS: [&str; 3] = [
    "testDebugUnitTest",
    "koverXmlReportDebug",
    "koverVerifyDebug",
];

/// Paths a step reads that a stripped copy of the project does not have.
const GIT: &[&str] = &[".git"];

const AGENT_SOURCES: &[&str] = &["internal/ai", ".claude"];

const STRIP_SOURCES: &[&str] = &[".git", MANIFEST_PATH];

const ALWAYS: &[&str] = &[];

type Step<'g> = (
    &'static str,
    &'static [&'static str],
    Box<dyn Fn() -> anyhow::Result<()> + 'g>,
);

impl<'a> Gate<'a> {
    pub(crate) fn new(
        workspace: &'a Workspace,
        quick: bool,
    ) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
            quick,
            android_used: Cell::new(false),
        }
    }

    pub(crate) fn run(&self) -> anyhow::Result<()> {
        let mut steps: Vec<Step<'_>> = vec![
            (
                "agents in sync",
                AGENT_SOURCES,
                Box::new(|| AgentSync::new(self.workspace).run(true)),
            ),
            (
                "strip manifest",
                STRIP_SOURCES,
                Box::new(|| StripManifestCheck::new(self.workspace).check()),
            ),
            (
                "admin cli docs",
                ALWAYS,
                Box::new(|| AdminDocsSync::new(self.workspace).run(true)),
            ),
            (
                "formatting",
                ALWAYS,
                Box::new(|| Formatter::new(self.workspace).run(true)),
            ),
            (
                "entry points",
                GIT,
                Box::new(|| EntryPoints::new(self.workspace).check()),
            ),
            (
                "survives git clean",
                GIT,
                Box::new(|| CleanSafe::new(self.workspace).check()),
            ),
            ("clippy", ALWAYS, Box::new(|| self.clippy())),
            ("buf lint", ALWAYS, Box::new(|| self.buf_lint())),
        ];

        if !self.quick {
            steps.push(("rust tests", ALWAYS, Box::new(|| self.rust_tests())));
            steps.push(("cargo deny", ALWAYS, Box::new(|| self.deny())));
            steps.push((
                "web console",
                ALWAYS,
                Box::new(|| WebConsole::new(self.workspace).check()),
            ));
            steps.push((
                "android unit tests",
                ALWAYS,
                Box::new(|| self.android(&ANDROID_UNIT_TESTS)),
            ));
            steps.push((
                "android lint",
                ALWAYS,
                Box::new(|| self.android(&["lintDebug"])),
            ));
        }

        self.execute(steps)
    }

    pub(crate) fn lint(&self) -> anyhow::Result<()> {
        self.execute(vec![
            ("clippy", ALWAYS, Box::new(|| self.clippy())),
            ("buf lint", ALWAYS, Box::new(|| self.buf_lint())),
            (
                "ktlint",
                ALWAYS,
                Box::new(|| self.android(&["ktlintCheck"])),
            ),
            (
                "android lint",
                ALWAYS,
                Box::new(|| self.android(&["lintDebug"])),
            ),
        ])
    }

    pub(crate) fn test(&self) -> anyhow::Result<()> {
        self.execute(vec![
            ("rust tests", ALWAYS, Box::new(|| self.rust_tests())),
            (
                "android unit tests",
                ALWAYS,
                Box::new(|| self.android(&ANDROID_UNIT_TESTS)),
            ),
        ])
    }

    pub(crate) fn deny(&self) -> anyhow::Result<()> {
        self.shell
            .run(&Invocation::new("cargo").args(["deny", "--all-features", "check"]))
    }

    fn clippy(&self) -> anyhow::Result<()> {
        let budget = BuildBudget::current()?;

        self.shell.run(
            &Invocation::new("cargo")
                .args([
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--all-features",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ])
                .env("CARGO_BUILD_JOBS", &budget.cargo_jobs.to_string()),
        )
    }

    fn buf_lint(&self) -> anyhow::Result<()> {
        if !Shell::is_available("buf") {
            if Workspace::is_ci() {
                bail!("`buf` is required in CI but is not installed");
            }

            self.workspace
                .warn("`buf` is not installed; protobuf lint skipped");

            return Ok(());
        }

        self.shell
            .run(&Invocation::new("buf").args(["lint", "proto"]))
    }

    fn rust_tests(&self) -> anyhow::Result<()> {
        let profile = if Workspace::is_ci() { "ci" } else { "default" };
        let budget = BuildBudget::current()?;
        let jobs = budget.cargo_jobs.to_string();

        self.shell.run(
            &Invocation::new("cargo")
                .args([
                    "nextest",
                    "run",
                    "--workspace",
                    "--all-features",
                    "--locked",
                    "--no-fail-fast",
                    "--profile",
                    profile,
                    "--test-threads",
                ])
                .args([budget.test_threads.to_string()])
                .env("CARGO_BUILD_JOBS", &jobs),
        )?;

        self.shell.run(
            &Invocation::new("cargo")
                .args(["test", "--workspace", "--doc", "--locked"])
                .env("CARGO_BUILD_JOBS", &jobs),
        )
    }

    fn android(
        &self,
        tasks: &[&str],
    ) -> anyhow::Result<()> {
        let tasks: Vec<String> = tasks.iter().map(|task| (*task).to_owned()).collect();

        self.android_used.set(true);

        Formatter::new(self.workspace).gradle(&tasks)
    }

    fn execute(
        &self,
        steps: Vec<Step<'_>>,
    ) -> anyhow::Result<()> {
        let mut outcomes = Vec::with_capacity(steps.len());

        self.workspace.log(&BuildBudget::current()?.summary());

        for (name, needs, step) in steps {
            self.workspace.log(&format!("\n=== {name} ==="));

            if let Some(reason) = self.missing(needs) {
                self.workspace.log(&format!("SKIP: {reason}"));
                outcomes.push(StepOutcome {
                    name,
                    passed: true,
                    seconds: 0.0,
                    error: None,
                    skipped: Some(reason),
                });

                continue;
            }

            let started = Instant::now();
            let result = step();
            let elapsed = started.elapsed();

            if let Err(error) = &result {
                self.workspace.warn(&format!("{name}: {error:#}"));
            }

            outcomes.push(StepOutcome {
                name,
                passed: result.is_ok(),
                seconds: Self::seconds(elapsed),
                error: result.err().map(|error| format!("{error:#}")),
                skipped: None,
            });
        }

        if self.android_used.get() {
            // The Gradle daemon keeps gigabytes of memory after the last Android step.
            self.workspace.log("\n=== stop the gradle daemon ===");

            if let Err(error) = Formatter::new(self.workspace).stop_gradle() {
                self.workspace
                    .warn(&format!("the gradle daemon was not stopped: {error:#}"));
            }
        }

        self.summarize(&outcomes)
    }

    fn summarize(
        &self,
        outcomes: &[StepOutcome],
    ) -> anyhow::Result<()> {
        let passed = outcomes.iter().all(|outcome| outcome.passed);

        self.workspace.log("\n=== summary ===");

        for outcome in outcomes {
            let mark = match (outcome.passed, &outcome.skipped) {
                (_, Some(_)) => "SKIP",
                (true, None) => "PASS",
                (false, None) => "FAIL",
            };

            self.workspace.log(&format!(
                "{mark}  {:>7.1}s  {}",
                outcome.seconds, outcome.name
            ));
        }

        let report = GateReport {
            finished_at: Workspace::now(),
            quick: self.quick,
            passed,
            steps: outcomes,
        };
        let directory = self.workspace.path("out/reports");

        std::fs::create_dir_all(&directory)?;
        std::fs::write(
            directory.join("gate-latest.json"),
            serde_json::to_string_pretty(&report)?,
        )?;

        if !passed {
            bail!("quality gate failed");
        }

        Ok(())
    }

    /// Why a step cannot run here: the first path it needs that is absent.
    fn missing(
        &self,
        needs: &[&str],
    ) -> Option<String> {
        needs
            .iter()
            .find(|path| !self.workspace.path(path).exists())
            .map(|path| {
                format!(
                    "`{path}` is absent (a copy stripped by internal/strip.py or a downloaded \
                     archive); this step needs it"
                )
            })
    }

    fn seconds(elapsed: Duration) -> f64 {
        (elapsed.as_secs_f64() * 10.0).round() / 10.0
    }
}
