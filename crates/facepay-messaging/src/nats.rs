use crate::ConnectOptions;
use crate::Handler;
use crate::MessagingError;
use crate::Transport;
use crate::bounded::BoundedDispatcher;
use crate::bounded::DEFAULT_MAX_CONCURRENT_HANDLERS;
use crate::metrics::DispatcherMetrics;
use crate::options::redact_url;
use async_nats::jetstream;
use async_nats::jetstream::context::PublishErrorKind;
use async_nats::jetstream::stream;
use async_trait::async_trait;
use bytes::Bytes;
use facepay_proto::JetStreamStream;
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

const ACK_TIMEOUT: Duration = Duration::from_secs(5);

/// How long JetStream remembers message ids of the audit stream. A retry after a lost
/// acknowledgement arrives within seconds; an hour leaves room for a restarted gateway
/// replaying its pending events without ever storing one twice.
const AUDIT_DUPLICATE_WINDOW: Duration = Duration::from_secs(3600);

const MAX_STREAM_REPLICAS: usize = 5;

/// Connects to NATS without TLS or credentials: for local development. Services that talk
/// to a secured server use [`connect_with`].
pub async fn connect(url: &str) -> Result<async_nats::Client, MessagingError> {
    async_nats::ConnectOptions::new()
        .request_timeout(None)
        .connect(url)
        .await
        .map_err(|error| MessagingError::Connect {
            url: redact_url(url),
            reason: error.to_string(),
        })
}

/// Connects to NATS with the TLS, client certificate and credentials of `options`. The
/// options are validated first (files readable, URL free of credentials, credentials only
/// over an encrypted link); the connection fails rather than fall back to plain text when
/// TLS is demanded. Userinfo, passwords and creds-file content never reach a log.
#[tracing::instrument(
    skip_all,
    fields(url = %options.redacted_url(), tls = options.tls_enforced(), auth = options.auth_kind())
)]
pub async fn connect_with(options: ConnectOptions) -> Result<async_nats::Client, MessagingError> {
    options.validate()?;

    // Every link of the project uses ring. When another dependency also compiles aws-lc-rs into
    // rustls, rustls cannot choose a provider on its own and would panic on the first TLS
    // handshake. An error here only means a provider is already installed.
    let _ = async_nats::rustls::crypto::ring::default_provider().install_default();

    // The client would cut every request short at its own 10 s default, and the transport's
    // timeout can only shorten that, never lengthen it. `NatsTransport` is the single owner
    // of the request timeout, so the client's is switched off.
    let mut nats = async_nats::ConnectOptions::new()
        .request_timeout(None)
        .event_callback(|event| async move {
            tracing::info!(%event, "NATS connection event");
        });

    if let Some(name) = &options.client_name {
        nats = nats.name(name);
    }

    if let Some(prefix) = options.inbox_prefix()? {
        nats = nats.custom_inbox_prefix(prefix);
    }

    if options.tls_enforced() {
        nats = nats.require_tls(true);
    }

    if let Some(tls) = &options.tls {
        nats = nats.add_root_certificates(tls.ca_file.clone());

        if let Some((certificate, key)) = tls.client_identity() {
            nats = nats.add_client_certificate(certificate.to_owned(), key.to_owned());
        }
    }

    if let Some(auth) = &options.auth {
        nats = match (&auth.user, &auth.password, &auth.creds_file) {
            (_, _, Some(path)) => {
                nats.credentials_file(path)
                    .await
                    .map_err(|error| MessagingError::Options {
                        reason: format!(
                            "NATS credentials file {} is unusable ({})",
                            path.display(),
                            error.kind()
                        ),
                    })?
            }
            (Some(user), Some(password), None) => {
                nats.user_and_password(user.clone(), password.expose().to_owned())
            }
            _ => nats,
        };
    }

    let client =
        nats.connect(options.url.as_str())
            .await
            .map_err(|error| MessagingError::Connect {
                url: options.redacted_url(),
                reason: error.to_string(),
            })?;

    tracing::info!("connected to NATS");

    Ok(client)
}

