// -----------
// entry point
// -----------
// The db-migrator process starts here and hands over to `db_migrator::launch::start`.

#[tokio::main]
async fn main() -> Result<(), facepay_platform::PlatformError> {
    db_migrator::launch::start().await
}
