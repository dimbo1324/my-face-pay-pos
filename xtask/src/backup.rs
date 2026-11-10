//! `cargo xtask backup [--list]` and `cargo xtask restore …`: drive the `backup` image of
//! `docker-compose.yml` (scripts in `deploy/backup/`), see `docs/architecture/backup-restore.md`.
//!
//! No credential passes through here: the container reads the database password and the
//! Qdrant key from secret files, and the restore's age identity is bind-mounted read-only from
//! the path the operator names. Only paths and flags reach the command line and the transcript.

use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

const SERVICE: &str = "backup";
const RESTORE_SERVICE: &str = "restore";
const SERVICES_THAT_MUST_BE_STOPPED: [&str; 6] = [
    "gateway",
    "identity-service",
    "biometric-worker",
    "audit-service",
    "payment-adapter",
    "backup",
];
const IDENTITY_TARGET: &str = "/run/secrets/age_identity";
const ERASURES_TARGET: &str = "/run/restore/erasures.jsonl";
const DEFAULT_HOST_DIR: &str = "out/backups";

const RESTORE_USAGE: &str = "\
Usage: cargo xtask restore --identity <age identity file> (--erasures <file> | --no-later-erasures)
                           [--backup <UTC stamp | latest>] [--target-database <name>] [--replace]

  --identity            the PRIVATE age key, read only for this restore (never store it on the
                        backup host)
  --erasures            JSON lines after the newest backup: erased users, revoked templates and
                        revoked or suspended terminals (docs/architecture/backup-restore.md);
                        journals of newer backups are applied anyway
  --no-later-erasures   the operator states there were none after the newest backup
  --backup              the backup to restore; default latest
  --target-database     default POSTGRES_DB
  --replace             replace a non-empty database and non-empty Qdrant collections";

#[derive(Debug)]
pub(crate) struct Backups<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

/// The validated options of `cargo xtask restore`.
#[derive(Debug, PartialEq, Eq)]
struct RestoreRequest {
    identity: PathBuf,
    backup: String,
    erasures: Option<PathBuf>,
    no_later_erasures: bool,
    replace: bool,
    target_database: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    stamp: String,
    created_at: String,
    postgres: PostgresSection,
    qdrant: QdrantSection,
    artifacts: Vec<Artifact>,
}

#[derive(Debug, Deserialize)]
struct PostgresSection {
    migration_version: u64,
    tables: BTreeMap<String, u64>,
}

#[derive(Debug, Deserialize)]
struct QdrantSection {
    collections: Vec<Collection>,
}

#[derive(Debug, Deserialize)]
struct Collection {
    name: String,
    points: u64,
}

#[derive(Debug, Deserialize)]
struct Artifact {
    bytes: u64,
}

