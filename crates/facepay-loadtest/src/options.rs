use std::path::PathBuf;
use std::time::Duration;

/// What the generator drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadPath {
    /// `EXTRACT` requests over NATS to a running worker.
    Nats,
    /// The models called directly from threads of this process, without NATS.
    Embedding,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OptionsError {
    #[error("unknown option `{0}`")]
    Unknown(String),
    #[error("option `{0}` needs a value")]
    MissingValue(String),
    #[error("option `{option}`: {reason}")]
    Invalid {
        option: &'static str,
        reason: &'static str,
    },
}

/// The command line of the load generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub url: String,
    pub steps: Vec<usize>,
    pub seconds: u64,
    pub target_p90_ms: u64,
    pub path: LoadPath,
    /// The report goes to `<report>.md` and `<report>.json`.
    pub report: PathBuf,
    /// Free text for the report: the machine, the limits, anything that explains the numbers.
    pub label: String,
    pub timeout: Duration,
    pub models_dir: PathBuf,
    /// How long to wait for the worker to start answering before the first step (0 to skip).
    pub ready_seconds: u64,
    /// The pause of a client after a refusal, as a terminal's customer takes (0: none).
    pub retry_after: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            url: "nats://127.0.0.1:4222".to_owned(),
            steps: vec![1, 2, 4, 8, 16, 32],
            seconds: 30,
            target_p90_ms: 400,
            path: LoadPath::Nats,
            report: PathBuf::from("out/reports/load-test"),
            label: String::new(),
            timeout: facepay_messaging::DEFAULT_REQUEST_TIMEOUT,
            models_dir: PathBuf::from("models-storage/cache"),
            ready_seconds: 60,
            retry_after: Duration::from_secs(1),
        }
    }
}

impl Options {
    /// Reads `--url`, `--steps 1,2,4`, `--seconds`, `--target-p90-ms`, `--path nats|embedding`,
    /// `--report`, `--label`, `--timeout-ms`, `--ready-seconds`, `--retry-after-ms` and
    /// `--models-dir`. Anything else,
    /// a missing value or a value out of range is an error.
    pub fn parse(arguments: &[String]) -> Result<Self, OptionsError> {
        let mut options = Self::default();
        let mut arguments = arguments.iter();

        while let Some(option) = arguments.next() {
            let mut value = || {
                arguments
                    .next()
                    .cloned()
                    .ok_or_else(|| OptionsError::MissingValue(option.clone()))
            };

            match option.as_str() {
                "--url" => options.url = value()?,
                "--steps" => options.steps = Self::steps(&value()?)?,
                "--seconds" => {
                    options.seconds = Self::number(&value()?, "--seconds", 1, 3_600)?;
                }
                "--target-p90-ms" => {
                    options.target_p90_ms = Self::number(&value()?, "--target-p90-ms", 50, 4_000)?;
                }
                "--timeout-ms" => {
                    options.timeout = Duration::from_millis(Self::number(
                        &value()?,
                        "--timeout-ms",
                        100,
                        60_000,
                    )?);
                }
                "--path" => {
                    options.path = match value()?.as_str() {
                        "nats" => LoadPath::Nats,
                        "embedding" => LoadPath::Embedding,
                        _ => {
                            return Err(OptionsError::Invalid {
                                option: "--path",
                                reason: "must be nats or embedding",
                            });
                        }
                    };
                }
                "--report" => options.report = PathBuf::from(value()?),
                "--label" => options.label = value()?,
                "--models-dir" => options.models_dir = PathBuf::from(value()?),
                "--ready-seconds" => {
                    options.ready_seconds = Self::number(&value()?, "--ready-seconds", 0, 600)?;
                }
                "--retry-after-ms" => {
                    options.retry_after = Duration::from_millis(Self::number(
                        &value()?,
                        "--retry-after-ms",
                        0,
                        60_000,
                    )?);
                }
                unknown => return Err(OptionsError::Unknown(unknown.to_owned())),
            }
        }

        Ok(options)
    }

