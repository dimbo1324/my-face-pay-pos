//! Device passport: everything stage S2 needs to know about a terminal, collected through
//! `adb` in one command and written to `out/reports/devices/<serial>.{json,md}`.
//!
//! The raw dumps are always saved next to the report, so nothing is lost if a vendor ROM
//! prints a format the parsers do not understand.

use crate::shell::Invocation;
use crate::shell::Shell;
use crate::workspace::Workspace;
use anyhow::Context;
use anyhow::bail;
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::Write as _;

const FEATURES_OF_INTEREST: [&str; 8] = [
    "android.hardware.camera",
    "android.hardware.camera.front",
    "android.hardware.camera.autofocus",
    "android.hardware.camera.flash",
    "android.hardware.hardware_keystore",
    "android.hardware.strongbox_keystore",
    "android.hardware.nfc",
    "android.hardware.ethernet",
];

/// The raw text of every `adb` query, before parsing.
#[derive(Debug, Default)]
pub(crate) struct RawOutputs {
    pub(crate) getprop: String,
    pub(crate) meminfo: String,
    pub(crate) cpuinfo: String,
    pub(crate) features: String,
    pub(crate) cameras: String,
}

/// What the passport says about one terminal.
#[derive(Debug, Default, PartialEq, Serialize)]
pub(crate) struct DevicePassport {
    pub(crate) serial: String,
    pub(crate) manufacturer: String,
    pub(crate) model: String,
    pub(crate) android_release: String,
    pub(crate) sdk_level: String,
    pub(crate) security_patch: String,
    pub(crate) abis: Vec<String>,
    pub(crate) hardware: String,
    pub(crate) platform: String,
    pub(crate) cpu_cores: usize,
    pub(crate) cpu_parts: Vec<String>,
    pub(crate) ram_total_mb: Option<u64>,
    pub(crate) ram_available_mb: Option<u64>,
    pub(crate) features: BTreeMap<String, bool>,
    pub(crate) cameras: Vec<CameraFacts>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub(crate) struct CameraFacts {
    pub(crate) id: String,
    pub(crate) facing_line: String,
    pub(crate) pixel_array: Option<(u32, u32)>,
    pub(crate) megapixels: Option<f32>,
}

/// Pure parsers for the text `adb` prints; kept free of I/O so they can be tested.
#[derive(Debug)]
pub(crate) struct Parsers;

impl Parsers {
    /// `getprop` prints `[key]: [value]` lines.
    pub(crate) fn properties(text: &str) -> BTreeMap<String, String> {
        text.lines()
            .filter_map(|line| {
                let (key, value) = line.split_once("]: [")?;

                Some((
                    key.trim_start_matches('[').to_owned(),
                    value.trim_end_matches(']').to_owned(),
                ))
            })
            .collect()
    }

    /// Value of a `/proc/meminfo` line such as `MemTotal:  1952736 kB`, in kB.
    pub(crate) fn meminfo_kb(
        text: &str,
        key: &str,
    ) -> Option<u64> {
        text.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    }

    /// Core count and the distinct `CPU part` ids of `/proc/cpuinfo`.
    pub(crate) fn cpuinfo(text: &str) -> (usize, Vec<String>) {
        let cores = text
            .lines()
            .filter(|line| line.starts_with("processor"))
            .count();
        let parts: BTreeSet<String> = text
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split_once(':')?;

                (key.trim() == "CPU part").then(|| value.trim().to_owned())
            })
            .collect();

