// -----------
// entry point
// -----------
// The log-terminal process starts here and hands over to `log_terminal::launch::start`.

#[tokio::main]
async fn main() -> Result<(), facepay_platform::PlatformError> {
    log_terminal::launch::start().await
}
