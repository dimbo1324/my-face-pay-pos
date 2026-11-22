use crate::bench::ThreadBench;
use crate::bench::Work;
use crate::generator::LoadGenerator;
use crate::options::LoadPath;
use crate::options::Options;
use crate::options::OptionsError;
use crate::report::Report;
use crate::stats::StepResult;
use crate::synthetic::SyntheticError;
use crate::synthetic::SyntheticFrames;
use biometric_worker::Detector;
use biometric_worker::DetectorThresholds;
use biometric_worker::Embedder;
use biometric_worker::LivenessChecker;
use biometric_worker::LivenessInput;
use biometric_worker::MiniFasLiveness;
use biometric_worker::SfaceEmbedder;
use biometric_worker::YuNetDetector;
use bytes::Bytes;
use facepay_messaging::MessagingError;
use facepay_messaging::NatsTransport;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::ModelRef;
use image::RgbImage;
use prost::Message;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const SFACE_FILE: &str = "face_recognition_sface_2021dec.onnx";
const DETECTOR_FILE: &str = "face_detection_yunet_2023mar.onnx";
const LIVENESS_V2_FILE: &str = "liveness_minifasnet_v2_2.7_80x80.onnx";
const LIVENESS_V1SE_FILE: &str = "liveness_minifasnet_v1se_4.0_80x80.onnx";