impl<'a> Backups<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self {
            workspace,
            shell: Shell::new(workspace),
        }
    }

    pub(crate) fn backup(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        match options {
            [] => {
                self.shell.run(&Self::compose().args([
                    "run",
                    "--rm",
                    "--build",
                    SERVICE,
                    "facepay-backup",
                ]))?;

                self.list()
            }
            [flag] if flag == "--list" => self.list(),
            _ => bail!("usage: cargo xtask backup [--list]"),
        }
    }

    pub(crate) fn restore(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        let request = RestoreRequest::parse(options)?;
        let identity = RestoreRequest::existing_file(&request.identity, "--identity")?;
        let erasures = match &request.erasures {
            Some(path) => Some(RestoreRequest::existing_file(path, "--erasures")?),
            None => None,
        };

        self.refuse_key_on_backup_host(&identity)?;
        self.refuse_running_services()?;

        self.workspace.log(&format!(
            "restore of backup {} (erasures: {})",
            request.backup,
            if request.no_later_erasures {
                "none after the newest backup, stated by the operator"
            } else {
                "operator file and newer journals"
            }
        ));

        self.shell
            .run(&request.invocation(&identity, erasures.as_deref()))?;

        self.compare_schema(&request.backup)
    }

    fn compose() -> Invocation {
        Invocation::new("docker").args(["compose", "--profile", SERVICE])
    }

    fn host_directory(&self) -> PathBuf {
        std::env::var("FACEPAY_BACKUP_HOST_DIR").map_or_else(
            |_| self.workspace.path(DEFAULT_HOST_DIR),
            |value| self.workspace.root().join(value),
        )
    }

    fn manifests(&self) -> anyhow::Result<Vec<Manifest>> {
        let directory = self.host_directory();

        if !directory.is_dir() {
            return Ok(Vec::new());
        }

        let mut manifests = Vec::new();

        for entry in std::fs::read_dir(&directory)
            .with_context(|| format!("cannot read {}", directory.display()))?
        {
            let path = entry?.path().join("manifest.json");

            if !path.is_file() {
                continue;
            }

            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;

            manifests.push(
                serde_json::from_str(&text)
                    .with_context(|| format!("{} is not a backup manifest", path.display()))?,
            );
        }

        manifests.sort_by(|left: &Manifest, right| left.stamp.cmp(&right.stamp));

        Ok(manifests)
    }

    fn list(&self) -> anyhow::Result<()> {
        let manifests = self.manifests()?;

        self.workspace.log(&format!(
            "{} complete backup(s) in {}",
            manifests.len(),
            self.host_directory().display()
        ));

        for manifest in &manifests {
            self.workspace.log(&manifest.summary());
        }

        Ok(())
    }

    fn refuse_key_on_backup_host(
        &self,
        identity: &Path,
    ) -> anyhow::Result<()> {
        if Self::is_inside(identity, &self.host_directory()) {
            bail!(
                "the age identity lies inside the backup directory: keep the private key offline"
            );
        }

        Ok(())
    }

    /// Both paths are canonicalised, so a symlink or a relative path cannot hide a key inside
    /// the directory. An identity that cannot be resolved is not inside anything (it is refused
    /// later as unreadable).
    fn is_inside(
        identity: &Path,
        directory: &Path,
    ) -> bool {
        match (identity.canonicalize(), directory.canonicalize()) {
            (Ok(identity), Ok(directory)) => identity.starts_with(directory),
            _ => false,
        }
    }

    fn refuse_running_services(&self) -> anyhow::Result<()> {
        let running = self.shell.capture(&Self::compose().args([
            "ps",
            "--services",
            "--status",
            "running",
        ]))?;
        let blocking: Vec<&str> = running
            .lines()
            .map(str::trim)
            .filter(|service| SERVICES_THAT_MUST_BE_STOPPED.contains(service))
            .collect();

        if !blocking.is_empty() {
            bail!(
                "stop these services before a restore: {} (docker compose stop …)",
                blocking.join(", ")
            );
        }

        Ok(())
    }

    /// After a restore, the schema must match the code: warns about an older or newer schema.
    fn compare_schema(
        &self,
        backup: &str,
    ) -> anyhow::Result<()> {
        let manifests = self.manifests()?;
        let Some(manifest) = (if backup == "latest" {
            manifests.last()
        } else {
            manifests.iter().find(|manifest| manifest.stamp == backup)
        }) else {
            return Ok(());
        };
        let repository = Self::latest_migration(&self.workspace.path("db/migrations"))?;
        let restored = manifest.postgres.migration_version;

        match restored.cmp(&repository) {
            std::cmp::Ordering::Less => self.workspace.warn(&format!(
                "the restored schema is at migration {restored}, the repository at {repository}: run `cargo xtask db-migrate` before starting the services"
            )),
            std::cmp::Ordering::Greater => self.workspace.warn(&format!(
                "the restored schema (migration {restored}) is newer than this checkout ({repository}): deploy the matching release"
            )),
            std::cmp::Ordering::Equal => self.workspace.log(&format!(
                "the restored schema matches the repository (migration {restored})"
            )),
        }

        Ok(())
    }

    fn latest_migration(directory: &Path) -> anyhow::Result<u64> {
        let mut latest = 0;

        for entry in std::fs::read_dir(directory)
            .with_context(|| format!("cannot read {}", directory.display()))?
        {
            let name = entry?.file_name().to_string_lossy().into_owned();

            if let Some(version) = Self::migration_version(&name) {
                latest = latest.max(version);
            }
        }

        Ok(latest)
    }

    fn migration_version(file_name: &str) -> Option<u64> {
        let stem = file_name.strip_suffix(".up.sql")?;
        let (version, _) = stem.split_once('_')?;

        version.parse().ok()
    }
}

