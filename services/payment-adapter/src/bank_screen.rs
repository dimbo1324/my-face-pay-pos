//! The bank screen: a read-only page that shows what the simulated bank sees, for the
//! presenter's laptop during a demo. It exists only with the `simulator` feature and only when
//! the simulator is the processor; it is never offered to a terminal, which must not see
//! balances.
//!
//! `GET /` is one self-contained HTML page (inline style and script, no external fetch) that
//! polls `GET /api/ledger`. The JSON carries the latest operations and the balances of their
//! payers. Payers and payments appear only as a short prefix of their pseudonymous ids; there
//! are no names and nothing biometric in the ledger to begin with. Other methods are refused.
//!
//! The screen answers only requests addressed to a loopback name (`127.0.0.1`, `localhost`,
//! `[::1]`, any port): a web page the presenter visits cannot rebind its own name to the
//! screen's address and read the ledger (DNS rebinding). Any other `Host` gets 421.

use crate::simulator::AccountSnapshot;
use crate::simulator::JournalEntry;
use crate::simulator::LedgerSnapshot;
use crate::simulator::LedgerView;
use crate::utc::UtcInstant;
use axum::Router;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use facepay_platform::ShutdownSignal;
use facepay_platform::loopback::LoopbackSecurity;
use facepay_store::Currency;
use facepay_store::PaymentReason;
use serde::Serialize;
use std::future::Ready;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::SystemTime;
use tokio::net::TcpListener;
use uuid::Uuid;

/// Operations the page shows, newest first.
const OPERATIONS: usize = 50;

/// Accounts the page shows: the payers of those operations, most recently active first.
const ACCOUNTS: usize = 10;

/// Hex digits of a pseudonymous id the page shows; enough to tell demo payers apart.
const ID_PREFIX: usize = 8;

const PAGE: &str = include_str!("bank_screen/page.html");

const PAGE_ROUTE: &str = "/";

const LEDGER_ROUTE: &str = "/api/ledger";

const CONTENT_TYPE_HTML: &str = "text/html; charset=utf-8";

const CONTENT_TYPE_JSON: &str = "application/json";

const DECIMAL_BASE: u64 = 10;

/// The page needs its own inline style and script and its own origin for the poll; nothing
/// else is allowed, so the page cannot reach any other host.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; \
     style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; \
     frame-ancestors 'none'";

/// The bank screen's listener, bound but not yet serving.
#[derive(Debug)]
pub struct BankScreen {
    listener: TcpListener,
    router: Router,
}

/// What `/api/ledger` answers.
#[derive(Debug, Serialize)]
struct ScreenView {
    generated_at: String,
    generated_at_text: String,
    journal_length: usize,
    operations: Vec<OperationView>,
    accounts: Vec<AccountView>,
}

#[derive(Debug, Serialize)]
struct OperationView {
    at: String,
    at_text: String,
    payment: String,
    payer: String,
    operation: &'static str,
    reason: Option<&'static str>,
    currency: &'static str,
    amount: String,
    balance_before: String,
    balance_after: String,
}

#[derive(Debug, Serialize)]
struct AccountView {
    payer: String,
    balances: Vec<BalanceView>,
}

#[derive(Debug, Serialize)]
struct BalanceView {
    currency: &'static str,
    amount: String,
}

impl BankScreen {
    /// Binds at once, so a taken or forbidden address stops the start. Must run inside the
    /// Tokio runtime.
    pub fn bind(
        address: SocketAddr,
        ledger: Arc<dyn LedgerView>,
    ) -> std::io::Result<Self> {
        let listener = std::net::TcpListener::bind(address)?;

        listener.set_nonblocking(true)?;

        let listener = TcpListener::from_std(listener)?;
        let security = LoopbackSecurity::new(CONTENT_SECURITY_POLICY);
        let router = Router::new()
            .route(PAGE_ROUTE, get(Self::page))
            .route(LEDGER_ROUTE, get(Self::ledger))
            .layer(axum::middleware::from_fn_with_state(
                security,
                LoopbackSecurity::guard_request,
            ))
            .with_state(ledger);

        Ok(Self { listener, router })
    }

    pub fn local_address(&self) -> Option<SocketAddr> {
        self.listener.local_addr().ok()
    }

