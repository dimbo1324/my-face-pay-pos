//! Several instances serving one subject against a real NATS server in Docker: each request is
//! handled by exactly one of them, and both take part. Needs a running Docker daemon.

// Test code: panicking is how a failure is reported.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use bytes::Bytes;
use facepay_messaging::Handler;
use facepay_messaging::NatsTransport;
use facepay_messaging::Transport;
use facepay_platform::testing::TestLogging;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use testcontainers::ContainerAsync;
use testcontainers::GenericImage;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;

const SUBJECT: &str = "facepay.test.shared";

const REQUESTS: usize = 40;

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

/// A handler that counts its calls and answers with its own name.
fn counting(
    name: &'static str,
    calls: Arc<AtomicUsize>,
) -> Handler {
    Arc::new(
        move |_request: Bytes| -> Pin<Box<dyn Future<Output = Bytes> + Send>> {
            calls.fetch_add(1, Ordering::SeqCst);

            Box::pin(async move { Bytes::from_static(name.as_bytes()) })
        },
    )
}

#[tokio::test]
async fn two_instances_share_the_requests_and_none_is_handled_twice() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let (_nats, url) = start().await;
    let first_calls = Arc::new(AtomicUsize::new(0));
    let second_calls = Arc::new(AtomicUsize::new(0));
    let first = NatsTransport::new(facepay_messaging::connect(&url).await.unwrap());
    let second = NatsTransport::new(facepay_messaging::connect(&url).await.unwrap());

    first
        .serve(SUBJECT, counting("first", Arc::clone(&first_calls)))
        .await
        .unwrap();
    second
        .serve(SUBJECT, counting("second", Arc::clone(&second_calls)))
        .await
        .unwrap();

    let requester = NatsTransport::new(facepay_messaging::connect(&url).await.unwrap());
    let mut answered_by_first = 0;

    for _ in 0..REQUESTS {
        let answer = requester
            .request(SUBJECT, Bytes::from_static(b"ask"))
            .await
            .expect("every request is answered");

        if answer == Bytes::from_static(b"first") {
            answered_by_first += 1;
        }
    }

    let first_calls = first_calls.load(Ordering::SeqCst);
    let second_calls = second_calls.load(Ordering::SeqCst);

    assert_eq!(
        first_calls + second_calls,
        REQUESTS,
        "each request is handled once, not by every instance"
    );
    assert_eq!(answered_by_first, first_calls);
    // NATS picks a member at random; one of them taking all 40 has a chance of 2^-39.
    assert!(
        first_calls > 0 && second_calls > 0,
        "both instances take part: {first_calls} and {second_calls}"
    );
}
