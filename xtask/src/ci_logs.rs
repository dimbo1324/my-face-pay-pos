//! GitHub Actions results without the browser: `cargo xtask ci-logs` asks the GitHub CLI
//! for the latest workflow runs of this repository and writes them into
//! `out/logs/ci/<run id>/` plus a summary in `out/reports/ci-latest.md`.
//!
//! Only `gh` talks to GitHub; xtask never reads, prints or stores its credentials.

use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use serde::Deserialize;
use serde::Serialize;
use std::fmt::Write as _;
use std::path::Path;
use time::OffsetDateTime;
use time::UtcOffset;
use time::format_description::well_known::Rfc3339;

const RUN_FIELDS: &str = "databaseId,number,attempt,workflowName,displayTitle,headBranch,\
                          headSha,event,status,conclusion,createdAt,updatedAt,url";
const DEFAULT_LIMIT: usize = 5;
const MAX_LIMIT: usize = 100;
const FAILED_CONCLUSIONS: [&str; 3] = ["failure", "timed_out", "startup_failure"];
const INSTALL_HINT: &str = "the GitHub CLI `gh` is not installed or not on PATH: install it with \
     `winget install GitHub.cli` (or see https://cli.github.com), then run `gh auth login`";
const ACCESS_HINT: &str = "is the network up and `gh auth status` logged in to github.com?";

/// `--run <id>` and `--limit <n>` of `cargo xtask ci-logs`.
#[derive(Debug, PartialEq)]
pub(crate) struct CiOptions {
    run: Option<u64>,
    limit: usize,
}

/// One workflow run as `gh run list --json` / `gh run view --json` returns it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkflowRun {
    database_id: u64,
    #[serde(default)]
    number: u64,
    #[serde(default)]
    attempt: u64,
    #[serde(default)]
    workflow_name: String,
    #[serde(default)]
    display_title: String,
    #[serde(default)]
    head_branch: String,
    #[serde(default)]
    head_sha: String,
    #[serde(default)]
    event: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    conclusion: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    url: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Job {
    #[serde(default)]
    database_id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    conclusion: String,
    #[serde(default)]
    started_at: String,
    #[serde(default)]
    completed_at: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub(crate) struct Step {
    #[serde(default)]
    name: String,
    #[serde(default)]
    number: u64,
    #[serde(default)]
    status: String,
    #[serde(default)]
    conclusion: String,
}

#[derive(Debug, Deserialize)]
struct JobList {
    #[serde(default)]
    jobs: Vec<Job>,
}

/// A check-run annotation (`gh api .../check-runs/<job>/annotations`), e.g. the reason a
/// job never started.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub(crate) struct Annotation {
    #[serde(default, rename = "annotation_level")]
    level: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    path: String,
}

/// Everything fetched about one run, including what could not be fetched.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct RunDetails {
    jobs: Vec<Job>,
    annotations: Vec<(String, Annotation)>,
    failed_log_written: bool,
    notes: Vec<String>,
    problems: Vec<String>,
}

/// Pure parsers of `gh` JSON output; no I/O, so they are unit-tested.
#[derive(Debug)]
pub(crate) struct GhParsers;

/// Renders `out/reports/ci-latest.md`.
#[derive(Debug)]
pub(crate) struct CiSummary<'r> {
    generated_at: String,
    runs: &'r [(WorkflowRun, RunDetails)],
}

