use crate::HealthServer;
use crate::PlatformConfig;
use crate::PlatformError;
use crate::ShutdownSignal;
use crate::Telemetry;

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
        })
    }

    pub fn descriptor(&self) -> ServiceDescriptor {
        self.descriptor
    }

    pub fn config(&self) -> &PlatformConfig {
        &self.config
    }

    pub async fn run_until_shutdown(self) -> Result<(), PlatformError> {
        let shutdown = ShutdownSignal::from_os();
        let health = HealthServer::bind(&self.config.health, self.descriptor).await?;

        tracing::info!(address = ?health.local_address(), "health endpoint listening");

        health.serve(shutdown).await?;

        tracing::info!(service = self.descriptor.name(), "service stopped");

        drop(self.telemetry);

        Ok(())
    }
}
