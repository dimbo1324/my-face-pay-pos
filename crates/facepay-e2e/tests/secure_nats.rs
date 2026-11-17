//! The permissions of `deploy/nats/nats.secure.conf` against a real NATS server, driven by the
//! real services' messaging code. Needs a running Docker daemon.
//!
//! The server runs the shipped configuration with two changes: the `tls` block is cut (its
//! certificate paths exist only in the compose stack) and a stand-in for the customer's
//! processor is added (the shipped file only describes it in a comment). The users, their
//! passwords' *shape* and every permission are the shipped ones.

// Test code: panicking is how a failure is reported.
#![allow(
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use facepay_messaging::Bus;
use facepay_messaging::ConnectOptions;
use facepay_messaging::DecisionStore;
use facepay_messaging::IdempotencyStore;
use facepay_messaging::KvDecisionStore;
use facepay_messaging::KvIdempotencyStore;
use facepay_messaging::KvNonceStore;
use facepay_messaging::KvOutboxStore;
use facepay_messaging::MessagingError;
use facepay_messaging::NatsAuth;
use facepay_messaging::NatsTransport;
use facepay_messaging::NonceStore;
use facepay_messaging::OutboxStore;
use facepay_messaging::Transport;
use facepay_platform::Secret;
use facepay_platform::ShutdownSignal;
use facepay_platform::testing::TestLogging;
use facepay_proto::Subject;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_store::InMemoryDirectory;
use futures::StreamExt;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use testcontainers::ContainerAsync;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::core::IntoContainerPort;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;
use uuid::Uuid;

const SECURE_CONFIG: &str = include_str!("../../../deploy/nats/nats.secure.conf");

const SERVICES: [&str; 5] = [
    "gateway",
    "identity-service",
    "biometric-worker",
    "audit-service",
    "payment-adapter",
];

/// The users that send requests or use JetStream, and so need replies of their own.
const REQUESTERS: [&str; 3] = ["gateway", "audit-service", "payment-adapter"];

const BANK_SUBJECTS: [&str; 3] = [
    "bank.payments.sale",
    "bank.payments.void",
    "bank.payments.status",
];

const PROCESSOR: &str = "bank-processor";

const PROCESSOR_USER: &str = r#"
    {
      user: bank-processor
      password: "test-password-bank-processor"
      permissions: {
        publish: { deny: [">"] }
        subscribe: { allow: ["bank.payments.sale", "bank.payments.void", "bank.payments.status"] }
        allow_responses: true
      }
    }
  ]
}
"#;

fn password(user: &str) -> String {
    format!("test-password-{user}")
}

fn environment_name(user: &str) -> &'static str {
    match user {
        "gateway" => "NATS_PASSWORD_HASH_GATEWAY",
        "identity-service" => "NATS_PASSWORD_HASH_IDENTITY",
        "biometric-worker" => "NATS_PASSWORD_HASH_WORKER",
        "audit-service" => "NATS_PASSWORD_HASH_AUDIT",
        "payment-adapter" => "NATS_PASSWORD_HASH_PAYMENT_ADAPTER",
        other => panic!("{other} is not a FacePay service"),
    }
}

/// The shipped configuration without its `tls` block, plus the processor stand-in.
fn test_configuration() -> String {
    let start = SECURE_CONFIG
        .find("\ntls {")
        .expect("the configuration has a tls block");
    let length = SECURE_CONFIG[start..]
        .find("\n}\n")
        .expect("the tls block is closed");
    let without_tls = format!(
        "{}{}",
        &SECURE_CONFIG[..start],
        &SECURE_CONFIG[start + length + 2..]
    );
    let end = without_tls
        .rfind("\n  ]\n}")
        .expect("the user list is closed");

    format!("{}\n{PROCESSOR_USER}", &without_tls[..end])
}

/// Permission violations the server reported to one client.
#[derive(Clone, Default)]
struct Violations(Arc<Mutex<Vec<String>>>);

impl Violations {
    fn record(
        &self,
        text: String,
    ) {
        if text.to_lowercase().contains("permissions violation") {
            self.0.lock().unwrap().push(text);
        }
    }

    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    async fn eventually_any(&self) -> bool {
        for _ in 0..40 {
            if !self.all().is_empty() {
                return true;
            }

            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        false
    }
}

struct Login {
    client: async_nats::Client,
    violations: Violations,
}

struct SecureNats {
    _container: ContainerAsync<GenericImage>,
    url: String,
}

impl SecureNats {
    async fn start() -> Self {
        let mut image = GenericImage::new("nats", "2.15.2-alpine")
            .with_exposed_port(4222.tcp())
            .with_wait_for(WaitFor::message_on_stderr("Server is ready"))
            .with_copy_to("/etc/nats/nats.conf", test_configuration().into_bytes())
            .with_cmd(["--config=/etc/nats/nats.conf"])
            .with_startup_timeout(Duration::from_secs(300));

        for user in SERVICES {
            image = image.with_env_var(environment_name(user), password(user));
        }

        let container = image.start().await.expect("the secured NATS starts");
        let port = container.get_host_port_ipv4(4222.tcp()).await.unwrap();

        Self {
            _container: container,
            url: format!("127.0.0.1:{port}"),
        }
    }

