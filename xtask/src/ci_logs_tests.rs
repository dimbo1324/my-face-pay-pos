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
        markdown
            .contains("| 19000000002 | CodeQL | feat/x | abc | pull_request | in_progress | - |")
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
