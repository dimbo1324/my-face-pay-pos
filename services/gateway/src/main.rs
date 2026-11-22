// -----------
// entry point
// -----------
// The gateway process starts here and hands over to `gateway::launch::start`.

#[tokio::main]
async fn main() -> Result<(), facepay_platform::PlatformError> {
    gateway::launch::start().await
}
