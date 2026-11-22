//! `cargo xtask log-level <off|important|all>`: one switch for how much the services and the
//! terminal app log.
//!
//! It writes the level into the files the programs read when they start: `out/logs/log-level`
//! for services run on this machine, `out/logs/docker/log-level` for the compose stacks (mounted
//! into every service as `/var/log/facepay/log-level`), and `files/log-level` of the app on a
//! connected terminal or emulator (debug builds, through `adb shell run-as`). The audit trail,
//! the gate and xtask transcripts and the test logs are not logs of the product and stay on.

use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use std::path::PathBuf;

const LEVELS: [&str; 3] = ["off", "important", "all"];
const LEVEL_FILE: &str = "log-level";
const PACKAGE: &str = "com.company.pos";
const ACTIVITY: &str = "com.company.pos/.MainActivity";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LevelCommand {
    Set { level: &'static str, device: bool },
    Show,
}

#[derive(Debug)]
pub(crate) struct LogLevelSwitch<'a> {
    workspace: &'a Workspace,
}

impl LevelCommand {
    pub(crate) fn parse(options: &[String]) -> anyhow::Result<Self> {
        let usage = "use: cargo xtask log-level <off|important|all> [--no-device] | --show";

        match options {
            [show] if show == "--show" => Ok(Self::Show),
            [level, rest @ ..] => {
                let level = LEVELS
                    .iter()
                    .copied()
                    .find(|known| *known == level.as_str())
                    .with_context(|| format!("`{level}` is not a log level; {usage}"))?;
                let device = match rest {
                    [] => true,
                    [flag] if flag == "--no-device" => false,
                    _ => bail!("unexpected options {rest:?}; {usage}"),
                };

                Ok(Self::Set { level, device })
            }
            [] => bail!("{usage}"),
        }
    }
}

/// Serials of the devices `adb devices` lists as ready.
pub(crate) fn ready_devices(listing: &str) -> Vec<String> {
    listing
        .lines()
        .skip_while(|line| !line.starts_with("List of devices"))
        .skip(1)
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let serial = columns.next()?;

            (columns.next() == Some("device")).then(|| serial.to_owned())
        })
        .collect()
}

impl<'a> LogLevelSwitch<'a> {
    pub(crate) fn new(workspace: &'a Workspace) -> Self {
        Self { workspace }
    }

    pub(crate) fn run(
        &self,
        options: &[String],
    ) -> anyhow::Result<()> {
        match LevelCommand::parse(options)? {
            LevelCommand::Show => {
                self.show();

                Ok(())
            }
            LevelCommand::Set { level, device } => self.set(level, device),
        }
    }

    fn files(&self) -> [PathBuf; 2] {
        let logs = self.workspace.root().join("out").join("logs");

        [logs.join(LEVEL_FILE), logs.join("docker").join(LEVEL_FILE)]
    }

    fn set(
        &self,
        level: &str,
        device: bool,
    ) -> anyhow::Result<()> {
        let mut written = 0;

        for file in self.files() {
            let result = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, format!("{level}\n")));

