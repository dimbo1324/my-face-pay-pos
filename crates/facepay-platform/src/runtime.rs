use crate::HealthServer;
use crate::PlatformConfig;
use crate::PlatformError;
use crate::ShutdownSignal;
use crate::Telemetry;
use crate::metrics::MetricsRegistry;

/// The identity a service reports in logs and health responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceDescriptor {
    name: &'static str,
    version: &'static str,
}

/// Owns everything a service process needs before its business logic starts.
#[derive(Debug)]
pub struct ServiceRuntime {
    descriptor: ServiceDescriptor,
    config: PlatformConfig,
    telemetry: Telemetry,
    metrics: MetricsRegistry,
}

impl ServiceDescriptor {
    pub const fn new(
        name: &'static str,
        version: &'static str,
    ) -> Self {
        Self { name, version }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn version(&self) -> &'static str {
        self.version
    }
}

impl ServiceRuntime {
    pub fn bootstrap(descriptor: ServiceDescriptor) -> Result<Self, PlatformError> {
        let config = PlatformConfig::load()?;
        let telemetry = Telemetry::install(descriptor.name(), &config.log)?;

        tracing::info!(
            service = descriptor.name(),
            version = descriptor.version(),
            log_directory = %telemetry.directory().display(),
            health_address = %config.health.bind_address,
            "service bootstrapped"
        );

        Ok(Self {
            descriptor,
            config,
            telemetry,
            metrics: MetricsRegistry::new(),
        })
    }

    pub fn descriptor(&self) -> ServiceDescriptor {
        self.descriptor
    }

    pub fn config(&self) -> &PlatformConfig {
        &self.config
    }

    /// The registry served at `/metrics` on the health listener; a service builds its typed
    /// metrics from it before its work starts.
    pub fn metrics(&self) -> MetricsRegistry {
        self.metrics.clone()
    }

    pub async fn run_until_shutdown(self) -> Result<(), PlatformError> {
        self.run_with(|shutdown| async move {
            shutdown.wait().await;

            Ok(())
        })
        .await
    }

    /// Runs the service's own work next to the health endpoint until it returns or the
    /// process is asked to stop. An `Err` from the work is logged and becomes the exit
    /// status, so a service that cannot do its job fails loudly instead of idling.
    pub async fn run_with<Work, Done>(
        self,
        work: Work,
    ) -> Result<(), PlatformError>
    where
        Work: FnOnce(ShutdownSignal) -> Done,
        Done: Future<Output = Result<(), Box<dyn std::error::Error + Send + Sync>>>,
    {
        let shutdown = ShutdownSignal::from_os();
        let health =
            HealthServer::bind(&self.config.health, self.descriptor, self.metrics.clone()).await?;

        tracing::info!(address = ?health.local_address(), "health endpoint listening");

        let health_task = tokio::spawn(health.serve(shutdown.clone()));
        let outcome = work(shutdown.clone()).await;

        match &outcome {
            Ok(()) => tracing::info!(service = self.descriptor.name(), "service stopped"),
            Err(error) => {
                tracing::error!(service = self.descriptor.name(), %error, "service failed");
            }
        }

        health_task.abort();
        drop(self.telemetry);

        outcome.map_err(|error| PlatformError::Service(error.to_string()))
    }
}