/// [`Transport`] over a NATS connection, plus the service side of request-reply.
#[derive(Clone)]
pub struct NatsTransport {
    client: async_nats::Client,
    jetstream: jetstream::Context,
    ack_timeout: Duration,
    request_timeout: Duration,
    max_concurrent_handlers: usize,
    dispatcher_metrics: DispatcherMetrics,
}

impl std::fmt::Debug for NatsTransport {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("NatsTransport")
    }
}

impl NatsTransport {
    pub fn new(client: async_nats::Client) -> Self {
        Self {
            jetstream: Self::jetstream_context(&client, ACK_TIMEOUT),
            client,
            ack_timeout: ACK_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            max_concurrent_handlers: DEFAULT_MAX_CONCURRENT_HANDLERS,
            dispatcher_metrics: DispatcherMetrics::detached(),
        }
    }

    /// Reports the dispatch loops of [`Self::serve`] (handlers in flight, saturation) into
    /// `metrics`; without it they are counted but not exported.
    #[must_use]
    pub fn with_metrics(
        mut self,
        metrics: DispatcherMetrics,
    ) -> Self {
        self.dispatcher_metrics = metrics;
        self
    }

    /// Changes how many handlers [`Self::serve`] runs at once per served subject (256 by
    /// default; at least 1). Over the limit the loop stops reading, so further requests wait
    /// in the subscription and their requesters time out instead of the service growing
    /// without bound.
    #[must_use]
    pub fn with_max_concurrent_handlers(
        mut self,
        limit: usize,
    ) -> Self {
        self.max_concurrent_handlers = limit.max(1);
        self
    }

    /// Changes how long [`Transport::request`] waits for the reply (5 s by default). A caller
    /// whose peer legitimately works longer, such as the payment adapter waiting for a bank,
    /// needs a transport with a timeout above the peer's own.
    #[must_use]
    pub fn with_request_timeout(
        mut self,
        timeout: Duration,
    ) -> Self {
        self.request_timeout = timeout;
        self
    }

    /// Changes how long [`Transport::publish_acked`] waits for the acknowledgement.
    #[must_use]
    pub fn with_ack_timeout(
        mut self,
        timeout: Duration,
    ) -> Self {
        self.jetstream = Self::jetstream_context(&self.client, timeout);
        self.ack_timeout = timeout;
        self
    }

    fn jetstream_context(
        client: &async_nats::Client,
        timeout: Duration,
    ) -> jetstream::Context {
        jetstream::ContextBuilder::new()
            .timeout(timeout)
            .build(client.clone())
    }

    pub fn client(&self) -> &async_nats::Client {
        &self.client
    }

    /// Makes sure the audit stream exists, so events published before the audit service
    /// starts are kept. The stream is single-replica; see
    /// [`Self::ensure_audit_stream_with_replicas`] for a NATS cluster.
    pub async fn ensure_audit_stream(&self) -> Result<(), MessagingError> {
        self.ensure_audit_stream_with_replicas(1).await
    }

    /// Creates the audit stream when it is missing: file storage, limits retention by age
    /// (the audit retention), a one-hour duplicate window for `Nats-Msg-Id` deduplication,
    /// and no deleting or purging of single messages, so the trail is append-only. An
    /// existing stream is left as it is; changing its settings is a deliberate operator
    /// step. `replicas` is 1 on a single server and 3 on a three-node cluster.
    #[tracing::instrument(skip_all, fields(replicas = replicas))]
    pub async fn ensure_audit_stream_with_replicas(
        &self,
        replicas: usize,
    ) -> Result<(), MessagingError> {
        if replicas == 0 || replicas > MAX_STREAM_REPLICAS {
            return Err(MessagingError::JetStream(format!(
                "audit stream replicas must be 1..={MAX_STREAM_REPLICAS}"
            )));
        }

        let audit = JetStreamStream::AUDIT;

        self.jetstream
            .get_or_create_stream(stream::Config {
                name: audit.name().to_owned(),
                subjects: vec![audit.subject_filter().to_owned()],
                retention: stream::RetentionPolicy::Limits,
                storage: stream::StorageType::File,
                max_age: Duration::from_secs(u64::from(audit.retention_days()) * 86_400),
                duplicate_window: AUDIT_DUPLICATE_WINDOW,
                num_replicas: replicas,
                deny_delete: true,
                deny_purge: true,
                ..stream::Config::default()
            })
            .await
            .map(|_| ())
            .map_err(|error| MessagingError::JetStream(error.to_string()))
    }