    fn number(
        text: &str,
        option: &'static str,
        min: u64,
        max: u64,
    ) -> Result<u64, OptionsError> {
        text.trim()
            .parse::<u64>()
            .ok()
            .filter(|value| (min..=max).contains(value))
            .ok_or(OptionsError::Invalid {
                option,
                reason: "a whole number outside the allowed range",
            })
    }

    fn steps(text: &str) -> Result<Vec<usize>, OptionsError> {
        let invalid = OptionsError::Invalid {
            option: "--steps",
            reason: "a comma-separated list of whole numbers from 1 to 1024",
        };
        let steps: Vec<usize> = text
            .split(',')
            .map(|part| {
                part.trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|step| (1..=1024).contains(step))
            })
            .collect::<Option<_>>()
            .ok_or_else(|| invalid.clone())?;

        if steps.is_empty() {
            Err(invalid)
        } else {
            Ok(steps)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Options, OptionsError> {
        Options::parse(
            &arguments
                .iter()
                .map(|a| (*a).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn no_arguments_give_the_defaults() {
        let options = parse(&[]).unwrap();

        assert_eq!(options.steps, vec![1, 2, 4, 8, 16, 32]);
        assert_eq!(options.seconds, 30);
        assert_eq!(options.target_p90_ms, 400);
        assert_eq!(options.path, LoadPath::Nats);
        assert_eq!(options.ready_seconds, 60);
        assert_eq!(options.retry_after, Duration::from_secs(1));
    }

    #[test]
    fn the_pause_after_a_refusal_is_read_and_zero_turns_it_off() {
        assert_eq!(
            parse(&["--retry-after-ms", "250"]).unwrap().retry_after,
            Duration::from_millis(250)
        );
        assert_eq!(
            parse(&["--retry-after-ms", "0"]).unwrap().retry_after,
            Duration::ZERO
        );
        assert!(parse(&["--retry-after-ms", "60001"]).is_err());
    }

    #[test]
    fn every_option_is_read() {
        let options = parse(&[
            "--url",
            "nats://nats:4222",
            "--steps",
            "1, 3,6",
            "--seconds",
            "10",
            "--target-p90-ms",
            "250",
            "--timeout-ms",
            "3000",
            "--path",
            "embedding",
            "--report",
            "out/x",
            "--label",
            "cpus=2",
            "--models-dir",
            "m",
        ])
        .unwrap();

        assert_eq!(options.url, "nats://nats:4222");
        assert_eq!(options.steps, vec![1, 3, 6]);
        assert_eq!(options.seconds, 10);
        assert_eq!(options.target_p90_ms, 250);
        assert_eq!(options.timeout, Duration::from_secs(3));
        assert_eq!(options.path, LoadPath::Embedding);
        assert_eq!(options.report, PathBuf::from("out/x"));
        assert_eq!(options.label, "cpus=2");
        assert_eq!(options.models_dir, PathBuf::from("m"));
    }

    #[test]
    fn an_unknown_option_is_an_error() {
        assert_eq!(
            parse(&["--fast"]),
            Err(OptionsError::Unknown("--fast".to_owned()))
        );
    }

    #[test]
    fn an_option_without_its_value_is_an_error() {
        assert_eq!(
            parse(&["--seconds"]),
            Err(OptionsError::MissingValue("--seconds".to_owned()))
        );
    }

    #[test]
    fn values_out_of_range_are_errors() {
        for arguments in [
            ["--seconds", "0"],
            ["--seconds", "3601"],
            ["--target-p90-ms", "49"],
            ["--target-p90-ms", "4001"],
            ["--timeout-ms", "99"],
            ["--ready-seconds", "601"],
            ["--steps", "0"],
            ["--steps", "1,,2"],
            ["--steps", "1025"],
            ["--steps", "a"],
            ["--path", "udp"],
        ] {
            assert!(
                matches!(parse(&arguments), Err(OptionsError::Invalid { .. })),
                "{arguments:?}"
            );
        }
    }
}