impl RestoreRequest {
    fn parse(options: &[String]) -> anyhow::Result<Self> {
        let mut identity = None;
        let mut backup = None;
        let mut erasures = None;
        let mut no_later_erasures = false;
        let mut replace = false;
        let mut target_database = None;
        let mut remaining = options.iter();

        while let Some(option) = remaining.next() {
            let mut value = || {
                remaining
                    .next()
                    .cloned()
                    .with_context(|| format!("{option} needs a value\n\n{RESTORE_USAGE}"))
            };

            match option.as_str() {
                "--identity" => identity = Some(PathBuf::from(value()?)),
                "--backup" => backup = Some(value()?),
                "--erasures" => erasures = Some(PathBuf::from(value()?)),
                "--target-database" => target_database = Some(value()?),
                "--no-later-erasures" => no_later_erasures = true,
                "--replace" => replace = true,
                unknown => bail!("unknown option `{unknown}`\n\n{RESTORE_USAGE}"),
            }
        }

        let Some(identity) = identity else {
            bail!("--identity is required\n\n{RESTORE_USAGE}");
        };

        if erasures.is_some() == no_later_erasures {
            bail!("give exactly one of --erasures and --no-later-erasures\n\n{RESTORE_USAGE}");
        }

        let backup = backup.unwrap_or_else(|| "latest".to_owned());

        if !Self::is_stamp(&backup) && backup != "latest" {
            bail!("--backup takes a UTC stamp such as 20261109T140000Z, or `latest`");
        }

        if let Some(name) = &target_database
            && !Self::is_database_name(name)
        {
            bail!("--target-database must be a lower-case identifier of at most 41 characters");
        }

        Ok(Self {
            identity,
            backup,
            erasures,
            no_later_erasures,
            replace,
            target_database,
        })
    }

    fn is_stamp(value: &str) -> bool {
        let bytes = value.as_bytes();

        bytes.len() == 16
            && bytes[8] == b'T'
            && bytes[15] == b'Z'
            && bytes[..8].iter().all(u8::is_ascii_digit)
            && bytes[9..15].iter().all(u8::is_ascii_digit)
    }

    fn is_database_name(value: &str) -> bool {
        let mut characters = value.chars();

        value.len() <= 41
            && characters
                .next()
                .is_some_and(|first| first.is_ascii_lowercase() || first == '_')
            && characters
                .all(|rest| rest.is_ascii_lowercase() || rest.is_ascii_digit() || rest == '_')
    }

    fn existing_file(
        path: &Path,
        option: &str,
    ) -> anyhow::Result<PathBuf> {
        if !path.is_file() {
            bail!("{option} {} is not a file", path.display());
        }

        path.canonicalize()
            .with_context(|| format!("cannot resolve {}", path.display()))
    }

    fn invocation(
        &self,
        identity: &Path,
        erasures: Option<&Path>,
    ) -> Invocation {
        let mut invocation = Backups::compose().args([
            "run",
            "--rm",
            "--build",
            "--volume",
            &format!("{}:{IDENTITY_TARGET}:ro", Self::host_path(identity)),
        ]);

        if let Some(erasures) = erasures {
            invocation = invocation.args([
                "--volume",
                &format!("{}:{ERASURES_TARGET}:ro", Self::host_path(erasures)),
                "--env",
                &format!("FACEPAY_RESTORE_ERASURES_FILE={ERASURES_TARGET}"),
            ]);
        }

        if self.no_later_erasures {
            invocation = invocation.args(["--env", "FACEPAY_RESTORE_NO_LATER_ERASURES=true"]);
        }

        if self.replace {
            invocation = invocation.args(["--env", "FACEPAY_RESTORE_REPLACE=true"]);
        }

        if let Some(name) = &self.target_database {
            invocation =
                invocation.args(["--env", &format!("FACEPAY_RESTORE_TARGET_DATABASE={name}")]);
        }

        invocation.args([RESTORE_SERVICE, "facepay-restore", &self.backup])
    }