    /// Logs in the way the service does: its user name, and the inbox prefix that
    /// `facepay-messaging` derives for it.
    async fn login(
        &self,
        user: &str,
    ) -> Login {
        let facepay = ConnectOptions::new(self.url.as_str())
            .auth(Some(NatsAuth::user_and_password(
                user,
                Secret::new(password(user)),
            )))
            .client_name(user);
        let violations = Violations::default();
        let sink = violations.clone();
        let mut options =
            async_nats::ConnectOptions::with_user_and_password(user.to_owned(), password(user))
                .event_callback(move |event| {
                    let sink = sink.clone();

                    async move { sink.record(event.to_string()) }
                });

        if let Some(prefix) = facepay.inbox_prefix().unwrap() {
            options = options.custom_inbox_prefix(prefix);
        }

        let client = options
            .connect(self.url.as_str())
            .await
            .unwrap_or_else(|error| panic!("{user} cannot log in: {error}"));

        Login { client, violations }
    }
}

/// Asks until the answer is `expected`. A subscription made through one connection becomes
/// visible to the others a moment after `subscribe` returns, so the first request may find no
/// responder; that is a readiness race of the test, not a permission problem.
async fn request_when_served(
    transport: &NatsTransport,
    subject: &str,
    payload: &'static str,
    expected: &str,
) -> String {
    for _ in 0..100 {
        match transport.request(subject, payload.into()).await {
            Ok(answer) if answer == expected => {
                return String::from_utf8_lossy(&answer).into_owned();
            }
            Ok(_) | Err(MessagingError::NoResponders { .. }) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(error) => panic!("{subject} failed: {error}"),
        }
    }

    panic!("{subject} was never answered with {expected}");
}

fn audit_event() -> AuditEvent {
    AuditEvent {
        envelope: Some(Envelope::new(&Uuid::new_v4().to_string(), "gateway")),
        kind: EventKind::Identification as i32,
        ..AuditEvent::default()
    }
}

#[tokio::test]
async fn every_service_completes_its_real_flow_under_its_permissions() {
    TestLogging::install("facepay-e2e-secure-nats");

    let nats = SecureNats::start().await;
    let gateway = nats.login("gateway").await;
    let identity = nats.login("identity-service").await;
    let audit = nats.login("audit-service").await;
    let adapter = nats.login("payment-adapter").await;
    let processor_options = async_nats::ConnectOptions::with_user_and_password(
        PROCESSOR.to_owned(),
        "test-password-bank-processor".to_owned(),
    );
    let processor = processor_options
        .connect(nats.url.as_str())
        .await
        .expect("the processor stand-in logs in");

    // The gateway's four key-value buckets, with the real stores.
    let nonces = KvNonceStore::open(gateway.client.clone(), Duration::from_secs(120))
        .await
        .expect("gateway opens the nonce bucket");
    let idempotency = KvIdempotencyStore::open(gateway.client.clone(), Duration::from_secs(3600))
        .await
        .expect("gateway opens the idempotency bucket");
    let decisions = KvDecisionStore::open(
        gateway.client.clone(),
        Duration::from_secs(60),
        Duration::from_secs(600),
    )
    .await
    .expect("gateway opens the decision buckets");

    assert!(nonces.claim("n-1").await.unwrap());
    assert!(!nonces.claim("n-1").await.unwrap());
    assert!(
        idempotency
            .remember("k-1", b"first".to_vec())
            .await
            .unwrap()
    );
    assert_eq!(
        idempotency.recall("k-1").await.unwrap().as_deref(),
        Some(&b"first"[..])
    );

    idempotency
        .replace("k-1", b"second".to_vec())
        .await
        .unwrap();

    assert_eq!(
        idempotency.recall("k-1").await.unwrap().as_deref(),
        Some(&b"second"[..])
    );

    idempotency.forget("k-1").await.unwrap();

    assert!(idempotency.recall("k-1").await.unwrap().is_none());
    assert!(
        idempotency
            .remember("k-1", b"third".to_vec())
            .await
            .unwrap()
    );
    assert!(decisions.issue("d-1", b"decision".to_vec()).await.unwrap());
    assert!(decisions.lookup("d-1").await.unwrap().is_some());
    assert!(matches!(
        decisions.consume("d-1", b"receipt".to_vec()).await.unwrap(),
        facepay_messaging::Consumption::Taken
    ));

    let outbox = KvOutboxStore::open(gateway.client.clone(), 1)
        .await
        .expect("gateway opens the audit outbox bucket");

    outbox.put("event-1", b"audit".to_vec()).await.unwrap();

    let page = outbox.pending(10).await.unwrap();

    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, "event-1");

