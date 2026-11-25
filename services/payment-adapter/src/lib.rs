//! Pays for what a face identified. Turns a sale, a void or a status question from the
//! gateway into a call to the payment processor, with idempotency, a stored state machine
//! and one rule above the others: anything that is not an explicit approval is not an
//! approval, and an unknown outcome stays unknown.

#[cfg(all(feature = "simulator", not(debug_assertions)))]
compile_error!(
    "the `simulator` feature answers payments without a bank and is allowed in debug builds only"
);

mod bank;
#[cfg(feature = "simulator")]
mod bank_screen;
mod clock;
mod config;
mod engine;
pub mod launch;
mod metrics;
#[cfg(test)]
mod processing_tests;
mod processor;
mod reconciler;
#[cfg(test)]
mod reconciler_tests;

#[cfg(test)]
mod engine_tests;
#[cfg(feature = "simulator")]
mod simulator;
#[cfg(feature = "simulator")]
mod utc;
mod validation;
mod wire;

pub use bank::NatsBankProcessor;
#[cfg(feature = "simulator")]
pub use bank_screen::BankScreen;
pub use clock::Clock;
pub use clock::SystemClock;
pub use config::BankConfig;
pub use config::ConfigError;
pub use config::ProcessorMode;
pub use config::ReconcilerConfig;
pub use config::ServiceConfig;
pub use config::SimulatorConfig;
pub use engine::PaymentEngine;
use facepay_messaging::Handler;
use facepay_messaging::Transport;
use facepay_messaging::typed_handler;
use facepay_platform::ShutdownSignal;
use facepay_proto::Subject;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::payments::v1::DeclineReason;
use facepay_proto::facepay::payments::v1::SaleResponse;
use facepay_proto::facepay::payments::v1::StatusResponse;
use facepay_proto::facepay::payments::v1::VoidResponse;
use facepay_store::PaymentStore;
pub use metrics::MeteredProcessor;
pub use metrics::PaymentMetrics;
pub use metrics::StuckPaymentMonitor;
pub use processor::PaymentProcessor;
pub use processor::Resolution;
pub use processor::ReversalOrder;
pub use processor::ReversalVerdict;
pub use processor::SaleOrder;
pub use processor::SaleVerdict;
pub use processor::Stan;
pub use processor::StatusQuery;
pub use processor::StatusVerdict;
pub use processor::Trace;
pub use processor::VoidOrder;
pub use processor::VoidVerdict;
pub use reconciler::PaymentReconciler;
pub use reconciler::ReconcileReport;
pub use reconciler::ReconcilerTotals;
#[cfg(feature = "simulator")]
pub use simulator::SIMULATED_PREFIX;
#[cfg(feature = "simulator")]
pub use simulator::SimulatedProcessor;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio::task::JoinSet;

pub const SERVICE: &str = "payment-adapter";

/// How much longer the transport waits than the bank timeout of one call, so that the
/// configured bank timeout, which the processor enforces itself, is the one that decides.
const BANK_TIMEOUT_MARGIN: std::time::Duration = std::time::Duration::from_secs(1);

/// The processor the configuration asks for and, when the simulator is the processor and its
/// screen is configured, the bank screen showing that simulator's ledger.
#[derive(Debug)]
pub struct Processing {
    processor: Arc<dyn PaymentProcessor>,
    #[cfg(feature = "simulator")]
    screen: Option<(SocketAddr, Arc<SimulatedProcessor>)>,
}

impl Processing {
    pub fn processor(&self) -> Arc<dyn PaymentProcessor> {
        Arc::clone(&self.processor)
    }

    /// Whether [`Processing::start_screen`] would open a listener.
    #[cfg(feature = "simulator")]
    pub fn serves_screen(&self) -> bool {
        self.screen.is_some()
    }

    /// Whether [`Processing::start_screen`] would open a listener: never without the
    /// simulator.
    #[cfg(not(feature = "simulator"))]
    pub fn serves_screen(&self) -> bool {
        false
    }