    /// `canonicalize` on Windows yields a `\\?\C:\…` path, which Docker does not accept.
    fn host_path(path: &Path) -> String {
        let text = path.display().to_string();

        text.strip_prefix(r"\\?\")
            .map_or(text.clone(), str::to_owned)
    }
}

impl Manifest {
    fn summary(&self) -> String {
        let bytes: u64 = self.artifacts.iter().map(|artifact| artifact.bytes).sum();
        let collections: Vec<String> = self
            .qdrant
            .collections
            .iter()
            .map(|collection| format!("{} ({} points)", collection.name, collection.points))
            .collect();

        format!(
            "  {}  created {}  {} KiB  migration {}  {} tables  collections: {}",
            self.stamp,
            self.created_at,
            bytes.div_ceil(1024),
            self.postgres.migration_version,
            self.postgres.tables.len(),
            if collections.is_empty() {
                "none".to_owned()
            } else {
                collections.join(", ")
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(list: &[&str]) -> Vec<String> {
        list.iter().map(|&option| option.to_owned()).collect()
    }

    #[test]
    fn a_key_is_found_inside_the_backup_directory_through_symlinks_and_dots() {
        let root = std::env::temp_dir().join(format!("facepay-key-test-{}", std::process::id()));
        let backups = root.join("backups");
        let outside = root.join("outside");

        std::fs::create_dir_all(backups.join("nested")).expect("create backups");
        std::fs::create_dir_all(&outside).expect("create outside");
        std::fs::write(backups.join("nested/key.txt"), "k").expect("write key");
        std::fs::write(outside.join("key.txt"), "k").expect("write outside key");

        assert!(Backups::is_inside(
            &backups.join("nested/key.txt"),
            &backups
        ));
        assert!(Backups::is_inside(
            &backups.join("nested/../nested/./key.txt"),
            &backups
        ));
        assert!(!Backups::is_inside(&outside.join("key.txt"), &backups));
        assert!(!Backups::is_inside(&backups.join("missing.txt"), &backups));

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(backups.join("nested/key.txt"), outside.join("link"))
                .expect("symlink");
            assert!(Backups::is_inside(&outside.join("link"), &backups));
        }

        std::fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn a_restore_needs_an_identity_and_an_erasure_statement() {
        assert!(RestoreRequest::parse(&options(&["--no-later-erasures"])).is_err());
        assert!(RestoreRequest::parse(&options(&["--identity", "key.txt"])).is_err());
        assert!(
            RestoreRequest::parse(&options(&[
                "--identity",
                "key.txt",
                "--erasures",
                "e.jsonl",
                "--no-later-erasures",
            ]))
            .is_err()
        );
    }

    #[test]
    fn a_complete_restore_request_is_accepted() {
        let request = RestoreRequest::parse(&options(&[
            "--identity",
            "key.txt",
            "--erasures",
            "e.jsonl",
            "--backup",
            "20261109T140000Z",
            "--target-database",
            "facepay",
            "--replace",
        ]))
        .expect("every option is valid");

        assert_eq!(
            request,
            RestoreRequest {
                identity: PathBuf::from("key.txt"),
                backup: "20261109T140000Z".to_owned(),
                erasures: Some(PathBuf::from("e.jsonl")),
                no_later_erasures: false,
                replace: true,
                target_database: Some("facepay".to_owned()),
            }
        );
    }

    #[test]
    fn the_latest_backup_is_the_default() {
        let request =
            RestoreRequest::parse(&options(&["--identity", "key.txt", "--no-later-erasures"]))
                .expect("valid");

        assert_eq!(request.backup, "latest");
    }

    #[test]
    fn malformed_values_are_refused() {
        for bad in [
            &["--backup", "2026-11-09"][..],
            &["--backup", "../20261109T140000Z"],
            &["--target-database", "Facepay"],
            &["--target-database", "facepay;drop"],
            &["--unknown"],
            &["--backup"],
        ] {
            let mut list = options(&["--identity", "key.txt", "--no-later-erasures"]);

            list.extend(options(bad));

            assert!(
                RestoreRequest::parse(&list).is_err(),
                "{bad:?} must be refused"
            );
        }
    }

    #[test]
    fn the_command_line_carries_paths_and_flags_only() {
        let request =
            RestoreRequest::parse(&options(&["--identity", "key.txt", "--no-later-erasures"]))
                .expect("valid");
        let line = request
            .invocation(Path::new(r"\\?\C:\keys\key.txt"), None)
            .to_string();

        assert!(line.contains(r"--volume C:\keys\key.txt:/run/secrets/age_identity:ro"));
        assert!(line.contains("FACEPAY_RESTORE_NO_LATER_ERASURES=true"));
        assert!(line.ends_with("restore facepay-restore latest"));
        assert!(!line.contains("REPLACE"));
    }

    #[test]
    fn migration_versions_come_from_up_files_only() {
        assert_eq!(
            Backups::migration_version("20261109130000_payments_state_machine.up.sql"),
            Some(20_261_109_130_000)
        );
        assert_eq!(
            Backups::migration_version("20261109130000_payments_state_machine.down.sql"),
            None
        );
        assert_eq!(Backups::migration_version("README.md"), None);
    }

    #[test]
    fn the_repository_has_a_latest_migration() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../db/migrations");

        assert!(Backups::latest_migration(&directory).expect("readable") >= 20_261_109_130_000);
    }

    #[test]
    fn a_manifest_is_summarised_without_data() {
        let manifest: Manifest = serde_json::from_str(
            r#"{"stamp": "20261109T140000Z", "created_at": "2026-11-09T14:00:00Z",
                "postgres": {"migration_version": 20261109130000, "tables": {"public.users": 2}},
                "qdrant": {"collections": [{"name": "faces", "points": 3, "file": "x"}]},
                "artifacts": [{"file": "a.age", "bytes": 2048, "sha256": "00"}]}"#,
        )
        .expect("a valid manifest");

        assert_eq!(
            manifest.summary(),
            "  20261109T140000Z  created 2026-11-09T14:00:00Z  2 KiB  migration 20261109130000  1 tables  collections: faces (3 points)"
        );
    }
}
