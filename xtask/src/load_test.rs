//! `cargo xtask load-test`: finds out how many model runs a machine carries at once.
//!
//! It starts NATS and the biometric worker from `docker-compose.yml` (optionally limited to a
//! number of CPUs and to a model slot limit through a generated compose override), runs the
//! generator of `crates/facepay-loadtest` against them step by step and leaves a Markdown and a
//! JSON report in `out/reports/`. It is not part of the gate: it takes minutes and needs Docker
//! and the model files. The calculations live in the generator crate, which the gate tests.

use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use time::OffsetDateTime;
use time::macros::format_description;

const OVERRIDE_PATH: &str = "out/loadtest/compose.override.yml";
const REPORT_DIRECTORY: &str = "out/reports";
const WORKER_ENV: &str = "FACEPAY_BIOMETRIC_WORKER__";

/// Generator options that pass through unchanged, each with a value.
const PASS_THROUGH: [&str; 7] = [
    "--ready-seconds",
    "--steps",
    "--seconds",
    "--target-p90-ms",
    "--timeout-ms",
    "--path",
    "--url",
];

const USAGE: &str = "use: cargo xtask load-test [--cpus <n>] [--limit <n>] [--no-docker] [--keep] \
     [--steps 1,2,4] [--seconds <n>] [--target-p90-ms <n>] [--timeout-ms <n>] [--path nats|embedding] [--url <nats>]";

/// What `cargo xtask load-test` was asked to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LoadTestOptions {
    /// CPUs the worker container may use; `None` for all of them.
    pub(crate) cpus: Option<f64>,
    /// The worker's starting model slot limit (`INFERENCE_CONCURRENCY`); `None` for its default.
    /// A very large value switches the gate off, for the comparison run.
    pub(crate) limit: Option<usize>,
    /// Use a stack that is already running; start and stop nothing.
    pub(crate) no_docker: bool,
    /// Leave the worker running afterwards.
    pub(crate) keep: bool,
    /// Options for the generator, in order.
    pub(crate) generator: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct LoadTest<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl LoadTestOptions {
    pub(crate) fn parse(options: &[String]) -> anyhow::Result<Self> {
        let mut parsed = Self {
            cpus: None,
            limit: None,
            no_docker: false,
            keep: false,
            generator: Vec::new(),
        };
        let mut options = options.iter();

        while let Some(option) = options.next() {
            let mut value = || {
                options
                    .next()
                    .with_context(|| format!("`{option}` needs a value; {USAGE}"))
            };

            match option.as_str() {
                "--cpus" => {
                    let text = value()?;

                    parsed.cpus = Some(
                        text.parse::<f64>()
                            .ok()
                            .filter(|cpus| cpus.is_finite() && (0.1..=1024.0).contains(cpus))
                            .with_context(|| {
                                format!("--cpus must be a number from 0.1 to 1024, not `{text}`")
                            })?,
                    );
                }
                "--limit" => {
                    let text = value()?;

                    parsed.limit = Some(
                        text.parse::<usize>()
                            .ok()
                            .filter(|limit| (1..=100_000).contains(limit))
                            .with_context(|| {
                                format!(
                                    "--limit must be a whole number from 1 to 100000, not `{text}`"
                                )
                            })?,
                    );
                }
                "--no-docker" => parsed.no_docker = true,
                "--keep" => parsed.keep = true,
                known if PASS_THROUGH.contains(&known) => {
                    let text = value()?.clone();

                    parsed.generator.push(known.to_owned());
                    parsed.generator.push(text);
                }
                unknown => bail!("unknown option `{unknown}`; {USAGE}"),
            }
        }

        if parsed.no_docker && (parsed.cpus.is_some() || parsed.limit.is_some()) {
            bail!(
                "--cpus and --limit configure the worker container, which --no-docker leaves alone"
            );
        }

        Ok(parsed)
    }

    /// The compose override that limits the worker container.
    pub(crate) fn compose_override(&self) -> String {
        let mut lines = vec!["services:".to_owned(), "  biometric-worker:".to_owned()];

        if let Some(cpus) = self.cpus {
            lines.push(format!("    cpus: {cpus}"));
        }

        lines.push("    environment:".to_owned());

        if let Some(limit) = self.limit {
            // A comparison needs the limit to hold: the regulator would move it.
            lines.push(format!(
                "      {WORKER_ENV}INFERENCE_CONCURRENCY: \"{limit}\""
            ));
            lines.push(format!("      {WORKER_ENV}ADAPTIVE__ENABLED: \"false\""));
        }

        lines.push("      FACEPAY_LOG__FILTER: \"info,facepay=info\"".to_owned());

        lines.join("\n") + "\n"
    }

    /// What the report says about the machine and the settings.
    pub(crate) fn label(&self) -> String {
        let cpus = self
            .cpus
            .map_or_else(|| "all CPUs".to_owned(), |cpus| format!("{cpus} CPUs"));
        let limit = self.limit.map_or_else(
            || "default limit".to_owned(),
            |limit| format!("INFERENCE_CONCURRENCY={limit}"),
        );

        format!("worker with {cpus}, {limit}")
    }

    fn is_embedding(&self) -> bool {
        self.generator
            .windows(2)
            .any(|pair| pair[0] == "--path" && pair[1] == "embedding")
    }
}

impl<'a> LoadTest<'a> {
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
        let options = LoadTestOptions::parse(options)?;
        let in_process = options.is_embedding();
        let uses_docker = !options.no_docker && !in_process;

        if uses_docker {
            self.start_worker(&options)?;
        }

        let result = self.generate(&options);