/// `cargo xtask ci-logs [--run <id>] [--limit <n>]`.
#[derive(Debug)]
pub(crate) struct CiLogs<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl CiOptions {
    pub(crate) fn parse(options: &[String]) -> anyhow::Result<Self> {
        let mut parsed = Self {
            run: None,
            limit: DEFAULT_LIMIT,
        };
        let mut remaining = options.iter();

        while let Some(option) = remaining.next() {
            match option.as_str() {
                "--run" => {
                    let value = remaining.next().context("--run needs a run id")?;
                    let id = value
                        .parse::<u64>()
                        .ok()
                        .filter(|&id| id > 0)
                        .with_context(|| format!("--run `{value}` is not a numeric run id"))?;

                    parsed.run = Some(id);
                }
                "--limit" => {
                    let value = remaining.next().context("--limit needs a number")?;
                    let limit = value
                        .parse::<usize>()
                        .ok()
                        .filter(|limit| (1..=MAX_LIMIT).contains(limit))
                        .with_context(|| {
                            format!("--limit `{value}` must be a number from 1 to {MAX_LIMIT}")
                        })?;

                    parsed.limit = limit;
                }
                unknown => bail!("unknown option `{unknown}` (use --run <id>, --limit <n>)"),
            }
        }

        Ok(parsed)
    }
}

impl WorkflowRun {
    fn is_failed(conclusion: &str) -> bool {
        FAILED_CONCLUSIONS.contains(&conclusion)
    }

    fn short_sha(&self) -> &str {
        self.head_sha.get(..10).unwrap_or(&self.head_sha)
    }

    fn created(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::parse(&self.created_at, &Rfc3339).ok()
    }
}

impl GhParsers {
    pub(crate) fn runs(json: &str) -> anyhow::Result<Vec<WorkflowRun>> {
        let mut runs: Vec<WorkflowRun> =
            serde_json::from_str(json).context("`gh run list` returned unexpected JSON")?;

        runs.sort_by(|left, right| {
            right
                .created()
                .cmp(&left.created())
                .then(right.database_id.cmp(&left.database_id))
        });

        Ok(runs)
    }

    pub(crate) fn run(json: &str) -> anyhow::Result<WorkflowRun> {
        serde_json::from_str(json).context("`gh run view` returned unexpected JSON")
    }

    pub(crate) fn jobs(json: &str) -> anyhow::Result<Vec<Job>> {
        let list: JobList = serde_json::from_str(json)
            .context("`gh run view --json jobs` returned unexpected JSON")?;

        Ok(list.jobs)
    }

    pub(crate) fn annotations(json: &str) -> anyhow::Result<Vec<Annotation>> {
        serde_json::from_str(json).context("the annotations API returned unexpected JSON")
    }

    /// Renders a GitHub instant as RFC 3339 UTC; GitHub's "never" (`0001-01-01…`) and
    /// empty values become `-`, anything unparsable is shown as received.
    pub(crate) fn instant(text: &str) -> String {
        match OffsetDateTime::parse(text, &Rfc3339) {
            Ok(moment) if moment.year() <= 1 => "-".to_owned(),
            Ok(moment) => moment
                .to_offset(UtcOffset::UTC)
                .format(&Rfc3339)
                .unwrap_or_else(|_| text.to_owned()),
            Err(_) if text.is_empty() => "-".to_owned(),
            Err(_) => text.to_owned(),
        }
    }
}

