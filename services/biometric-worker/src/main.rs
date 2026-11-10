use facepay_platform::PlatformError;
use facepay_platform::ServiceDescriptor;
use facepay_platform::ServiceRuntime;
use facepay_platform::load_service_config;

const SERVICE: ServiceDescriptor =
    ServiceDescriptor::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

#[tokio::main]
async fn main() -> Result<(), PlatformError> {
    let runtime = ServiceRuntime::bootstrap(SERVICE)?;
    let config = load_service_config(SERVICE.name())?;
    let metrics = runtime.metrics();

    runtime
        .run_with(move |shutdown| biometric_worker::run(config, metrics, shutdown))
        .await
}
