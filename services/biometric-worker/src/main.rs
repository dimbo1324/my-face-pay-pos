// -----------
// entry point
// -----------
// The biometric-worker process starts here and hands over to `biometric_worker::launch::start`.

#[tokio::main]
async fn main() -> Result<(), facepay_platform::PlatformError> {
    biometric_worker::launch::start().await
}