    /// Binds the bank screen and serves it until `shutdown`; nothing (`None`) unless the
    /// simulator is the processor and the screen's address is configured. A bind failure stops
    /// the start: the operator asked for the screen.
    pub fn start_screen(
        &self,
        shutdown: ShutdownSignal,
    ) -> std::io::Result<Option<JoinHandle<()>>> {
        #[cfg(feature = "simulator")]
        if let Some((address, ledger)) = &self.screen {
            let ledger: Arc<dyn simulator::LedgerView> = ledger.clone();
            let screen = BankScreen::bind(*address, ledger)?;

            return Ok(Some(tokio::spawn(screen.serve(shutdown))));
        }

        drop(shutdown);

        Ok(None)
    }
}

impl ServiceConfig {
    /// The processor the configuration asks for, or why it cannot be had.
    pub fn processing(
        &self,
        transport: Arc<dyn Transport>,
    ) -> Result<Processing, ConfigError> {
        let screen_address = self.bank_screen_address();

        match self.processor_mode {
            ProcessorMode::Bank => {
                let bank = self.bank.clone().ok_or(ConfigError::BankSectionMissing)?;

                bank.validate()?;

                Ok(Processing {
                    processor: Arc::new(NatsBankProcessor::new(transport, bank)),
                    #[cfg(feature = "simulator")]
                    screen: None,
                })
            }
            #[cfg(feature = "simulator")]
            ProcessorMode::Simulator => {
                self.simulator.validate()?;
                tracing::warn!("SIMULATED payments: no money moves and no bank is asked");

                let simulator = Arc::new(SimulatedProcessor::new(self.simulator.clone()));

                Ok(Processing {
                    processor: Arc::clone(&simulator) as Arc<dyn PaymentProcessor>,
                    screen: screen_address.map(|address| (address, simulator)),
                })
            }
            #[cfg(not(feature = "simulator"))]
            ProcessorMode::Simulator => {
                let _ = screen_address;

                Err(ConfigError::SimulatorNotCompiled)
            }
        }
    }

    /// Where the bank screen listens: only with the simulator compiled in, chosen as the
    /// processor, and an address configured. Anything else serves nothing; an address set
    /// for another processor is reported and ignored.
    pub fn bank_screen_address(&self) -> Option<SocketAddr> {
        let address = self.simulator.screen_bind_address?;

        if cfg!(feature = "simulator") && self.processor_mode == ProcessorMode::Simulator {
            return Some(address);
        }

        tracing::warn!(
            %address,
            mode = ?self.processor_mode,
            "the bank screen address is ignored: the screen exists only with the simulator"
        );

        None
    }
}

impl ServiceConfig {
    fn bank_for_validation(&self) -> Option<&BankConfig> {
        match self.processor_mode {
            ProcessorMode::Bank => self.bank.as_ref(),
            ProcessorMode::Simulator => None,
        }
    }

    /// The reconciler the configuration asks for: `None` while it is switched off, which it
    /// is unless an operator enabled it. The settings are checked either way.
    pub fn build_reconciler(
        &self,
        engine: &Arc<PaymentEngine>,
        store: &Arc<dyn PaymentStore>,
        metrics: &PaymentMetrics,
    ) -> Result<Option<Arc<PaymentReconciler>>, ConfigError> {
        self.reconciler
            .validate_against(self.bank_for_validation())?;

        if !self.reconciler.enabled {
            tracing::info!(
                "payment reconciler is off; unresolved payments are settled only on request"
            );

            return Ok(None);
        }

        Ok(Some(Arc::new(
            PaymentReconciler::new(
                Arc::clone(engine),
                Arc::clone(store),
                Arc::new(SystemClock),
                self.reconciler.clone(),
            )
            .with_metrics(metrics.clone()),
        )))
    }
}

