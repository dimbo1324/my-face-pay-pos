use facepay_platform::PlatformError;
use facepay_platform::ServiceDescriptor;
use facepay_platform::ServiceRuntime;

const SERVICE: ServiceDescriptor =
    ServiceDescriptor::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

/// The face models arrive in stage S4. Until then the worker has nothing it may answer with,
/// so it stops instead of serving a placeholder: an identification must never succeed on
/// a stand-in model.
#[tokio::main]
async fn main() -> Result<(), PlatformError> {
    ServiceRuntime::bootstrap(SERVICE)?
        .run_with(|_shutdown| async {
            Err("no face model is configured (stage S4); refusing to start".into())
        })
        .await
}