        (cores, parts.into_iter().collect())
    }

    /// Names from `pm list features` output (`feature:android.hardware.camera`).
    pub(crate) fn features(text: &str) -> BTreeSet<String> {
        text.lines()
            .filter_map(|line| line.trim().strip_prefix("feature:"))
            .map(|name| name.split('=').next().unwrap_or(name).to_owned())
            .collect()
    }

    /// Camera sections of `dumpsys media.camera`: id, the raw `lens.facing` line and the
    /// sensor pixel array. Vendor formats differ, so every value is optional.
    pub(crate) fn cameras(text: &str) -> Vec<CameraFacts> {
        let mut cameras: Vec<CameraFacts> = Vec::new();

        for line in text.lines() {
            if line.contains("Camera HAL device") {
                let id = line
                    .split(" (v")
                    .next()
                    .and_then(|head| head.rsplit(['/', ' ']).next())
                    .unwrap_or_default()
                    .to_owned();

                cameras.push(CameraFacts {
                    id,
                    ..CameraFacts::default()
                });

                continue;
            }

            let Some(current) = cameras.last_mut() else {
                continue;
            };

            if line.contains("android.lens.facing") && current.facing_line.is_empty() {
                line.trim().clone_into(&mut current.facing_line);
            } else if line.contains("android.sensor.info.pixelArraySize") {
                let numbers: Vec<u32> = line
                    .rsplit(':')
                    .next()
                    .unwrap_or_default()
                    .split(|c: char| !c.is_ascii_digit())
                    .filter_map(|token| token.parse().ok())
                    .collect();

                if let [width, height, ..] = numbers[..] {
                    current.pixel_array = Some((width, height));
                    current.megapixels = Some(Self::megapixels(width, height));
                }
            }
        }

        cameras
    }

    #[allow(clippy::cast_precision_loss)]
    fn megapixels(
        width: u32,
        height: u32,
    ) -> f32 {
        let value = (f64::from(width) * f64::from(height)) / 1_000_000.0;

        #[allow(clippy::cast_possible_truncation)]
        let rounded = (value * 10.0).round() as f32 / 10.0;

        rounded
    }
}

impl DevicePassport {
    /// Builds a passport from the raw outputs. `serial` is only a label.
    pub(crate) fn from_outputs(
        serial: &str,
        raw: &RawOutputs,
    ) -> Self {
        let props = Parsers::properties(&raw.getprop);
        let prop = |key: &str| props.get(key).cloned().unwrap_or_default();
        let (cpu_cores, cpu_parts) = Parsers::cpuinfo(&raw.cpuinfo);
        let present = Parsers::features(&raw.features);
        let to_mb = |kb: u64| kb / 1024;

        Self {
            serial: serial.to_owned(),
            manufacturer: prop("ro.product.manufacturer"),
            model: prop("ro.product.model"),
            android_release: prop("ro.build.version.release"),
            sdk_level: prop("ro.build.version.sdk"),
            security_patch: prop("ro.build.version.security_patch"),
            abis: prop("ro.product.cpu.abilist")
                .split(',')
                .filter(|abi| !abi.is_empty())
                .map(str::to_owned)
                .collect(),
            hardware: prop("ro.hardware"),
            platform: prop("ro.board.platform"),
            cpu_cores,
            cpu_parts,
            ram_total_mb: Parsers::meminfo_kb(&raw.meminfo, "MemTotal").map(to_mb),
            ram_available_mb: Parsers::meminfo_kb(&raw.meminfo, "MemAvailable").map(to_mb),
            features: FEATURES_OF_INTEREST
                .iter()
                .map(|name| ((*name).to_owned(), present.contains(*name)))
                .collect(),
            cameras: Parsers::cameras(&raw.cameras),
        }
    }

    pub(crate) fn markdown(&self) -> String {
        let yes = |value: bool| if value { "yes" } else { "no" };
        let mut text = format!(
            "# Device passport: {} {}\n\nSerial `{}`.\n\n## Platform\n\n\
             | Item | Value |\n|---|---|\n\
             | Android | {} (API {}), patch {} |\n\
             | ABIs | {} |\n\
             | Hardware / platform | {} / {} |\n\
             | CPU cores | {} (parts {}) |\n\
             | RAM total / available | {} MB / {} MB |\n\n## Features\n\n",
            self.manufacturer,
            self.model,
            self.serial,
            self.android_release,
            self.sdk_level,
            self.security_patch,
            self.abis.join(", "),
            self.hardware,
            self.platform,
            self.cpu_cores,
            self.cpu_parts.join(", "),
            self.ram_total_mb
                .map_or("?".to_owned(), |mb| mb.to_string()),
            self.ram_available_mb
                .map_or("?".to_owned(), |mb| mb.to_string()),
        );

        for (name, present) in &self.features {
            let _ = writeln!(text, "- `{name}`: {}", yes(*present));
        }

        text.push_str("\n## Cameras\n\n| Id | Facing | Pixel array | MP |\n|---|---|---|---|\n");

        for camera in &self.cameras {
            let array = camera
                .pixel_array
                .map_or("?".to_owned(), |(w, h)| format!("{w}x{h}"));
            let megapixels = camera
                .megapixels
                .map_or("?".to_owned(), |mp| mp.to_string());

            let _ = writeln!(
                text,
                "| {} | `{}` | {array} | {megapixels} |",
                camera.id, camera.facing_line
            );
        }

        text
    }
}