    outbox.remove("event-1").await.unwrap();

    assert_eq!(outbox.pending(10).await.unwrap().total, 0);

    // Request-reply on a backend subject: the responder has no inbox grant at all.
    let identity_transport = NatsTransport::new(identity.client.clone());

    identity_transport
        .serve(
            Subject::IDENTIFY.name(),
            Arc::new(|payload| Box::pin(async move { payload })),
        )
        .await
        .expect("identity serves its subject");
    identity.client.flush().await.unwrap();

    let gateway_transport = NatsTransport::new(gateway.client.clone());
    let echoed =
        request_when_served(&gateway_transport, Subject::IDENTIFY.name(), "ping", "ping").await;

    assert_eq!(echoed, "ping");

    // Payments: gateway -> adapter -> processor -> adapter -> gateway.
    let adapter_transport = Arc::new(NatsTransport::new(adapter.client.clone()));
    let bank = Arc::clone(&adapter_transport);

    adapter_transport
        .serve(
            Subject::PAYMENT_SALE.name(),
            Arc::new(move |payload| {
                let bank = Arc::clone(&bank);

                Box::pin(async move {
                    bank.request("bank.payments.sale", payload)
                        .await
                        .unwrap_or_default()
                })
            }),
        )
        .await
        .expect("the adapter serves sales");
    adapter.client.flush().await.unwrap();

    let mut asked = processor.subscribe("bank.payments.sale").await.unwrap();
    let answering = processor.clone();

    tokio::spawn(async move {
        while let Some(request) = asked.next().await {
            if let Some(reply) = request.reply {
                answering
                    .publish(reply, "approved-by-processor".into())
                    .await
                    .expect("the processor answers");
            }
        }
    });
    processor.flush().await.unwrap();

    let sale = request_when_served(
        &gateway_transport,
        Subject::PAYMENT_SALE.name(),
        "sale",
        "approved-by-processor",
    )
    .await;

    assert_eq!(sale, "approved-by-processor");

    // The audit trail: stream creation, the durable consumer, acknowledged publishing.
    let audit_transport = NatsTransport::new(audit.client.clone());

    audit_transport
        .ensure_audit_stream()
        .await
        .expect("the audit service creates the stream");

    let directory = Arc::new(InMemoryDirectory::new());
    let (stop, signal) = ShutdownSignal::manual();
    let consumer = tokio::spawn(audit_service::run(
        audit.client.clone(),
        directory.clone(),
        signal,
    ));
    let bus = Bus::new(Arc::new(NatsTransport::new(gateway.client.clone())));

    bus.emit_acked(
        &Subject::AUDIT_EVENT,
        &Uuid::new_v4().to_string(),
        &audit_event(),
    )
    .await
    .expect("the gateway's audit event is acknowledged");

