//! The demo stand's migration job on a real PostgreSQL in Docker. Needs a running Docker
//! daemon.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use facepay_platform::testing::TestLogging;
use facepay_store::PostgresSecurity;
use facepay_store::SchemaMigrator;
use std::time::Duration;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;

#[tokio::test]
async fn the_migrator_applies_the_schema_once_and_then_nothing() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let postgres = GenericImage::new("postgres", "18.6-alpine")
        .with_exposed_port(5432.tcp())
        .with_wait_for(WaitFor::message_on_stderr(
            "database system is ready to accept connections",
        ))
        .with_env_var("POSTGRES_PASSWORD", "test")
        .start()
        .await
        .expect("PostgreSQL starts");
    let url = format!(
        "postgres://postgres:test@127.0.0.1:{}/postgres",
        postgres.get_host_port_ipv4(5432.tcp()).await.unwrap()
    );

    let mut connected = None;

    for _ in 0..120 {
        if let Ok(migrator) = SchemaMigrator::connect_with(&url, &PostgresSecurity::new()).await {
            connected = Some(migrator);

            break;
        }

        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    let migrator = connected.expect("PostgreSQL accepts connections within a minute");

    assert!(SchemaMigrator::known() > 0);
    assert_eq!(
        migrator.apply().await.expect("the schema applies"),
        SchemaMigrator::known()
    );
    assert_eq!(migrator.apply().await.expect("a second run succeeds"), 0);
}