/// Connects the store and NATS, then answers payment requests until `shutdown`. Metrics go
/// to `registry`, served on the internal health listener.
pub async fn run(
    config: ServiceConfig,
    registry: facepay_platform::MetricsRegistry,
    shutdown: ShutdownSignal,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    config
        .reconciler
        .validate_against(config.bank_for_validation())?;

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
    let transport = match (config.processor_mode, &config.bank) {
        (ProcessorMode::Bank, Some(bank)) => {
            bank.validate()?;

            transport.with_request_timeout(bank.longest_timeout() + BANK_TIMEOUT_MARGIN)
        }
        _ => transport,
    };
    let metrics = PaymentMetrics::new(&registry);
    let processing = config.processing(Arc::new(transport.clone()))?;
    let processor: Arc<dyn PaymentProcessor> = Arc::new(MeteredProcessor::new(
        processing.processor(),
        metrics.clone(),
    ));
    let store = facepay_store::PostgresDirectory::connect_with(
        config.database_url.expose(),
        &facepay_store::PostgresSecurity::new()
            .tls(config.database_tls.clone())
            .require_tls(config.require_tls),
    )
    .await?;
    let store: Arc<dyn PaymentStore> = Arc::new(store);
    let engine =
        Arc::new(PaymentEngine::new(Arc::clone(&store), processor).with_metrics(metrics.clone()));
    let reconciler = config.build_reconciler(&engine, &store, &metrics)?;
    let monitor = StuckPaymentMonitor::new(
        Arc::clone(&store),
        Arc::new(SystemClock),
        metrics,
        config.reconciler.grace_secs,
    );

    let mut handler_tasks = JoinSet::new();

    for (subject, handler) in handlers(&engine) {
        let subject_name = subject.name();
        let handle = transport.serve(subject_name, handler).await?;

        handler_tasks.spawn(async move { (subject_name, handle.await) });
    }

    let (stop_trigger, local_shutdown) = ShutdownSignal::manual();
    let screen = processing.start_screen(local_shutdown.clone())?;

    let reconciling = reconciler.map(|reconciler| {
        let shutdown = local_shutdown.clone();

        tokio::spawn(async move { reconciler.run(shutdown).await })
    });

    let monitoring = {
        let shutdown = local_shutdown.clone();

        tokio::spawn(async move { monitor.run(shutdown).await })
    };

    tracing::info!(mode = ?config.processor_mode, "payment-adapter is serving");

    let handler_exit_error = await_shutdown_or_handler_exit(shutdown, &mut handler_tasks).await;

    stop_trigger.fire();
    handler_tasks.abort_all();

    await_background_tasks(monitoring, reconciling, screen).await;

    if let Some(detail) = handler_exit_error {
        return Err(detail.into());
    }

    Ok(())
}

async fn await_shutdown_or_handler_exit(
    shutdown: ShutdownSignal,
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

            tracing::error!(detail = %detail, "stopping payment-adapter after unexpected handler exit");

            Some(detail)
        }
    }
}

async fn await_background_tasks(
    monitoring: JoinHandle<()>,
    reconciling: Option<JoinHandle<()>>,
    screen: Option<JoinHandle<()>>,
) {
    if let Err(error) = monitoring.await {
        tracing::error!(%error, "stuck payment monitor task failed");
    }

    if let Some(task) = reconciling
        && let Err(error) = task.await
    {
        tracing::error!(%error, "payment reconciler task failed");
    }

    if let Some(task) = screen
        && let Err(error) = task.await
    {
        tracing::error!(%error, "bank screen task failed");
    }
}

/// The subjects this service answers, with their handlers. A request that is not valid
/// protobuf is answered with a refusal that is not an approval.
pub fn handlers(engine: &Arc<PaymentEngine>) -> Vec<(Subject, Handler)> {
    let rejected = Outcome::Rejected as i32;
    let sale = Arc::clone(engine);
    let void = Arc::clone(engine);
    let status = Arc::clone(engine);

    vec![
        (
            Subject::PAYMENT_SALE,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&sale);

                    async move { engine.sale(request).await }
                },
                SaleResponse {
                    outcome: rejected,
                    reason: DeclineReason::InvalidRequest as i32,
                    ..SaleResponse::default()
                },
            ),
        ),
        (
            Subject::PAYMENT_VOID,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&void);

                    async move { engine.void(request).await }
                },
                VoidResponse {
                    outcome: rejected,
                    ..VoidResponse::default()
                },
            ),
        ),
        (
            Subject::PAYMENT_STATUS,
            typed_handler(
                move |request| {
                    let engine = Arc::clone(&status);

                    async move { engine.status(request).await }
                },
                StatusResponse {
                    outcome: rejected,
                    ..StatusResponse::default()
                },
            ),
        ),
    ]
}
