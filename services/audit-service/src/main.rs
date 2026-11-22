// -----------
// entry point
// -----------
// The audit-service process starts here and hands over to `audit_service::launch::start`.

#[tokio::main]
async fn main() -> Result<(), facepay_platform::PlatformError> {
    audit_service::launch::start().await
}
