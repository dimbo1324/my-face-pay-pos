use crate::config::DEFAULT_LOG_FILTER;
use serde::Deserialize;
use serde::Serialize;
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

/// File name of the level switch inside the log directory (`out/logs/log-level` for a local
/// run, `out/logs/docker/log-level` for the compose stacks); `cargo xtask log-level` writes it.
pub const LOG_LEVEL_FILE_NAME: &str = "log-level";

const LOG_LEVEL_ENV: &str = "FACEPAY_LOG__LEVEL";
const DEFAULT_LEVEL_SOURCE: &str = "default";
const MAX_INVALID_LEVEL_PREVIEW_CHARS: usize = 40;
const PLATFORM_LOG_CRATES: [&str; 3] = ["facepay_platform", "facepay_messaging", "facepay_store"];
const IMPORTANT_BASE_FILTER: &str =
    "warn,facepay_platform=info,facepay_messaging=info,facepay_store=info";

/// How much a service logs; one switch for every service (`cargo xtask log-level`).
///
/// The audit trail is not a log: it is stored whatever the level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// No log lines at all, neither on the console nor in the files.
    Off,
    /// Warnings, errors and the `info` events of the project's own code (decisions, start,
    /// stop); no debug lines, no per-step timing lines, no `info` of libraries.
    Important,
    /// The configured filter (`FACEPAY_LOG__FILTER`, by default
    /// `info,facepay_platform=debug,facepay_messaging=debug,facepay_store=debug` plus the
    /// service crate at `debug`) and a timing line for every closed span.
    All,
}

/// The level in force and where it came from, for the first log line of a service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLevel {
    pub level: LogLevel,
    pub source: String,
    /// Set when the level file exists but does not name a level; the service then logs all.
    pub problem: Option<String>,
}

impl LogLevel {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Important => "important",
            Self::All => "all",
        }
    }

    pub(crate) const fn to_u8(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Important => 1,
            Self::All => 2,
        }
    }

    pub(crate) const fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Off,
            1 => Self::Important,
            _ => Self::All,
        }
    }

    /// The `EnvFilter` expression of this level for `service` (its crate's target is the service
    /// name with `_` for `-`); `configured` is the filter `All` keeps.
    pub fn filter(
        self,
        service: &str,
        configured: &str,
    ) -> String {
        let service_crate = service.replace('-', "_");

        match self {
            Self::Off => "off".to_owned(),
            Self::Important => {
                if PLATFORM_LOG_CRATES.contains(&service_crate.as_str()) {
                    IMPORTANT_BASE_FILTER.to_owned()
                } else {
                    format!("{IMPORTANT_BASE_FILTER},{service_crate}=info")
                }
            }
            Self::All => {
                if configured == DEFAULT_LOG_FILTER
                    && !PLATFORM_LOG_CRATES.contains(&service_crate.as_str())
                {
                    format!("{configured},{service_crate}=debug")
                } else {
                    configured.to_owned()
                }
            }
        }
    }

    /// Whether every closed span writes a line with its duration.
    pub const fn records_span_timing(self) -> bool {
        matches!(self, Self::All)
    }

    /// The level a service runs at: `explicit` (`FACEPAY_LOG__LEVEL`) wins; otherwise the
    /// level file, if present; otherwise `All`. A level file that cannot be read or does not
    /// name a level never stops a service: it logs everything and says why.
    pub fn resolve(
        explicit: Option<Self>,
        file: &Path,
    ) -> ResolvedLevel {
        if let Some(level) = explicit {
            return ResolvedLevel {
                level,
                source: LOG_LEVEL_ENV.to_owned(),
                problem: None,
            };
        }

        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return ResolvedLevel {
                    level: Self::All,
                    source: DEFAULT_LEVEL_SOURCE.to_owned(),
                    problem: None,
                };
            }
            Err(error) => {
                return ResolvedLevel {
                    level: Self::All,
                    source: file.display().to_string(),
                    problem: Some(format!("cannot read the level file: {error}")),
                };
            }
        };

        match text.trim().parse::<Self>() {
            Ok(level) => ResolvedLevel {
                level,
                source: file.display().to_string(),
                problem: None,
            },
            Err(problem) => ResolvedLevel {
                level: Self::All,
                source: file.display().to_string(),
                problem: Some(problem),
            },
        }
    }

    /// `<log directory>/log-level`.
    pub fn default_file(log_directory: &Path) -> PathBuf {
        log_directory.join(LOG_LEVEL_FILE_NAME)
    }
}