/// `cargo xtask device-report [--serial <id>]`.
#[derive(Debug)]
pub(crate) struct DeviceReport<'a> {
    workspace: &'a Workspace,
    shell: Shell<'a>,
}

impl<'a> DeviceReport<'a> {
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
        if !Shell::is_available("adb") {
            bail!("`adb` is not installed or not on PATH");
        }

        let serial = self.serial(options)?;
        let ask = |arguments: &[&str]| -> anyhow::Result<String> {
            let mut command = Invocation::new("adb").args(["-s", &serial]);

            command = command.args(arguments);

            self.shell.capture(&command)
        };
        let getprop = ask(&["shell", "getprop"])?;
        let meminfo = ask(&["shell", "cat", "/proc/meminfo"])?;
        let cpuinfo = ask(&["shell", "cat", "/proc/cpuinfo"])?;
        let features = ask(&["shell", "pm", "list", "features"])?;
        let cameras = ask(&["shell", "dumpsys", "media.camera"]).unwrap_or_default();
        let directory = self.workspace.path("out/reports/devices");

        std::fs::create_dir_all(&directory)?;

        let dumps = [
            ("getprop", getprop.clone()),
            ("meminfo", meminfo.clone()),
            ("cpuinfo", cpuinfo.clone()),
            ("features", features.clone()),
            ("media-camera", cameras.clone()),
        ];

        for (name, content) in &dumps {
            std::fs::write(directory.join(format!("{serial}.raw-{name}.txt")), content)?;
        }

        let raw = RawOutputs {
            getprop,
            meminfo,
            cpuinfo,
            features,
            cameras,
        };
        let passport = DevicePassport::from_outputs(&serial, &raw);

        std::fs::write(
            directory.join(format!("{serial}.json")),
            serde_json::to_string_pretty(&passport)?,
        )?;
        std::fs::write(directory.join(format!("{serial}.md")), passport.markdown())?;

        self.workspace.log(&format!(
            "passport of {} {} written to {}",
            passport.manufacturer,
            passport.model,
            directory.display()
        ));

        if passport.cameras.is_empty() {
            self.workspace
                .warn("no camera sections parsed; read the raw media-camera dump");
        }

