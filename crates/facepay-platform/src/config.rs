use crate::LogLevel;
use crate::PlatformError;
use figment::Figment;
use figment::providers::Env;
use figment::providers::Format;
use figment::providers::Serialized;
use figment::providers::Toml;
use serde::Deserialize;
use serde::Serialize;
use std::path::PathBuf;

const ENV_PREFIX: &str = "FACEPAY_";
const ENV_NESTING: &str = "__";
const OUT_DIR_ENV: &str = "FACEPAY_OUT_DIR";
const CONFIG_FILE_ENV: &str = "FACEPAY_CONFIG_FILE";
const DEFAULT_OUT_DIR: &str = "out";
const LOGS_SUBDIR: &str = "logs";
const DEFAULT_RETAINED_LOG_FILES: usize = 14;
const DEFAULT_HEALTH_BIND_ADDRESS: &str = "0.0.0.0:8080";

/// Default `EnvFilter` expression used when `FACEPAY_LOG__FILTER` is not overridden.
pub const DEFAULT_LOG_FILTER: &str =
    "info,facepay_platform=debug,facepay_messaging=debug,facepay_store=debug";

/// Settings every service shares.
///
/// Sources, later ones winning: built-in defaults, the TOML file named by
/// `FACEPAY_CONFIG_FILE`, then `FACEPAY_*` environment variables with `__` as the nesting
/// separator (`FACEPAY_LOG__LEVEL=important`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformConfig {
    pub log: LogConfig,
    pub health: HealthConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogConfig {
    pub directory: PathBuf,
    pub filter: String,
    pub console_format: LogFormat,
    pub retained_files: usize,
    /// `FACEPAY_LOG__LEVEL`: off, important or all. Wins over the level file.
    #[serde(default)]
    pub level: Option<LogLevel>,
    /// `FACEPAY_LOG__LEVEL_FILE`: where the level switch is read; `<directory>/log-level`
    /// when unset.
    #[serde(default)]
    pub level_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogFormat {
    Pretty,
    Compact,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthConfig {
    pub bind_address: String,
}

impl PlatformConfig {
    pub fn load() -> Result<Self, PlatformError> {
        let mut figment = Figment::from(Serialized::defaults(Self::default()));

        if let Ok(path) = std::env::var(CONFIG_FILE_ENV) {
            figment = figment.merge(Toml::file_exact(path));
        }

        let config = figment
            .merge(Env::prefixed(ENV_PREFIX).split(ENV_NESTING))
            .extract()?;

        Ok(config)
    }
}

impl LogConfig {
    pub fn default_directory() -> PathBuf {
        let out_dir = std::env::var_os(OUT_DIR_ENV)
            .map_or_else(|| PathBuf::from(DEFAULT_OUT_DIR), PathBuf::from);

        out_dir.join(LOGS_SUBDIR)
    }

    /// The level in force: the variable, the level file, or `all`.
    pub fn resolved_level(&self) -> crate::ResolvedLevel {
        let file = self
            .level_file
            .clone()
            .unwrap_or_else(|| LogLevel::default_file(&self.directory));

        LogLevel::resolve(self.level, &file)
    }
}

/// Service-specific settings from `FACEPAY_<SERVICE>__*` environment variables (and the
/// `FACEPAY_CONFIG_FILE`, section named after the service). Nothing has a default: a
/// service refuses to start with a missing setting rather than guess.
pub fn load_service_config<T: serde::de::DeserializeOwned>(
    service: &str
) -> Result<T, PlatformError> {
    let mut figment = Figment::new();

    if let Ok(path) = std::env::var(CONFIG_FILE_ENV) {
        figment = figment
            .merge(Toml::file_exact(path).nested())
            .select(service.to_lowercase());
    }

    let prefix = format!(
        "{ENV_PREFIX}{}{ENV_NESTING}",
        service.to_uppercase().replace('-', "_")
    );

    Ok(figment
        .merge(Env::prefixed(&prefix).split(ENV_NESTING))
        .extract()?)
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            directory: Self::default_directory(),
            filter: DEFAULT_LOG_FILTER.to_owned(),
            console_format: LogFormat::Pretty,
            retained_files: DEFAULT_RETAINED_LOG_FILES,
            level: None,
            level_file: None,
        }
    }
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            bind_address: DEFAULT_HEALTH_BIND_ADDRESS.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_point_logs_into_out_directory() {
        let config = PlatformConfig::default();

        assert!(config.log.directory.ends_with("logs"));
        assert_eq!(config.log.console_format, LogFormat::Pretty);
    }

    #[test]
    #[expect(
        clippy::result_large_err,
        reason = "figment::Jail fixes the closure error type"
    )]
    fn environment_overrides_nested_values() {
        figment::Jail::expect_with(|jail| {
            jail.set_env("FACEPAY_LOG__FILTER", "warn");
            jail.set_env("FACEPAY_HEALTH__BIND_ADDRESS", "127.0.0.1:9000");

            let config = PlatformConfig::load().map_err(|error| error.to_string())?;

            assert_eq!(config.log.filter, "warn");
            assert_eq!(config.health.bind_address, "127.0.0.1:9000");
            assert_eq!(config.log.level, None);

            jail.set_env("FACEPAY_LOG__LEVEL", "important");
            jail.set_env("FACEPAY_LOG__LEVEL_FILE", "/run/facepay/level");

            let config = PlatformConfig::load().map_err(|error| error.to_string())?;

            assert_eq!(config.log.level, Some(LogLevel::Important));
            assert_eq!(
                config.log.level_file.as_deref(),
                Some(std::path::Path::new("/run/facepay/level"))
            );
            assert_eq!(config.log.resolved_level().level, LogLevel::Important);

            Ok(())
        });
    }

    #[derive(serde::Deserialize)]
    struct Credentials {
        database_url: String,
        nats_auth: NatsLogin,
        nats_url: String,
    }

    #[derive(serde::Deserialize)]
    struct NatsLogin {
        user: String,
        password: String,
    }

    #[test]
    #[expect(
        clippy::result_large_err,
        reason = "figment::Jail fixes the closure error type"
    )]
    fn credentials_file_section_of_a_hyphenated_service_is_read_and_beats_the_environment() {
        figment::Jail::expect_with(|jail| {
            jail.create_file(
                "credentials.toml",
                r#"
                [identity-service]
                database_url = "postgres://facepay_identity:secret@postgres:5432/facepay"

                [identity-service.nats_auth]
                user = "identity-service"
                password = "nats-secret"

                [gateway]
                database_url = "postgres://other"
                "#,
            )?;
            jail.set_env("FACEPAY_CONFIG_FILE", "credentials.toml");
            jail.set_env("FACEPAY_IDENTITY_SERVICE__NATS_URL", "from-env:4222");
            jail.set_env(
                "FACEPAY_IDENTITY_SERVICE__DATABASE_URL",
                "postgres://superuser:leaked@postgres:5432/facepay",
            );

            let config: Credentials =
                load_service_config("identity-service").map_err(|error| error.to_string())?;

            assert!(
                config
                    .database_url
                    .starts_with("postgres://facepay_identity:")
            );
            assert_eq!(config.nats_auth.user, "identity-service");
            assert_eq!(config.nats_auth.password, "nats-secret");
            assert_eq!(config.nats_url, "from-env:4222");

            Ok(())
        });
    }

    #[derive(serde::Deserialize)]
    struct Operators {
        admin: AdminBlock,
    }

    #[derive(serde::Deserialize)]
    struct AdminBlock {
        bind_address: String,
        operators: Vec<OperatorLine>,
    }

    #[derive(serde::Deserialize)]
    struct OperatorLine {
        id: String,
        fingerprint: String,
    }

    #[test]
    #[expect(
        clippy::result_large_err,
        reason = "figment::Jail fixes the closure error type"
    )]
    fn a_list_of_tables_can_be_given_as_one_environment_variable() {
        figment::Jail::expect_with(|jail| {
            jail.set_env("FACEPAY_GATEWAY__ADMIN__BIND_ADDRESS", "127.0.0.1:8444");
            jail.set_env(
                "FACEPAY_GATEWAY__ADMIN__OPERATORS",
                r#"[{id = "alice", fingerprint = "aa"}, {id = "bob.k", fingerprint = "bb"}]"#,
            );

            let config: Operators =
                load_service_config("gateway").map_err(|error| error.to_string())?;

            assert_eq!(config.admin.bind_address, "127.0.0.1:8444");
            assert_eq!(config.admin.operators.len(), 2);
            assert_eq!(config.admin.operators[1].id, "bob.k");
            assert_eq!(config.admin.operators[1].fingerprint, "bb");

            Ok(())
        });
    }

    #[derive(Debug, serde::Deserialize)]
    struct RequiredOnly {
        required_endpoint: String,
    }

    #[test]
    #[expect(
        clippy::result_large_err,
        reason = "figment::Jail fixes the closure error type"
    )]
    fn missing_required_service_setting_fails_without_defaults() {
        crate::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        figment::Jail::expect_with(|_jail| {
            let outcome: Result<RequiredOnly, PlatformError> =
                load_service_config("payment-adapter");

            match outcome {
                Err(PlatformError::Config(_)) => {}
                Ok(loaded) => panic!(
                    "expected configuration error, got {}",
                    loaded.required_endpoint
                ),
                Err(other) => panic!("expected configuration error, got {other:?}"),
            }

            Ok(())
        });
    }
}