impl FromStr for LogLevel {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "off" => Ok(Self::Off),
            "important" => Ok(Self::Important),
            "all" => Ok(Self::All),
            other => Err(format!(
                "`{}` is not a log level (off, important, all)",
                other
                    .chars()
                    .take(MAX_INVALID_LEVEL_PREVIEW_CHARS)
                    .collect::<String>()
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary(content: Option<&str>) -> (PathBuf, PathBuf) {
        let directory = std::env::temp_dir()
            .join("facepay-log-level")
            .join(uuid_like());

        std::fs::create_dir_all(&directory).unwrap();

        let file = directory.join(LOG_LEVEL_FILE_NAME);

        if let Some(content) = content {
            std::fs::write(&file, content).unwrap();
        }

        (directory, file)
    }

    fn uuid_like() -> String {
        format!(
            "{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )
    }

    #[test]
    fn the_three_names_parse_and_nothing_else() {
        assert_eq!("off".parse(), Ok(LogLevel::Off));
        assert_eq!("important".parse(), Ok(LogLevel::Important));
        assert_eq!("all".parse(), Ok(LogLevel::All));

        for wrong in ["", "OFF", "debug", "info", "all "] {
            assert!(
                wrong.parse::<LogLevel>().is_err(),
                "`{wrong}` must be refused"
            );
        }
    }

    #[test]
    fn each_level_maps_to_its_filter() {
        assert_eq!(LogLevel::Off.filter("gateway", "info"), "off");
        assert_eq!(
            LogLevel::Important.filter("identity-service", "info"),
            "warn,facepay_platform=info,facepay_messaging=info,facepay_store=info,identity_service=info"
        );
        assert_eq!(
            LogLevel::Important.filter("facepay-platform", "info"),
            "warn,facepay_platform=info,facepay_messaging=info,facepay_store=info"
        );
        assert_eq!(
            LogLevel::All.filter("gateway", DEFAULT_LOG_FILTER),
            "info,facepay_platform=debug,facepay_messaging=debug,facepay_store=debug,gateway=debug"
        );
        assert_eq!(
            LogLevel::All.filter("facepay-store", DEFAULT_LOG_FILTER),
            DEFAULT_LOG_FILTER
        );
        assert_eq!(
            LogLevel::All.filter("gateway", "info,gateway=trace"),
            "info,gateway=trace"
        );
        assert!(LogLevel::All.records_span_timing());
        assert!(!LogLevel::Important.records_span_timing());
        assert!(!LogLevel::Off.records_span_timing());
    }

    #[test]
    fn the_variable_wins_over_the_file() {
        let (directory, file) = temporary(Some("off\n"));
        let resolved = LogLevel::resolve(Some(LogLevel::Important), &file);

        assert_eq!(resolved.level, LogLevel::Important);
        assert_eq!(resolved.source, "FACEPAY_LOG__LEVEL");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_file_sets_the_level_with_surrounding_blanks() {
        let (directory, file) = temporary(Some("  important\r\n"));
        let resolved = LogLevel::resolve(None, &file);

        assert_eq!(resolved.level, LogLevel::Important);
        assert_eq!(resolved.problem, None);
        assert!(resolved.source.ends_with(LOG_LEVEL_FILE_NAME));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn without_a_file_everything_is_logged() {
        let (directory, file) = temporary(None);
        let resolved = LogLevel::resolve(None, &file);

        assert_eq!(resolved.level, LogLevel::All);
        assert_eq!(resolved.source, "default");
        assert_eq!(resolved.problem, None);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_wrong_file_logs_everything_and_says_why() {
        let (directory, file) = temporary(Some("verbose"));
        let resolved = LogLevel::resolve(None, &file);

        assert_eq!(resolved.level, LogLevel::All);
        assert!(resolved.problem.unwrap().contains("verbose"));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_default_file_lives_in_the_log_directory() {
        crate::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(
            LogLevel::default_file(Path::new("out/logs")),
            Path::new("out/logs").join("log-level")
        );
    }

    #[test]
    fn unreadable_level_file_falls_back_to_all_and_long_invalid_text_is_truncated() {
        crate::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let (directory, _) = temporary(None);
        let resolved = LogLevel::resolve(None, &directory);

        assert_eq!(resolved.level, LogLevel::All);
        assert!(resolved.problem.is_some());
        std::fs::remove_dir_all(directory).unwrap();

        let huge = "x".repeat(100);
        let error = huge.parse::<LogLevel>().unwrap_err();

        assert!(error.contains(&"x".repeat(40)), "{error}");
        assert!(!error.contains(&"x".repeat(41)), "{error}");
        assert_eq!(LogLevel::Off.name(), "off");
        assert_eq!(LogLevel::Important.name(), "important");
        assert_eq!(LogLevel::All.name(), "all");
    }
}
