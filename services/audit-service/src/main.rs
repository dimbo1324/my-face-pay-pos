use facepay_platform::PlatformError;
use facepay_platform::ServiceDescriptor;
use facepay_platform::ServiceRuntime;

const SERVICE: ServiceDescriptor =
    ServiceDescriptor::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

#[tokio::main]
async fn main() -> Result<(), PlatformError> {
    ServiceRuntime::bootstrap(SERVICE)?
        .run_until_shutdown()
        .await
}
