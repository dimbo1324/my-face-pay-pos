// -----------
// entry point
// -----------
// The payment-adapter process starts here and hands over to `payment_adapter::launch::start`.

#[tokio::main]
async fn main() -> Result<(), facepay_platform::PlatformError> {
    payment_adapter::launch::start().await
}
