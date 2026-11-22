// -----------
// entry point
// -----------
// The identity-service process starts here and hands over to `identity_service::launch::start`.

#[tokio::main]
async fn main() -> Result<(), facepay_platform::PlatformError> {
    identity_service::launch::start().await
}