#[derive(Debug, thiserror::Error)]
enum CliError {
    #[error(transparent)]
    Options(#[from] OptionsError),
    #[error(transparent)]
    Messaging(#[from] MessagingError),
    #[error(transparent)]
    Synthetic(#[from] SyntheticError),
    #[error("cannot write the report: {0}")]
    Report(#[from] std::io::Error),
    #[error("{0}")]
    Models(String),
    #[error("the worker did not answer within {0} s; is it running and are its models loaded?")]
    NotReady(u64),
}

/// The command line: parses the options, runs the chosen path and writes the report.
#[derive(Debug, Clone, Copy)]
pub struct Cli;

/// Embeds the synthetic crop with the real reference model.
struct EmbeddingWork {
    embedder: SfaceEmbedder,
    crop: FaceCrop,
}

/// Runs the real liveness check on the synthetic wide view.
struct LivenessWork {
    checker: MiniFasLiveness,
    crop: FaceCrop,
    view: RgbImage,
}

impl Work for EmbeddingWork {
    fn run(&self) -> Result<(), String> {
        self.embedder
            .embed(&self.crop)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

impl Work for LivenessWork {
    fn run(&self) -> Result<(), String> {
        self.checker
            .check(&LivenessInput {
                aligned: &self.crop,
                context: Some(&self.view),
            })
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

impl Cli {
    /// Runs the generator; the exit status is non-zero when anything failed.
    pub fn main(arguments: &[String]) -> ExitCode {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("load-test: cannot start the async runtime: {error}");

                return ExitCode::FAILURE;
            }
        };

        match runtime.block_on(Self::run(arguments)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("load-test: {error}");

                ExitCode::FAILURE
            }
        }
    }

    async fn run(arguments: &[String]) -> Result<(), CliError> {
        let options = Options::parse(arguments)?;

        match options.path {
            LoadPath::Nats => {
                let steps = Self::over_nats(&options).await?;

                Self::finish("nats", &options, steps, &options.report)
            }
            LoadPath::Embedding => Self::in_process(&options),
        }
    }

    async fn over_nats(options: &Options) -> Result<Vec<StepResult>, CliError> {
        let client = facepay_messaging::connect(&options.url).await?;
        let transport = Arc::new(NatsTransport::new(client).with_request_timeout(options.timeout));
        let request = Bytes::from(SyntheticFrames::request("load-test")?.encode_to_vec());
        let generator = LoadGenerator::new(transport, request, options.timeout)
            .with_retry_after(options.retry_after);
        let mut steps = Vec::with_capacity(options.steps.len());

        if options.ready_seconds > 0
            && !generator
                .wait_until_answered(Duration::from_secs(options.ready_seconds))
                .await
        {
            return Err(CliError::NotReady(options.ready_seconds));
        }

        for &clients in &options.steps {
            println!("load-test: {clients} clients for {} s ...", options.seconds);

            let step = generator
                .run_step(clients, Duration::from_secs(options.seconds))
                .await;

            Self::print_step(&step);
            steps.push(step);
        }

        Ok(steps)
    }

    fn in_process(options: &Options) -> Result<(), CliError> {
        let catalog = ModelCatalog::read(&options.models_dir)?;
        let crop = SyntheticFrames::crop();
        let embedding: Arc<dyn Work> = Arc::new(EmbeddingWork {
            embedder: catalog.embedder()?,
            crop: crop.clone(),
        });

        Self::measure("embedding", options, &embedding)?;

        if let Some(checker) = catalog.liveness()? {
            let liveness: Arc<dyn Work> = Arc::new(LivenessWork {
                checker,
                crop,
                view: SyntheticFrames::wide_view(),
            });

            Self::measure("liveness", options, &liveness)
        } else {
            println!(
                "load-test: the liveness models are not in {}; run models-storage/convert_to_onnx.py to measure liveness too",
                options.models_dir.display()
            );

            Ok(())
        }
    }

    fn measure(
        name: &str,
        options: &Options,
        work: &Arc<dyn Work>,
    ) -> Result<(), CliError> {
        let mut steps = Vec::with_capacity(options.steps.len());

        for &threads in &options.steps {
            println!(
                "load-test: {name}, {threads} threads for {} s ...",
                options.seconds
            );

            let step = ThreadBench::run_step(work, threads, Duration::from_secs(options.seconds));

            Self::print_step(&step);
            steps.push(step);
        }

        let stem = PathBuf::from(format!("{}-{name}", options.report.display()));

        Self::finish("embedding", options, steps, &stem)
    }

    fn finish(
        path: &'static str,
        options: &Options,
        steps: Vec<StepResult>,
        stem: &Path,
    ) -> Result<(), CliError> {
        let report = Report::new(path, &options.label, options.target_p90_ms, steps);

        report.write(stem)?;

        println!(
            "load-test: report {}.md and {}.json; recommended concurrency: {}",
            stem.display(),
            stem.display(),
            report
                .recommended_concurrency
                .map_or_else(|| "none".to_owned(), |limit| limit.to_string())
        );

        Ok(())
    }

    fn print_step(step: &StepResult) {
        println!(
            "  {} clients: {:.1} answered/s, p90 {} ms, refused {:.1} %, timeouts {:.1} %",
            step.concurrency,
            step.served_per_second,
            step.served_p90_ms
                .map_or_else(|| "-".to_owned(), |ms| format!("{ms:.0}")),
            step.refused_share * 100.0,
            step.timeout_share * 100.0,
        );
    }
}

/// The model files in the cache and their checksums from `models-storage/models.json`.
struct ModelCatalog {
    directory: PathBuf,
    models: serde_json::Value,
}

impl ModelCatalog {
    fn read(directory: &Path) -> Result<Self, CliError> {
        let catalog = directory.parent().map_or_else(
            || PathBuf::from("models.json"),
            |parent| parent.join("models.json"),
        );
        let text = std::fs::read_to_string(&catalog).map_err(|error| {
            CliError::Models(format!("cannot read {}: {error}", catalog.display()))
        })?;
        let models = serde_json::from_str(&text).map_err(|error| {
            CliError::Models(format!("{} is not valid JSON: {error}", catalog.display()))
        })?;

        Ok(Self {
            directory: directory.to_path_buf(),
            models,
        })
    }

    fn sha256(
        &self,
        section: &str,
        file: &str,
    ) -> Result<&str, CliError> {
        self.models[section][file]["sha256"]
            .as_str()
            .ok_or_else(|| CliError::Models(format!("models.json has no checksum for {file}")))
    }

    fn embedder(&self) -> Result<SfaceEmbedder, CliError> {
        SfaceEmbedder::load(
            &self.directory.join(SFACE_FILE),
            self.sha256("models", SFACE_FILE)?,
            ModelRef {
                model_id: "sface".to_owned(),
                model_version: "2021dec".to_owned(),
                dimension: 128,
            },
        )
        .map_err(|error| {
            CliError::Models(format!(
                "cannot load {SFACE_FILE} (run models-storage/fetch_models.py): {error}"
            ))
        })
    }

    /// The liveness check when both converted networks are in the cache, `None` when they are
    /// not (they come from `models-storage/convert_to_onnx.py`, a separate step).
    fn liveness(&self) -> Result<Option<MiniFasLiveness>, CliError> {
        let (v2, v1se) = (
            self.directory.join(LIVENESS_V2_FILE),
            self.directory.join(LIVENESS_V1SE_FILE),
        );

        if !v2.is_file() || !v1se.is_file() {
            return Ok(None);
        }

        let detector: Arc<dyn Detector> = Arc::new(
            YuNetDetector::load(
                &self.directory.join(DETECTOR_FILE),
                self.sha256("models", DETECTOR_FILE)?,
                DetectorThresholds {
                    score: 0.6,
                    nms: 0.3,
                },
            )
            .map_err(|error| CliError::Models(format!("cannot load {DETECTOR_FILE}: {error}")))?,
        );

        MiniFasLiveness::load(
            detector,
            (&v2, self.sha256("conversions", LIVENESS_V2_FILE)?),
            (&v1se, self.sha256("conversions", LIVENESS_V1SE_FILE)?),
            0.5,
        )
        .map(Some)
        .map_err(|error| CliError::Models(format!("cannot load the liveness models: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_catalog_is_a_clear_error() {
        let error = ModelCatalog::read(Path::new("definitely/not/here/cache")).err();

        assert!(
            matches!(error, Some(CliError::Models(message)) if message.contains("models.json"))
        );
    }

    #[test]
    fn a_catalog_without_a_checksum_names_the_file() {
        let catalog = ModelCatalog {
            directory: PathBuf::new(),
            models: serde_json::json!({"models": {}}),
        };
        let error = catalog.sha256("models", "x.onnx").err().unwrap();

        assert!(error.to_string().contains("x.onnx"));
    }

    #[test]
    fn the_repository_catalog_names_every_model_the_benchmark_loads() {
        let catalog = ModelCatalog::read(Path::new("../../models-storage/cache")).unwrap();

        for (section, file) in [
            ("models", SFACE_FILE),
            ("models", DETECTOR_FILE),
            ("conversions", LIVENESS_V2_FILE),
            ("conversions", LIVENESS_V1SE_FILE),
        ] {
            assert_eq!(catalog.sha256(section, file).unwrap().len(), 64, "{file}");
        }
    }

    #[tokio::test]
    async fn bad_options_fail_before_anything_is_started() {
        let error = Cli::run(&["--seconds".to_owned(), "0".to_owned()]).await;

        assert!(matches!(error, Err(CliError::Options(_))));
    }
}
