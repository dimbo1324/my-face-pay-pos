//! The request timeout of the NATS transport against a real server in Docker. Needs a running
//! Docker daemon. The client library cuts a request at 10 s unless told otherwise, so a
//! timeout longer than that must really be honoured.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use bytes::Bytes;
use facepay_messaging::NatsTransport;
use facepay_messaging::Transport;
use facepay_platform::testing::TestLogging;
use futures::StreamExt;
use std::time::Duration;
use std::time::Instant;
use testcontainers::ContainerAsync;
use testcontainers::GenericImage;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;

const SUBJECT: &str = "facepay.test.slow";

const SLOW_REPLY: Duration = Duration::from_secs(12);

async fn start() -> (ContainerAsync<GenericImage>, String) {
    let nats = GenericImage::new("nats", "2.15.2-alpine")
        .with_exposed_port(4222.tcp())
        .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
        .start()
        .await
        .expect("NATS starts");
    let url = format!(
        "127.0.0.1:{}",
        nats.get_host_port_ipv4(4222.tcp()).await.unwrap()
    );

    (nats, url)
}

#[tokio::test]
async fn a_request_timeout_longer_than_the_client_default_is_honoured() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (_nats, url) = start().await;
    let responder = facepay_messaging::connect(&url).await.unwrap();
    let mut requests = responder.subscribe(SUBJECT).await.unwrap();
    let replier = responder.clone();

    tokio::spawn(async move {
        while let Some(request) = requests.next().await {
            tokio::time::sleep(SLOW_REPLY).await;

            if let Some(reply) = request.reply {
                replier
                    .publish(reply, Bytes::from_static(b"late"))
                    .await
                    .ok();
            }
        }
    });
    responder.flush().await.unwrap();

    let transport = NatsTransport::new(facepay_messaging::connect(&url).await.unwrap())
        .with_request_timeout(Duration::from_secs(20));
    let started = Instant::now();
    let answer = transport
        .request(SUBJECT, Bytes::from_static(b"ask"))
        .await
        .expect("an answer that arrives after 12 s is still an answer");

    assert_eq!(answer, Bytes::from_static(b"late"));
    assert!(started.elapsed() >= SLOW_REPLY);
}

#[tokio::test]
async fn a_request_timeout_shorter_than_the_reply_still_fires() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (_nats, url) = start().await;
    let responder = facepay_messaging::connect(&url).await.unwrap();
    let mut requests = responder.subscribe(SUBJECT).await.unwrap();

    tokio::spawn(async move { while requests.next().await.is_some() {} });
    responder.flush().await.unwrap();

    let transport = NatsTransport::new(facepay_messaging::connect(&url).await.unwrap())
        .with_request_timeout(Duration::from_secs(1));
    let outcome = transport.request(SUBJECT, Bytes::from_static(b"ask")).await;

    assert!(outcome.is_err(), "a silent responder must time out");
}