    for _ in 0..40 {
        if !directory.audit().is_empty() {
            break;
        }

        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    assert_eq!(directory.audit().len(), 1, "the audit service stored it");

    stop.fire();
    consumer.await.unwrap().unwrap();

    for (name, login) in [
        ("gateway", &gateway),
        ("identity-service", &identity),
        ("audit-service", &audit),
        ("payment-adapter", &adapter),
    ] {
        assert!(
            login.violations.all().is_empty(),
            "{name} was refused something it needs: {:?}",
            login.violations.all()
        );
    }
}

#[tokio::test]
async fn no_service_can_read_another_services_replies() {
    TestLogging::install("facepay-e2e-secure-nats");

    let nats = SecureNats::start().await;

    for user in SERVICES {
        let login = nats.login(user).await;
        let own = ConnectOptions::new(nats.url.as_str())
            .auth(Some(NatsAuth::user_and_password(
                user,
                Secret::new(password(user)),
            )))
            .inbox_prefix()
            .unwrap()
            .unwrap();

        assert_eq!(own, format!("_INBOX_{user}"));

        // The shared inbox of the old configuration and everything else is closed.
        for subject in ["_INBOX.>", "_INBOX.anything", ">", "_INBOX_>"] {
            let refused = nats.login(user).await;
            let _ = refused.client.subscribe(subject.to_owned()).await;
            let _ = refused.client.flush().await;

            assert!(
                refused.violations.eventually_any().await,
                "{user} may subscribe to {subject}"
            );
        }

        for other in SERVICES.iter().filter(|other| **other != user) {
            let refused = nats.login(user).await;
            let _ = refused.client.subscribe(format!("_INBOX_{other}.>")).await;
            let _ = refused.client.flush().await;

            assert!(
                refused.violations.eventually_any().await,
                "{user} may read the replies of {other}"
            );
        }

        // A requester may use its own inbox; a pure responder has none (`allow_responses`).
        let _own = login.client.subscribe(format!("{own}.>")).await.unwrap();

        login.client.flush().await.unwrap();

        if REQUESTERS.contains(&user) {
            tokio::time::sleep(Duration::from_millis(300)).await;

            assert!(
                login.violations.all().is_empty(),
                "{user} cannot use its own inbox: {:?}",
                login.violations.all()
            );
        } else {
            assert!(
                login.violations.eventually_any().await,
                "{user} is a responder and needs no inbox"
            );
        }
    }
}

#[tokio::test]
async fn an_eavesdropper_receives_no_reply_that_is_not_its_own() {
    TestLogging::install("facepay-e2e-secure-nats");

    let nats = SecureNats::start().await;
    let gateway = nats.login("gateway").await;
    let identity = nats.login("identity-service").await;
    let eavesdropper = nats.login("payment-adapter").await;
    let mut snooped = Vec::new();

    for subject in ["_INBOX_gateway.>", "_INBOX.>", ">"] {
        snooped.push(
            eavesdropper
                .client
                .subscribe(subject.to_owned())
                .await
                .unwrap(),
        );
    }

    eavesdropper.client.flush().await.unwrap();

    let identity_transport = NatsTransport::new(identity.client.clone());

    identity_transport
        .serve(
            Subject::IDENTIFY.name(),
            Arc::new(|_payload| Box::pin(async move { "secret reply".into() })),
        )
        .await
        .unwrap();
    identity.client.flush().await.unwrap();

    let answer = request_when_served(
        &NatsTransport::new(gateway.client.clone()),
        Subject::IDENTIFY.name(),
        "who",
        "secret reply",
    )
    .await;

    assert_eq!(answer, "secret reply");

    tokio::time::sleep(Duration::from_millis(500)).await;

    for mut subscription in snooped {
        let seen = tokio::time::timeout(Duration::from_millis(300), subscription.next()).await;

        assert!(seen.is_err(), "the eavesdropper saw a message: {seen:?}");
    }
}

#[tokio::test]
async fn only_the_payment_adapter_can_publish_the_bank_subjects() {
    TestLogging::install("facepay-e2e-secure-nats");

    let nats = SecureNats::start().await;
    let processor = async_nats::ConnectOptions::with_user_and_password(
        PROCESSOR.to_owned(),
        "test-password-bank-processor".to_owned(),
    )
    .connect(nats.url.as_str())
    .await
    .unwrap();
    let mut inbox = Vec::new();

    for subject in BANK_SUBJECTS {
        inbox.push(processor.subscribe(subject.to_owned()).await.unwrap());
    }

    processor.flush().await.unwrap();

    for user in [
        "gateway",
        "identity-service",
        "biometric-worker",
        "audit-service",
    ] {
        for subject in BANK_SUBJECTS {
            let login = nats.login(user).await;

            let _ = login
                .client
                .publish(subject.to_owned(), "forged".into())
                .await;
            let _ = login.client.flush().await;

            assert!(
                login.violations.eventually_any().await,
                "{user} may publish {subject}"
            );
        }
    }

    let adapter = nats.login("payment-adapter").await;

    for subject in BANK_SUBJECTS {
        adapter
            .client
            .publish(subject.to_owned(), "genuine".into())
            .await
            .unwrap();
    }

    adapter.client.flush().await.unwrap();

    for mut subscription in inbox {
        let message = tokio::time::timeout(Duration::from_secs(3), subscription.next())
            .await
            .expect("the adapter's message arrives")
            .expect("the subscription is open");

        assert_eq!(message.payload, "genuine");
        assert!(
            tokio::time::timeout(Duration::from_millis(300), subscription.next())
                .await
                .is_err(),
            "a forged message reached the processor"
        );
    }

    assert!(
        adapter.violations.all().is_empty(),
        "the adapter was refused its own subjects: {:?}",
        adapter.violations.all()
    );
}