impl CiSummary<'_> {
    fn cell(text: &str) -> String {
        let flat = text.replace(['\r', '\n'], " ").replace('|', "\\|");

        if flat.is_empty() {
            "-".to_owned()
        } else {
            flat
        }
    }

    fn first_line(text: &str) -> String {
        let line = text.lines().next().unwrap_or_default().trim();
        let shortened: String = line.chars().take(300).collect();

        Self::cell(&shortened)
    }

    pub(crate) fn markdown(&self) -> String {
        let mut text = String::from("# GitHub Actions runs (newest first)\n\n");
        let _ = writeln!(text, "Generated: {}. Times are UTC.\n", self.generated_at);

        if self.runs.is_empty() {
            text.push_str("No workflow runs were returned.\n");

            return text;
        }

        text.push_str(
            "| Run | Workflow | Branch | Commit | Event | Status | Conclusion | Created | Updated |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
        );

        for (run, _) in self.runs {
            let _ = writeln!(
                text,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                run.database_id,
                Self::cell(&run.workflow_name),
                Self::cell(&run.head_branch),
                Self::cell(run.short_sha()),
                Self::cell(&run.event),
                Self::cell(&run.status),
                Self::cell(&run.conclusion),
                GhParsers::instant(&run.created_at),
                GhParsers::instant(&run.updated_at)
            );
        }

        for (run, details) in self.runs {
            Self::run_section(&mut text, run, details);
        }

        text
    }

    fn run_section(
        text: &mut String,
        run: &WorkflowRun,
        details: &RunDetails,
    ) {
        let _ = writeln!(
            text,
            "\n## Run {} — {} #{} (attempt {})\n",
            run.database_id,
            Self::cell(&run.workflow_name),
            run.number,
            run.attempt
        );
        let _ = writeln!(text, "- Title: {}", Self::first_line(&run.display_title));
        let _ = writeln!(
            text,
            "- Branch {}, commit `{}`, event {}",
            Self::cell(&run.head_branch),
            Self::cell(&run.head_sha),
            Self::cell(&run.event)
        );
        let _ = writeln!(
            text,
            "- Status {}, conclusion {}",
            Self::cell(&run.status),
            Self::cell(&run.conclusion)
        );
        let _ = writeln!(
            text,
            "- Created {}, updated {}",
            GhParsers::instant(&run.created_at),
            GhParsers::instant(&run.updated_at)
        );
        let _ = writeln!(text, "- URL: {}", Self::cell(&run.url));
        let _ = writeln!(text, "- Files: `out/logs/ci/{}/`", run.database_id);

        if details.jobs.is_empty() && details.problems.is_empty() {
            text.push_str("- Jobs: none (no job started for this run)\n");
        }

        for job in &details.jobs {
            let failed_steps: Vec<String> = job
                .steps
                .iter()
                .filter(|step| WorkflowRun::is_failed(&step.conclusion))
                .map(|step| format!("{}. {}", step.number, Self::cell(&step.name)))
                .collect();
            let _ = writeln!(
                text,
                "- Job {}: {} / {}, {} to {}{}",
                Self::cell(&job.name),
                Self::cell(&job.status),
                Self::cell(&job.conclusion),
                GhParsers::instant(&job.started_at),
                GhParsers::instant(&job.completed_at),
                if failed_steps.is_empty() {
                    String::new()
                } else {
                    format!("; failed steps: {}", failed_steps.join(", "))
                }
            );
        }

        for (job, annotation) in &details.annotations {
            let _ = writeln!(
                text,
                "- Annotation ({}, {}): {}",
                Self::cell(job),
                Self::cell(&annotation.level),
                Self::first_line(&annotation.message)
            );
        }

        if details.failed_log_written {
            let _ = writeln!(
                text,
                "- Failed-step logs: `out/logs/ci/{}/failed.log`",
                run.database_id
            );
        }

        for note in &details.notes {
            let _ = writeln!(text, "- Note: {}", Self::first_line(note));
        }

        for problem in &details.problems {
            let _ = writeln!(text, "- Not fetched: {}", Self::first_line(problem));
        }
    }
}