    /// Serves until `shutdown`; a failure of the listener is logged and ends the screen only,
    /// never the payments.
    pub async fn serve(
        self,
        shutdown: ShutdownSignal,
    ) {
        let address = self.local_address();

        tracing::warn!(
            address = ?address,
            "bank screen is serving the SIMULATED ledger; for the presenter only, never a terminal"
        );

        match axum::serve(self.listener, self.router)
            .with_graceful_shutdown(shutdown.wait())
            .await
        {
            Ok(()) => tracing::info!(address = ?address, "bank screen stopped"),
            Err(error) => tracing::error!(address = ?address, %error, "bank screen failed"),
        }
    }

    #[tracing::instrument(skip_all, fields(route = PAGE_ROUTE))]
    fn page() -> Ready<Response> {
        tracing::debug!(bytes = PAGE.len(), "bank screen page served");

        std::future::ready(Self::respond(
            StatusCode::OK,
            CONTENT_TYPE_HTML,
            PAGE.to_owned(),
        ))
    }

    #[tracing::instrument(skip_all, fields(route = LEDGER_ROUTE))]
    fn ledger(State(ledger): State<Arc<dyn LedgerView>>) -> Ready<Response> {
        let Some(snapshot) = ledger.snapshot(OPERATIONS, ACCOUNTS) else {
            tracing::warn!("the ledger is unusable; the bank screen answers 503");

            return std::future::ready(StatusCode::SERVICE_UNAVAILABLE.into_response());
        };
        let response = match serde_json::to_string(&ScreenView::new(&snapshot, SystemTime::now())) {
            Ok(body) => {
                tracing::debug!(
                    bytes = body.len(),
                    operations = snapshot.operations.len(),
                    accounts = snapshot.accounts.len(),
                    "bank screen ledger served"
                );

                Self::respond(StatusCode::OK, CONTENT_TYPE_JSON, body)
            }
            Err(error) => {
                tracing::error!(%error, "the bank screen ledger could not be rendered");

                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        };

        std::future::ready(response)
    }

    fn respond(
        status: StatusCode,
        content_type: &'static str,
        body: String,
    ) -> Response {
        let mut response = (status, body).into_response();

        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));

        response
    }
}

impl ScreenView {
    fn new(
        snapshot: &LedgerSnapshot,
        now: SystemTime,
    ) -> Self {
        let now = UtcInstant::new(now);

        Self {
            generated_at: now.rfc3339(),
            generated_at_text: now.readable(),
            journal_length: snapshot.journal_length,
            operations: snapshot.operations.iter().map(OperationView::new).collect(),
            accounts: snapshot.accounts.iter().map(AccountView::new).collect(),
        }
    }

    /// The first hex digits of a pseudonymous id: the page never shows a whole one.
    fn prefix(id: Uuid) -> String {
        let mut text = id.simple().to_string();

        text.truncate(ID_PREFIX);

        text
    }

    /// Minor units as a plain decimal in the currency's digits (`125000`, UYU → `1250.00`); the
    /// page adds the separators of its language.
    fn decimal(
        minor: i64,
        currency: Currency,
    ) -> String {
        let digits = usize::from(currency.minor_digits());
        let sign = if minor < 0 { "-" } else { "" };
        let magnitude = minor.unsigned_abs();

        if digits == 0 {
            return format!("{sign}{magnitude}");
        }

        let scale = DECIMAL_BASE.pow(u32::from(currency.minor_digits()));

        format!("{sign}{}.{:0digits$}", magnitude / scale, magnitude % scale)
    }
}

impl OperationView {
    fn new(entry: &JournalEntry) -> Self {
        let at = UtcInstant::new(entry.at);

        Self {
            at: at.rfc3339(),
            at_text: at.readable(),
            payment: ScreenView::prefix(entry.payment_id),
            payer: ScreenView::prefix(entry.payer),
            operation: entry.operation.name(),
            reason: entry.operation.reason().map(PaymentReason::as_str),
            currency: entry.currency.code(),
            amount: ScreenView::decimal(entry.amount_minor, entry.currency),
            balance_before: ScreenView::decimal(entry.balance_before_minor, entry.currency),
            balance_after: ScreenView::decimal(entry.balance_after_minor, entry.currency),
        }
    }
}

impl AccountView {
    fn new(account: &AccountSnapshot) -> Self {
        Self {
            payer: ScreenView::prefix(account.payer),
            balances: account
                .balances
                .iter()
                .map(|(currency, minor)| BalanceView {
                    currency: currency.code(),
                    amount: ScreenView::decimal(*minor, *currency),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests;
