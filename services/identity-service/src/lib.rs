//! Who is this face? Enrollment, 1:N identification, revocation and erasure over the
//! PostgreSQL directory and the Qdrant vector index.

mod config;
mod engine;
pub mod launch;
mod metrics;
pub mod template_protection;

pub use config::ConfigError;
pub use config::IdentityConfig;
pub use engine::IdentityEngine;
use facepay_messaging::Handler;
use facepay_messaging::typed_handler;
use facepay_proto::Subject;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EnrollResponse;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_proto::facepay::identity::v1::IdentifyResponse;
use facepay_proto::facepay::identity::v1::RevokeResponse;
pub use metrics::IdentityMetrics;
use std::sync::Arc;
pub use template_protection::CancelableOrthogonalProtector;
pub use template_protection::NoopTemplateProtector;
pub use template_protection::TemplateProtectionConfig;
pub use template_protection::TemplateProtectionError;
pub use template_protection::TemplateProtector;
use tokio::task::JoinSet;

pub const SERVICE: &str = "identity-service";

/// Everything the service needs from its environment (`FACEPAY_IDENTITY_SERVICE__*`).
#[derive(Debug, serde::Deserialize)]
pub struct ServiceConfig {
    pub nats_url: String,
    pub database_url: facepay_platform::Secret,
    pub qdrant_url: String,
    /// Demand TLS on every link; without it the optional blocks below decide.
    #[serde(default)]
    pub require_tls: bool,
    /// CA and client certificate for NATS (`FACEPAY_IDENTITY_SERVICE__TLS__*`).
    #[serde(default)]
    pub tls: Option<facepay_platform::TlsClientConfig>,
    #[serde(default)]
    pub nats_auth: Option<facepay_messaging::NatsAuth>,
    /// CA and client certificate for PostgreSQL (`...__DATABASE_TLS__*`).
    #[serde(default)]
    pub database_tls: Option<facepay_platform::TlsClientConfig>,
    #[serde(default)]
    pub qdrant_api_key: Option<facepay_platform::Secret>,
    /// Optional ISO/IEC 24745 cancelable biometric template protection
    /// (`FACEPAY_IDENTITY_SERVICE__TEMPLATE_PROTECTION__*`).
    #[serde(default)]
    pub template_protection: Option<TemplateProtectionConfig>,
    #[serde(flatten)]
    pub identity: IdentityConfig,
}

/// Connects the stores and NATS, then answers identity requests until `shutdown`. Metrics go
/// to `registry`, served on the internal health listener.
pub async fn run(
    config: ServiceConfig,
    registry: facepay_platform::MetricsRegistry,
    shutdown: facepay_platform::ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if let Err(error) = config.identity.validate() {
        tracing::error!(
            setting = error.0,
            "identity settings refused, the service does not start"
        );

        return Err(error.into());
    }

    let transport = facepay_messaging::NatsTransport::new(
        facepay_messaging::connect_with(
            facepay_messaging::ConnectOptions::new(config.nats_url.as_str())
                .tls(config.tls.clone())
                .auth(config.nats_auth.clone())
                .require_tls(config.require_tls)
                .client_name(SERVICE),
        )
        .await?,
    )
    .with_metrics(facepay_messaging::DispatcherMetrics::new(&registry));
    let directory = facepay_store::PostgresDirectory::connect_with(
        config.database_url.expose(),
        &facepay_store::PostgresSecurity::new()
            .tls(config.database_tls.clone())
            .require_tls(config.require_tls),
    )
    .await?;
    let index = facepay_store::QdrantIndex::connect_with(
        &config.qdrant_url,
        &facepay_store::QdrantSecurity::new()
            .api_key(config.qdrant_api_key.clone())
            .require_tls(config.require_tls),
    )?;
    let mut engine = IdentityEngine::new(Arc::new(directory), Arc::new(index), config.identity)
        .with_metrics(IdentityMetrics::new(&registry));

    if let Some(protection) = &config.template_protection {
        let protector = CancelableOrthogonalProtector::from_key_file(
            &protection.key_file,
            &protection.key_version,
        )?;

        engine = engine.with_template_protector(Arc::new(protector));
        tracing::info!(
            key_version = %protection.key_version,
            "ISO/IEC 24745 cancelable biometric template protection enabled"
        );
    }

    let engine = Arc::new(engine);

    engine.prepare().await?;

    let mut handler_tasks = JoinSet::new();

    for (subject, handler) in handlers(&engine) {
        let subject_name = subject.name();
        let handle = transport.serve(subject_name, handler).await?;

        handler_tasks.spawn(async move { (subject_name, handle.await) });
    }

    tracing::info!("identity-service is serving");

    let handler_exit_error = await_shutdown_or_handler_exit(shutdown, &mut handler_tasks).await;

    handler_tasks.abort_all();

    if let Some(detail) = handler_exit_error {
        return Err(detail.into());
    }

    Ok(())
}

async fn await_shutdown_or_handler_exit(
    shutdown: facepay_platform::ShutdownSignal,
    handler_tasks: &mut JoinSet<(&'static str, Result<(), tokio::task::JoinError>)>,
) -> Option<String> {
    tokio::select! {
        () = shutdown.wait() => None,
        exited = handler_tasks.join_next() => {
            let detail = match exited {
                Some(Ok((subject, Ok(())))) => {
                    format!("NATS handler for `{subject}` exited unexpectedly")
                }
                Some(Ok((subject, Err(error)))) => {
                    format!("NATS handler for `{subject}` failed: {error}")
                }
                Some(Err(error)) => format!("NATS handler supervisor failed: {error}"),
                None => "all NATS handlers exited unexpectedly".to_owned(),
            };

            tracing::error!(
                detail = %detail,
                "stopping identity-service after unexpected handler exit"
            );

            Some(detail)
        }
    }
}

/// The subjects this service answers, with their handlers.
pub fn handlers(engine: &Arc<IdentityEngine>) -> Vec<(Subject, Handler)> {
    let rejected = Outcome::Rejected as i32;
    let identify = Arc::clone(engine);
    let enroll = Arc::clone(engine);
    let revoke = Arc::clone(engine);
    let erase = Arc::clone(engine);

    vec![
        (
            Subject::IDENTIFY,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&identify);

                    async move { engine.identify(request).await }
                },
                IdentifyResponse {
                    outcome: rejected,
                    ..IdentifyResponse::default()
                },
            ),
        ),
        (
            Subject::ENROLL,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&enroll);

                    async move { engine.enroll(request).await }
                },
                EnrollResponse {
                    outcome: rejected,
                    ..EnrollResponse::default()
                },
            ),
        ),
        (
            Subject::REVOKE,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&revoke);

                    async move { engine.revoke(request).await }
                },
                RevokeResponse {
                    outcome: rejected,
                    ..RevokeResponse::default()
                },
            ),
        ),
        (
            Subject::ERASE,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&erase);

                    async move { engine.erase(request).await }
                },
                EraseResponse {
                    outcome: rejected,
                    ..EraseResponse::default()
                },
            ),
        ),
    ]
}

#[cfg(test)]
mod tests;