impl<'a> CiLogs<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        let options = CiOptions::parse(options)?;

        if !Shell::is_available("gh") {
            bail!("{INSTALL_HINT}");
        }

        let runs = self.runs(&options)?;
        let mut fetched = Vec::with_capacity(runs.len());

        for run in runs {
            let details = self.details(&run)?;

            fetched.push((run, details));
        }

        let summary = CiSummary {
            generated_at: Workspace::now(),
            runs: &fetched,
        }
        .markdown();
        let report = self
            .workspace
            .root()
            .join("out")
            .join("reports")
            .join("ci-latest.md");

        Self::write(&report, &summary)?;

        for line in summary.lines() {
            self.workspace.log(line);
        }

        self.workspace
            .log(&format!("CI summary: {}", report.display()));

        let incomplete = fetched
            .iter()
            .filter(|(_, details)| !details.problems.is_empty())
            .count();

        if incomplete > 0 {
            bail!("{incomplete} run(s) could not be fetched completely; see `Not fetched` lines");
        }

        Ok(())
    }

    fn runs(
        &self,
        options: &CiOptions,
    ) -> anyhow::Result<Vec<WorkflowRun>> {
        if let Some(id) = options.run {
            let json = self
                .gh(&["run", "view", &id.to_string(), "--json", RUN_FIELDS])
                .with_context(|| format!("cannot read workflow run {id}; {ACCESS_HINT}"))?;

            return Ok(vec![GhParsers::run(&json)?]);
        }

        let json = self
            .gh(&[
                "run",
                "list",
                "--limit",
                &options.limit.to_string(),
                "--json",
                RUN_FIELDS,
            ])
            .with_context(|| format!("cannot list workflow runs; {ACCESS_HINT}"))?;
        let runs = GhParsers::runs(&json)?;

        self.workspace
            .log(&format!("gh returned {} workflow run(s)", runs.len()));

        Ok(runs)
    }

    fn details(
        &self,
        run: &WorkflowRun,
    ) -> anyhow::Result<RunDetails> {
        let id = run.database_id.to_string();
        let directory = self
            .workspace
            .root()
            .join("out")
            .join("logs")
            .join("ci")
            .join(&id);
        let mut details = RunDetails::default();

        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
        Self::write(
            &directory.join("run.json"),
            &serde_json::to_string_pretty(run)?,
        )?;

        match self.gh(&["run", "view", &id, "--json", "jobs"]) {
            Ok(json) => {
                Self::write(&directory.join("jobs.json"), &json)?;

                match GhParsers::jobs(&json) {
                    Ok(jobs) => details.jobs = jobs,
                    Err(error) => details.problems.push(format!("jobs: {error:#}")),
                }
            }
            Err(error) => details.problems.push(format!("jobs: {error:#}")),
        }

        let failed_jobs: Vec<Job> = details
            .jobs
            .iter()
            .filter(|job| WorkflowRun::is_failed(&job.conclusion))
            .cloned()
            .collect();

        for job in &failed_jobs {
            self.annotations(job, &mut details);
        }

        if !details.annotations.is_empty() {
            let annotations: Vec<&Annotation> = details
                .annotations
                .iter()
                .map(|(_, annotation)| annotation)
                .collect();

            Self::write(
                &directory.join("annotations.json"),
                &serde_json::to_string_pretty(&annotations)?,
            )?;
        }

        if !failed_jobs.is_empty() {
            match self.gh(&["run", "view", &id, "--log-failed"]) {
                Ok(log) => {
                    Self::write(&directory.join("failed.log"), &log)?;
                    details.failed_log_written = true;
                }
                Err(error) => {
                    let note = format!(
                        "failed-step logs unavailable (jobs that never started have none): {error:#}"
                    );

                    self.workspace.warn(&format!("run {id}: {note}"));
                    details.notes.push(note);
                }
            }
        }

        if !details.problems.is_empty() {
            self.workspace
                .warn(&format!("run {id}: {}", details.problems.join("; ")));
        }

        Ok(details)
    }

    fn annotations(
        &self,
        job: &Job,
        details: &mut RunDetails,
    ) {
        if job.database_id == 0 {
            return;
        }

        let endpoint = format!(
            "repos/{{owner}}/{{repo}}/check-runs/{}/annotations",
            job.database_id
        );
        let fetched = self
            .gh(&["api", &endpoint])
            .and_then(|json| GhParsers::annotations(&json));

        match fetched {
            Ok(annotations) => details.annotations.extend(
                annotations
                    .into_iter()
                    .map(|annotation| (job.name.clone(), annotation)),
            ),
            Err(error) => details
                .problems
                .push(format!("annotations of job `{}`: {error:#}", job.name)),
        }
    }

    fn gh(
        &self,
        arguments: &[&str],
    ) -> anyhow::Result<String> {
        let invocation = Invocation::new("gh").args(arguments);

        self.workspace.log(&format!("$ {invocation}"));

        self.shell.capture(&invocation)
    }

    fn write(
        path: &Path,
        content: &str,
    ) -> anyhow::Result<()> {
        std::fs::write(path, content).with_context(|| format!("cannot write {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN_LIST: &str = r#"[
      {"attempt":1,"conclusion":"startup_failure","createdAt":"2026-11-21T14:49:30Z",
       "databaseId":19000000001,"displayTitle":"docs: record customer questions",
       "event":"push","headBranch":"main","headSha":"ec9d5601234567890abcdef1234567890abcdef0",
       "number":41,"status":"completed","updatedAt":"2026-11-21T14:49:31Z",
       "url":"https://github.com/example/repo/actions/runs/19000000001","workflowName":"CI"},
      {"attempt":2,"conclusion":"","createdAt":"2026-11-21T15:02:00Z",
       "databaseId":19000000002,"displayTitle":"feat: a | b","event":"pull_request",
       "headBranch":"feat/x","headSha":"abc","number":42,"status":"in_progress",
       "updatedAt":"2026-11-21T15:03:00Z","url":"https://github.com/example/repo/actions/runs/19000000002",
       "workflowName":"CodeQL"}
    ]"#;
    const JOBS: &str = r#"{"jobs":[
      {"completedAt":"2026-11-21T14:49:31Z","conclusion":"failure","databaseId":55000000001,
       "name":"gate (windows)","startedAt":"2026-11-21T14:49:30Z","status":"completed",
       "url":"https://github.com/example/repo/actions/runs/19000000001/job/55000000001",
       "steps":[{"conclusion":"success","name":"Checkout","number":1,"status":"completed"},
                {"conclusion":"failure","name":"cargo xtask gate","number":2,"status":"completed"}]},
      {"completedAt":"0001-01-01T00:00:00Z","conclusion":"skipped","databaseId":55000000002,
       "name":"android","startedAt":"0001-01-01T00:00:00Z","status":"completed","url":"","steps":[]}
    ]}"#;
    const ANNOTATIONS: &str = r#"[{"path":".github","start_line":1,"end_line":1,
      "annotation_level":"failure","title":"",
      "message":"The job was not started because recent account payments have failed or your spending limit needs to be increased.\nPlease check Billing.",
      "raw_details":null}]"#;

    fn options(list: &[&str]) -> Vec<String> {
        list.iter().map(|&option| option.to_owned()).collect()
    }

    #[test]
    fn options_default_to_the_latest_five_runs() {
        assert_eq!(
            CiOptions::parse(&[]).expect("no options"),
            CiOptions {
                run: None,
                limit: 5,
            }
        );
        assert_eq!(
            CiOptions::parse(&options(&["--run", "19000000001", "--limit", "20"])).expect("valid"),
            CiOptions {
                run: Some(19_000_000_001),
                limit: 20,
            }
        );

        for bad in [
            &["--run"][..],
            &["--run", "abc"],
            &["--run", "0"],
            &["--limit", "0"],
            &["--limit", "101"],
            &["--limit", "-3"],
            &["--token", "x"],
        ] {
            assert!(CiOptions::parse(&options(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn runs_are_parsed_newest_first() {
        let runs = GhParsers::runs(RUN_LIST).expect("valid list");

        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].database_id, 19_000_000_002);
        assert_eq!(runs[0].conclusion, "");
        assert_eq!(runs[1].conclusion, "startup_failure");
        assert_eq!(runs[1].short_sha(), "ec9d560123");
        assert_eq!(runs[0].short_sha(), "abc");
        assert!(GhParsers::runs("{}").is_err());
        assert_eq!(GhParsers::runs("[]").expect("empty list"), []);
    }

    #[test]
    fn a_single_run_view_is_parsed() {
        let run = GhParsers::run(
            r#"{"databaseId":7,"workflowName":"CI","status":"queued","createdAt":"2026-11-21T14:00:00Z"}"#,
        )
        .expect("valid run");

        assert_eq!(run.database_id, 7);
        assert_eq!(run.status, "queued");
        assert_eq!(run.conclusion, "");
    }

    #[test]
    fn jobs_and_failed_steps_are_parsed() {
        let jobs = GhParsers::jobs(JOBS).expect("valid jobs");

        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].steps[1].name, "cargo xtask gate");
        assert!(WorkflowRun::is_failed(&jobs[0].conclusion));
        assert!(!WorkflowRun::is_failed(&jobs[1].conclusion));
        assert_eq!(GhParsers::jobs(r#"{"jobs":[]}"#).expect("no jobs"), []);
        assert!(GhParsers::jobs("not json").is_err());
    }

    #[test]
    fn annotations_are_parsed() {
        let annotations = GhParsers::annotations(ANNOTATIONS).expect("valid annotations");

        assert_eq!(annotations[0].level, "failure");
        assert!(
            annotations[0]
                .message
                .starts_with("The job was not started")
        );
    }

    #[test]
    fn instants_are_utc_with_zone_and_never_is_a_dash() {
        assert_eq!(
            GhParsers::instant("2026-11-21T11:49:30-03:00"),
            "2026-11-21T14:49:30Z"
        );
        assert_eq!(GhParsers::instant("0001-01-01T00:00:00Z"), "-");
        assert_eq!(GhParsers::instant(""), "-");
        assert_eq!(GhParsers::instant("garbage"), "garbage");
    }

    #[test]
    fn the_summary_shows_startup_failures_jobs_and_annotations_honestly() {
        let runs = GhParsers::runs(RUN_LIST).expect("valid list");
        let jobs = GhParsers::jobs(JOBS).expect("valid jobs");
        let annotation = GhParsers::annotations(ANNOTATIONS).expect("valid annotations");
        let fetched = vec![
            (
                runs[0].clone(),
                RunDetails {
                    problems: vec!["jobs: `gh run view` failed: HTTP 502".to_owned()],
                    ..RunDetails::default()
                },
            ),
            (
                runs[1].clone(),
                RunDetails {
                    jobs,
                    annotations: vec![("gate (windows)".to_owned(), annotation[0].clone())],
                    failed_log_written: true,
                    notes: vec!["failed-step logs unavailable: log not found".to_owned()],
                    problems: Vec::new(),
                },
            ),
        ];
        let markdown = CiSummary {
            generated_at: "2026-11-21T15:10:00Z".to_owned(),
            runs: &fetched,
        }
        .markdown();

        assert!(markdown.contains(
            "| 19000000001 | CI | main | ec9d560123 | push | completed | startup_failure | \
             2026-11-21T14:49:30Z | 2026-11-21T14:49:31Z |"
        ));
        assert!(
            markdown.contains(
                "| 19000000002 | CodeQL | feat/x | abc | pull_request | in_progress | - |"
            )
        );
        assert!(markdown.contains("- Title: feat: a \\| b"));
        assert!(markdown.contains("- Not fetched: jobs: `gh run view` failed: HTTP 502"));
        assert!(markdown.contains("failed steps: 2. cargo xtask gate"));
        assert!(markdown.contains("- Job android: completed / skipped, - to -"));
        assert!(markdown.contains(
            "- Annotation (gate (windows), failure): The job was not started because recent account payments"
        ));
        assert!(!markdown.contains("Please check Billing"));
        assert!(markdown.contains("`out/logs/ci/19000000001/failed.log`"));
        assert!(markdown.contains("- Note: failed-step logs unavailable: log not found"));
        assert!(
            markdown.find("## Run 19000000002").expect("second section")
                < markdown.find("## Run 19000000001").expect("first section")
        );
    }

    #[test]
    fn a_run_without_jobs_says_so() {
        let runs = GhParsers::runs(RUN_LIST).expect("valid list");
        let fetched = vec![(runs[1].clone(), RunDetails::default())];
        let markdown = CiSummary {
            generated_at: "2026-11-21T15:10:00Z".to_owned(),
            runs: &fetched,
        }
        .markdown();

        assert!(markdown.contains("- Jobs: none (no job started for this run)"));
        assert!(
            CiSummary {
                generated_at: String::new(),
                runs: &[],
            }
            .markdown()
            .contains("No workflow runs were returned.")
        );
    }
}
