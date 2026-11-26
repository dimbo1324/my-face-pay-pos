//! Log-level scope parsing and blocking file I/O helpers for `out/logs/log-level` and
//! `out/logs/docker/log-level`.

use facepay_platform::LogLevel;
use serde::Serialize;
use std::path::Path;
use std::path::PathBuf;

const LOGS_SUBDIR: &str = "logs";

const DOCKER_SUBDIR: &str = "docker";

const CONTAINER_LOG_DIR: &str = "/var/log/facepay";

const FALLBACK_SOURCE: &str = "fallback";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogLevelScope {
    Local,
    Docker,
    Both,
}

impl LogLevelScope {
    pub(crate) fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim) {
            None | Some("") => Some(Self::Both),
            Some(s) if s.eq_ignore_ascii_case("local") => Some(Self::Local),
            Some(s) if s.eq_ignore_ascii_case("docker") => Some(Self::Docker),
            Some(s) if s.eq_ignore_ascii_case("both") || s.eq_ignore_ascii_case("all") => {
                Some(Self::Both)
            }
            _ => None,
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Docker => "docker",
            Self::Both => "both",
        }
    }

    pub(crate) const fn includes_local(self) -> bool {
        matches!(self, Self::Local | Self::Both)
    }

    pub(crate) const fn includes_docker(self) -> bool {
        matches!(self, Self::Docker | Self::Both)
    }

    pub(crate) const fn matches(
        self,
        own: Self,
    ) -> bool {
        match own {
            Self::Local => self.includes_local(),
            Self::Docker => self.includes_docker(),
            Self::Both => true,
        }
    }
}

pub(crate) fn own_reload_scope(
    log_dir: &Path,
    out_dir: &Path,
) -> LogLevelScope {
    let local_logs = out_dir.join(LOGS_SUBDIR);
    let docker_logs = local_logs.join(DOCKER_SUBDIR);

    if log_dir == docker_logs
        || log_dir == Path::new(CONTAINER_LOG_DIR)
        || log_dir
            .file_name()
            .is_some_and(|name| name == DOCKER_SUBDIR)
    {
        return LogLevelScope::Docker;
    }

    LogLevelScope::Local
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct LogLevelView {
    pub(crate) local: String,
    pub(crate) docker: String,
    pub(crate) local_source: String,
    pub(crate) docker_source: String,
}

pub(crate) async fn resolve_log_levels_async(out_dir: PathBuf) -> LogLevelView {
    tokio::task::spawn_blocking(move || resolve_log_levels(&out_dir))
        .await
        .unwrap_or_else(|_| LogLevelView {
            local: LogLevel::All.name().to_owned(),
            docker: LogLevel::All.name().to_owned(),
            local_source: FALLBACK_SOURCE.to_owned(),
            docker_source: FALLBACK_SOURCE.to_owned(),
        })
}

pub(crate) fn resolve_log_levels(out_dir: &Path) -> LogLevelView {
    let local_file = LogLevel::default_file(&out_dir.join(LOGS_SUBDIR));
    let docker_file = LogLevel::default_file(&out_dir.join(LOGS_SUBDIR).join(DOCKER_SUBDIR));
    let local = LogLevel::resolve(None, &local_file);
    let docker = LogLevel::resolve(None, &docker_file);

    LogLevelView {
        local: local.level.name().to_owned(),
        docker: docker.level.name().to_owned(),
        local_source: local.source,
        docker_source: docker.source,
    }
}

pub(crate) fn write_log_level_files(
    out_dir: &Path,
    level: LogLevel,
    scope: LogLevelScope,
) -> std::io::Result<()> {
    let logs_dir = out_dir.join(LOGS_SUBDIR);
    let docker_dir = logs_dir.join(DOCKER_SUBDIR);

    if scope.includes_local() {
        std::fs::create_dir_all(&logs_dir)?;
        std::fs::write(
            LogLevel::default_file(&logs_dir),
            format!("{}\n", level.name()),
        )?;
    }

    if scope.includes_docker() {
        std::fs::create_dir_all(&docker_dir)?;
        std::fs::write(
            LogLevel::default_file(&docker_dir),
            format!("{}\n", level.name()),
        )?;
    }

    Ok(())
}