        Ok(())
    }

    fn serial(
        &self,
        options: &[String],
    ) -> anyhow::Result<String> {
        if let Some(position) = options.iter().position(|option| option == "--serial") {
            return options
                .get(position + 1)
                .cloned()
                .context("--serial needs a value");
        }

        let listing = self
            .shell
            .capture(&Invocation::new("adb").args(["devices"]))?;
        let devices: Vec<&str> = listing
            .lines()
            .skip(1)
            .filter_map(|line| line.strip_suffix("\tdevice"))
            .collect();

        match devices[..] {
            [only] => Ok(only.to_owned()),
            [] => bail!("no device connected: enable USB debugging and check `adb devices`"),
            _ => bail!(
                "several devices connected; pass --serial <id> ({})",
                devices.join(", ")
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GETPROP: &str = "[ro.product.manufacturer]: [NEWPOS]\n[ro.product.model]: [NEW9220]\n\
        [ro.build.version.release]: [10]\n[ro.build.version.sdk]: [29]\n\
        [ro.product.cpu.abilist]: [armeabi-v7a,armeabi]\n[ro.hardware]: [sp9832e]\n";
    const MEMINFO: &str =
        "MemTotal:        1015808 kB\nMemFree:          80000 kB\nMemAvailable:    412000 kB\n";
    const CPUINFO: &str = "processor\t: 0\nCPU part\t: 0xd03\nprocessor\t: 1\nCPU part\t: 0xd03\n\
        processor\t: 2\nCPU part\t: 0xd03\nprocessor\t: 3\nCPU part\t: 0xd03\n";
    const FEATURES: &str = "feature:android.hardware.camera\nfeature:android.hardware.camera.front\n\
        feature:android.hardware.hardware_keystore=100\n";
    const CAMERAS: &str = "== Camera HAL device device@3.2/legacy/0 (v3.2) static information: ==\n\
        android.lens.facing (5): enum[1] [ BACK ]\n\
        android.sensor.info.pixelArraySize (f0000): int32[2] : 2592 1944\n\
        == Camera HAL device device@3.2/legacy/1 (v3.2) static information: ==\n\
        android.lens.facing (5): enum[1] [ FRONT ]\n\
        android.sensor.info.pixelArraySize (f0000): int32[2] : 1600 1200\n";

    #[test]
    fn properties_are_read_from_getprop_lines() {
        let props = Parsers::properties(GETPROP);

        assert_eq!(props["ro.product.model"], "NEW9220");
        assert_eq!(props["ro.build.version.sdk"], "29");
    }

    #[test]
    fn memory_is_read_in_kilobytes() {
        assert_eq!(Parsers::meminfo_kb(MEMINFO, "MemTotal"), Some(1_015_808));
        assert_eq!(Parsers::meminfo_kb(MEMINFO, "MemAvailable"), Some(412_000));
        assert_eq!(Parsers::meminfo_kb(MEMINFO, "SwapTotal"), None);
    }

    #[test]
    fn cpu_cores_and_distinct_parts_are_counted() {
        assert_eq!(Parsers::cpuinfo(CPUINFO), (4, vec!["0xd03".to_owned()]));
    }

    #[test]
    fn features_are_listed_without_their_values() {
        let features = Parsers::features(FEATURES);

        assert!(features.contains("android.hardware.hardware_keystore"));
        assert!(!features.contains("android.hardware.nfc"));
    }

    #[test]
    fn cameras_get_an_id_a_facing_and_megapixels() {
        let cameras = Parsers::cameras(CAMERAS);

        assert_eq!(cameras.len(), 2);
        assert_eq!(cameras[0].id, "0");
        assert!(cameras[0].facing_line.contains("BACK"));
        assert_eq!(cameras[0].pixel_array, Some((2592, 1944)));
        assert_eq!(cameras[0].megapixels, Some(5.0));
        assert_eq!(cameras[1].megapixels, Some(1.9));
    }

    #[test]
    fn a_passport_combines_everything_and_renders_markdown() {
        let passport = DevicePassport::from_outputs(
            "SN1",
            &RawOutputs {
                getprop: GETPROP.to_owned(),
                meminfo: MEMINFO.to_owned(),
                cpuinfo: CPUINFO.to_owned(),
                features: FEATURES.to_owned(),
                cameras: CAMERAS.to_owned(),
            },
        );

        assert_eq!(passport.model, "NEW9220");
        assert_eq!(passport.abis, ["armeabi-v7a", "armeabi"]);
        assert_eq!(passport.ram_total_mb, Some(992));
        assert_eq!(passport.cpu_cores, 4);
        assert!(passport.features["android.hardware.camera.front"]);
        assert!(!passport.features["android.hardware.nfc"]);

        let markdown = passport.markdown();

        assert!(markdown.contains("NEWPOS NEW9220"));
        assert!(markdown.contains("2592x1944"));
    }

    #[test]
    fn an_empty_dump_gives_an_empty_but_valid_passport() {
        let passport = DevicePassport::from_outputs("x", &RawOutputs::default());

        assert_eq!(passport.cameras, []);
        assert_eq!(passport.ram_total_mb, None);
        assert!(passport.markdown().contains("Device passport"));
    }
}