    /// Serves `subject` until the subscription ends: every request is answered by
    /// `handler`, concurrently but never more than the configured number at once (see
    /// [`Self::with_max_concurrent_handlers`]).
    pub async fn serve(
        &self,
        subject: &str,
        handler: Handler,
    ) -> Result<tokio::task::JoinHandle<()>, MessagingError> {
        let subscription = self
            .client
            .subscribe(subject.to_owned())
            .await
            .map_err(|error| MessagingError::JetStream(error.to_string()))?;
        let client = self.client.clone();
        let subject = subject.to_owned();
        let dispatcher = BoundedDispatcher::new(
            self.max_concurrent_handlers,
            self.dispatcher_metrics.clone(),
        );

        Ok(tokio::spawn(async move {
            dispatcher
                .run(&subject, subscription, |message| {
                    let handler = Arc::clone(&handler);
                    let client = client.clone();

                    async move {
                        let Some(reply) = message.reply else {
                            tracing::warn!("request without a reply subject ignored");

                            return;
                        };
                        let answer = handler(message.payload).await;

                        if let Err(error) = client.publish(reply, answer).await {
                            tracing::error!(%error, "reply could not be published");
                        }
                    }
                })
                .await;
        }))
    }
}

#[async_trait]
impl Transport for NatsTransport {
    async fn request(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<Bytes, MessagingError> {
        let request = self.client.request(subject.to_owned(), payload);

        match tokio::time::timeout(self.request_timeout, request).await {
            Ok(Ok(message)) => Ok(message.payload),
            Ok(Err(error)) if error.kind() == async_nats::RequestErrorKind::NoResponders => {
                Err(MessagingError::NoResponders {
                    subject: subject.to_owned(),
                })
            }
            Ok(Err(error)) => Err(MessagingError::Request {
                subject: subject.to_owned(),
                reason: error.to_string(),
            }),
            Err(_) => Err(MessagingError::Request {
                subject: subject.to_owned(),
                reason: "timed out".to_owned(),
            }),
        }
    }

    async fn publish(
        &self,
        subject: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError> {
        self.client
            .publish(subject.to_owned(), payload)
            .await
            .map_err(|error| MessagingError::Publish {
                subject: subject.to_owned(),
                reason: error.to_string(),
            })
    }

    async fn publish_acked(
        &self,
        subject: &str,
        message_id: &str,
        payload: Bytes,
    ) -> Result<(), MessagingError> {
        let mut headers = async_nats::HeaderMap::new();

        headers.insert(async_nats::header::NATS_MESSAGE_ID, message_id);

        let publish = async {
            self.jetstream
                .publish_with_headers(subject.to_owned(), headers, payload)
                .await?
                .await
        };
        let timed_out = || MessagingError::AckTimeout {
            subject: subject.to_owned(),
        };

        match tokio::time::timeout(self.ack_timeout, publish).await {
            Err(_) => Err(timed_out()),
            Ok(Ok(ack)) => {
                if ack.duplicate {
                    tracing::info!(
                        subject,
                        "duplicate publish acknowledged without a second copy"
                    );
                }

                Ok(())
            }
            Ok(Err(error)) if error.kind() == PublishErrorKind::TimedOut => Err(timed_out()),
            Ok(Err(error)) => Err(MessagingError::NotAcknowledged {
                subject: subject.to_owned(),
                reason: error.to_string(),
            }),
        }
    }
}