            match result {
                Ok(()) => {
                    written += 1;
                    self.workspace
                        .log(&format!("{} <- {level}", file.display()));
                }
                Err(error) => self.workspace.warn(&format!(
                    "cannot write {}: {error} (on the stand use `deploy/stand/facepay-stand log-level {level}`)",
                    file.display()
                )),
            }
        }

        if written == 0 {
            bail!("the level was written nowhere");
        }

        if device {
            self.apply_to_device(level);
        }

        self.workspace.log(
            "services read the level when they start: restart them (a local process: start it \
             again; compose: `docker compose --profile app restart`; the demo stand: \
             `deploy/stand/facepay-stand log-level <level>` restarts it)",
        );

        Ok(())
    }

    fn show(&self) {
        for file in self.files() {
            let level = std::fs::read_to_string(&file).map_or_else(
                |_| "not set (all)".to_owned(),
                |text| text.trim().to_owned(),
            );

            self.workspace.log(&format!("{}: {level}", file.display()));
        }

        if let Some(serial) = self.device() {
            let level = self
                .adb(&serial, &format!("run-as {PACKAGE} cat files/{LEVEL_FILE}"))
                .map_or_else(
                    |_| "not set (all)".to_owned(),
                    |text| text.trim().to_owned(),
                );

            self.workspace.log(&format!("terminal {serial}: {level}"));
        }
    }

    /// The one connected device, `ANDROID_SERIAL` when several are; `None` without adb or device.
    fn device(&self) -> Option<String> {
        if !Shell::is_available("adb") {
            self.workspace
                .log("adb is not on the path: no terminal is changed");

            return None;
        }

        let listing = Shell::new(self.workspace)
            .capture(&Invocation::new("adb").args(["devices"]))
            .ok()?;
        let devices = ready_devices(&listing);

        match (devices.as_slice(), std::env::var("ANDROID_SERIAL")) {
            ([], _) => {
                self.workspace
                    .log("no terminal or emulator is connected over adb");

                None
            }
            (_, Ok(serial)) if devices.contains(&serial) => Some(serial),
            ([single], _) => Some(single.clone()),
            (_, _) => {
                self.workspace.warn(&format!(
                    "several devices are connected ({}): set ANDROID_SERIAL to choose one",
                    devices.join(", ")
                ));

                None
            }
        }
    }

    fn apply_to_device(
        &self,
        level: &str,
    ) {
        let Some(serial) = self.device() else {
            return;
        };
        let write =
            format!("run-as {PACKAGE} sh -c 'mkdir -p files && echo {level} > files/{LEVEL_FILE}'");

        if let Err(error) = self.adb(&serial, &write) {
            self.workspace.warn(&format!(
                "terminal {serial}: the level was not set ({error:#}); it needs the debug app installed"
            ));

            return;
        }

        self.workspace
            .log(&format!("terminal {serial}: files/{LEVEL_FILE} <- {level}"));

        if self.adb(&serial, &format!("pidof {PACKAGE}")).is_ok() {
            let restarted = self
                .adb(&serial, &format!("am force-stop {PACKAGE}"))
                .and_then(|_| self.adb(&serial, &format!("am start -n {ACTIVITY}")));

            match restarted {
                Ok(_) => self.workspace.log(&format!(
                    "terminal {serial}: the app was restarted with the new level"
                )),
                Err(error) => self.workspace.warn(&format!(
                    "terminal {serial}: restart the app by hand ({error:#})"
                )),
            }
        } else {
            self.workspace.log(&format!(
                "terminal {serial}: the app is not running; it uses the level when it starts"
            ));
        }
    }

    fn adb(
        &self,
        serial: &str,
        command: &str,
    ) -> anyhow::Result<String> {
        Shell::new(self.workspace)
            .capture(&Invocation::new("adb").args(["-s", serial, "shell", command]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_three_levels_and_show_parse() {
        assert_eq!(
            LevelCommand::parse(&options("important")).unwrap(),
            LevelCommand::Set {
                level: "important",
                device: true,
            }
        );
        assert_eq!(
            LevelCommand::parse(&options("off --no-device")).unwrap(),
            LevelCommand::Set {
                level: "off",
                device: false,
            }
        );
        assert_eq!(
            LevelCommand::parse(&options("--show")).unwrap(),
            LevelCommand::Show
        );
    }

    #[test]
    fn wrong_commands_are_refused() {
        for wrong in [
            "",
            "debug",
            "ALL",
            "all --device",
            "--show all",
            "all --no-device x",
        ] {
            assert!(
                LevelCommand::parse(&options(wrong)).is_err(),
                "`{wrong}` must be refused"
            );
        }
    }

    #[test]
    fn only_ready_devices_are_listed() {
        let listing = "* daemon started successfully\nList of devices attached\n\
                       emulator-5554\tdevice\nR58M123\tunauthorized\n0123ABC\tdevice\n\n";

        assert_eq!(ready_devices(listing), ["emulator-5554", "0123ABC"]);
        assert_eq!(ready_devices("List of devices attached\n\n").len(), 0);
    }
}