        if uses_docker && !options.keep {
            self.stop_worker();
        }

        result
    }

    fn compose() -> Invocation {
        Invocation::new("docker").args([
            "compose",
            "-f",
            "docker-compose.yml",
            "-f",
            OVERRIDE_PATH,
            "--profile",
            "app",
        ])
    }

    fn start_worker(
        &self,
        options: &LoadTestOptions,
    ) -> anyhow::Result<()> {
        if !Shell::is_available("docker") {
            bail!("`docker` is required to start the worker; use --no-docker with a running stack");
        }

        let path = self.workspace.path(OVERRIDE_PATH);

        std::fs::create_dir_all(path.parent().context("the override has a directory")?)?;
        std::fs::write(&path, options.compose_override())
            .with_context(|| format!("cannot write {}", path.display()))?;

        self.shell.run(&Self::compose().args([
            "up",
            "-d",
            "--build",
            "--force-recreate",
            "nats",
            "biometric-worker",
        ]))
    }

    /// Stops only the worker: NATS, PostgreSQL and Qdrant may be in use for something else.
    fn stop_worker(&self) {
        if let Err(error) = self
            .shell
            .run(&Self::compose().args(["stop", "biometric-worker"]))
        {
            self.workspace
                .warn(&format!("the worker was not stopped: {error:#}"));
        }
    }

    fn generate(
        &self,
        options: &LoadTestOptions,
    ) -> anyhow::Result<()> {
        let stamp = OffsetDateTime::now_utc()
            .format(format_description!(
                "[year][month][day]T[hour][minute][second]Z"
            ))
            .context("UTC timestamp formatting cannot fail for a valid clock")?;
        let report = format!("{REPORT_DIRECTORY}/load-test-{stamp}");
        let mut invocation = Invocation::new("cargo").args(["run", "--quiet"]);

        // Model timings of a debug build mean nothing.
        if options.is_embedding() {
            invocation = invocation.args(["--release"]);
        }

        invocation = invocation
            .args(["-p", "facepay-loadtest", "--"])
            .args(&options.generator)
            .args(["--report", &report, "--label", &options.label()]);

        self.shell.run(&invocation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(options: &[&str]) -> anyhow::Result<LoadTestOptions> {
        LoadTestOptions::parse(&options.iter().map(|o| (*o).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn no_options_run_the_stack_with_the_generator_defaults() {
        let options = parse(&[]).unwrap();

        assert_eq!(options.cpus, None);
        assert_eq!(options.limit, None);
        assert!(!options.no_docker && !options.keep);
        assert_eq!(options.generator, Vec::<String>::new());
    }

    #[test]
    fn the_worker_options_and_the_generator_options_are_told_apart() {
        let options = parse(&[
            "--cpus",
            "1.5",
            "--limit",
            "3",
            "--keep",
            "--steps",
            "1,2",
            "--seconds",
            "10",
        ])
        .unwrap();

        assert_eq!(options.cpus, Some(1.5));
        assert_eq!(options.limit, Some(3));
        assert!(options.keep);
        assert_eq!(options.generator, ["--steps", "1,2", "--seconds", "10"]);
    }

    #[test]
    fn bad_values_and_unknown_options_are_errors() {
        for options in [
            vec!["--cpus", "0"],
            vec!["--cpus", "lots"],
            vec!["--cpus", "NaN"],
            vec!["--limit", "0"],
            vec!["--limit", "100001"],
            vec!["--cpus"],
            vec!["--steps"],
            vec!["--fast"],
        ] {
            assert!(parse(&options).is_err(), "{options:?}");
        }
    }

    #[test]
    fn container_settings_make_no_sense_for_a_stack_that_is_already_running() {
        assert!(parse(&["--no-docker", "--cpus", "2"]).is_err());
        assert!(parse(&["--no-docker", "--limit", "2"]).is_err());
        assert!(parse(&["--no-docker", "--seconds", "5"]).is_ok());
    }

    #[test]
    fn the_override_limits_the_worker_and_names_the_slot_limit() {
        let text = parse(&["--cpus", "2", "--limit", "1000"])
            .unwrap()
            .compose_override();

        assert!(text.contains("cpus: 2\n"));
        assert!(text.contains("FACEPAY_BIOMETRIC_WORKER__INFERENCE_CONCURRENCY: \"1000\""));
        assert!(text.contains("FACEPAY_BIOMETRIC_WORKER__ADAPTIVE__ENABLED: \"false\""));
        assert!(text.starts_with("services:\n  biometric-worker:\n"));
    }

    #[test]
    fn without_limits_the_override_leaves_the_worker_defaults_alone() {
        let text = parse(&[]).unwrap().compose_override();

        assert!(!text.contains("cpus:"));
        assert!(!text.contains("INFERENCE_CONCURRENCY"));
        assert!(
            !text.contains("ADAPTIVE"),
            "the worker regulates itself as in production"
        );
    }

    #[test]
    fn the_label_describes_the_machine_and_the_limit() {
        assert_eq!(
            parse(&["--cpus", "2", "--limit", "4"]).unwrap().label(),
            "worker with 2 CPUs, INFERENCE_CONCURRENCY=4"
        );
        assert_eq!(
            parse(&[]).unwrap().label(),
            "worker with all CPUs, default limit"
        );
    }

    #[test]
    fn the_embedding_path_is_recognised_so_it_runs_in_release_and_without_docker() {
        assert!(parse(&["--path", "embedding"]).unwrap().is_embedding());
        assert!(!parse(&["--path", "nats"]).unwrap().is_embedding());
        assert!(!parse(&[]).unwrap().is_embedding());
    }
}
