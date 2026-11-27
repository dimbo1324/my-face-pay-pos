//! The approximate amount in other currencies on the terminal (D-48): the gateway serves a table
//! of exchange rates to authenticated terminals, which show "≈ 41,20 USD · 37,90 EUR" under the
//! amount being entered.
//!
//! The rates only inform the customer; no amount, payment or decision depends on them, and the
//! terminal says "approximately", names the source and the time. The real rate is the card
//! issuer's.
//!
//! Where the rates come from is behind [`RateSource`]: [`HttpRateSource`] asks a free internet API
//! (`exchange_rates_live.rs`), [`FileRateSource`] reads a JSON file someone keeps current. Every
//! table read is checked and kept as the value of its day (`exchange_rates_history.rs`). The
//! answer falls back in order: the live table while it is fresh, else the average of the last 30
//! days, else reference values built into the code; it says which (`kind`).
//!
//! The whole feature is this module, `exchange_rates_live.rs`, `exchange_rates_history.rs`, their
//! tests, one optional settings block (`FACEPAY_GATEWAY__EXCHANGE_RATES__*`, absent means off and
//! the route does not exist), one line in the router and one in the metrics;
//! `docs/architecture/payments.md`, "Exchange-rate hint", lists every place to remove it.

use crate::GatewayService;
pub use crate::exchange_rates_config::ExchangeRatesConfig;
use crate::exchange_rates_history::HISTORY_DAYS;
use crate::exchange_rates_history::RateHistory;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use crate::service::ClientCertFingerprint;
use crate::shared::elapsed_ms;
use axum::Extension;
use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use serde::Deserialize;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tokio::time::Instant;

/// The path terminals ask.
pub(crate) const ROUTE: &str = "/api/v1/exchange-rates";

/// How often a file is read again; between reads the table is served from memory.
pub(crate) const FILE_RELOAD_EVERY: Duration = Duration::from_secs(60);

/// How long reference values may be shown after they were last served.
const REFERENCE_VALIDITY: time::Duration = time::Duration::days(1);

/// A table dated this far ahead of the gateway's clock is refused: a wrong clock or a wrong file.
const FUTURE_SKEW: time::Duration = time::Duration::minutes(5);

/// Rates in one table, at most.
pub(crate) const MAX_RATES: usize = 16;

/// Length of an ISO 4217 currency code.
const CURRENCY_CODE_LEN: usize = 3;

/// Characters in the name of the source, at most.
const MAX_SOURCE_CHARS: usize = 64;

/// Digits before and after the decimal point of a rate, at most.
const MAX_INTEGER_DIGITS: usize = 15;
const MAX_FRACTION_DIGITS: usize = 10;

/// Why a rate table was not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RateError {
    #[error("the rate table cannot be read: {0}")]
    Unreadable(String),
    #[error("the rate table is not the expected JSON: {0}")]
    Malformed(String),
    #[error("the rate table breaks a rule: {0}")]
    Invalid(&'static str),
}

/// What kind of values a table holds; the terminal labels each differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RateKind {
    /// Read from the source and fresh.
    Live,
    /// The mean of the daily values of the last 30 days.
    Average,
    /// Built into the code: shown only when nothing else is known.
    Reference,
}

/// One rate: how many units of the base currency one unit of `currency` costs, as the decimal
/// text it was given in (never a float on the wire; the terminal computes with exact decimals).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rate {
    pub(crate) currency: String,
    pub(crate) rate: String,
}

/// A checked rate table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RateTable {
    base: String,
    source: String,
    as_of: OffsetDateTime,
    rates: Vec<Rate>,
    kind: RateKind,
}

/// The file as written by the operator or a feed.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TableFile {
    source: String,
    as_of: String,
    base: String,
    rates: Vec<Rate>,
}

/// The answer to a terminal (`ExchangeRates` in `contracts/openapi/terminal-v1.yaml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RatesJson {
    pub(crate) base: String,
    pub(crate) source: String,
    pub(crate) kind: RateKind,
    pub(crate) as_of: String,
    /// After this moment the terminal stops showing the rates, even if it cannot ask again.
    pub(crate) valid_until: String,
    pub(crate) rates: Vec<Rate>,
}

impl RateTable {
    /// A table that keeps the rules: a three-letter base, a named source, and one to sixteen rates
    /// of distinct three-letter currencies other than the base, each a positive decimal.
    pub(crate) fn new(
        base: &str,
        source: &str,
        as_of: OffsetDateTime,
        rates: Vec<Rate>,
        kind: RateKind,
    ) -> Result<Self, RateError> {
        if !is_currency_code(base) {
            return Err(RateError::Invalid(
                "base is not a three-letter currency code",
            ));
        }

        let source = source.trim();

        if source.is_empty()
            || source.chars().count() > MAX_SOURCE_CHARS
            || source.chars().any(char::is_control)
        {
            return Err(RateError::Invalid(
                "source must name where the rates come from",
            ));
        }

        if rates.is_empty() || rates.len() > MAX_RATES {
            return Err(RateError::Invalid("a table holds one to sixteen rates"));
        }

        for (index, rate) in rates.iter().enumerate() {
            if !is_currency_code(&rate.currency) {
                return Err(RateError::Invalid("a currency is not a three-letter code"));
            }

            if rate.currency == base {
                return Err(RateError::Invalid(
                    "the base currency has no rate of its own",
                ));
            }

            if rates[..index]
                .iter()
                .any(|earlier| earlier.currency == rate.currency)
            {
                return Err(RateError::Invalid("a currency is listed twice"));
            }

            if !is_positive_decimal(&rate.rate) {
                return Err(RateError::Invalid("a rate is not a positive decimal"));
            }
        }

        Ok(Self {
            base: base.to_owned(),
            source: source.to_owned(),
            as_of,
            rates,
            kind,
        })
    }

    /// Reads and checks a table file at `now`: the rules of [`RateTable::new`] and a time in RFC
    /// 3339 not ahead of `now` by more than five minutes.
    pub(crate) fn parse(
        text: &str,
        now: OffsetDateTime,
    ) -> Result<Self, RateError> {
        let file: TableFile =
            serde_json::from_str(text).map_err(|error| RateError::Malformed(error.to_string()))?;
        let as_of = OffsetDateTime::parse(&file.as_of, &Rfc3339)
            .map_err(|_| RateError::Invalid("asOf is not an RFC 3339 time"))?;

        if as_of > now + FUTURE_SKEW {
            return Err(RateError::Invalid("asOf is in the future"));
        }

        Self::new(&file.base, &file.source, as_of, file.rates, RateKind::Live)
    }

    pub(crate) fn base(&self) -> &str {
        &self.base
    }

    pub(crate) fn as_of(&self) -> OffsetDateTime {
        self.as_of
    }

    pub(crate) fn rates(&self) -> &[Rate] {
        &self.rates
    }

    /// The answer for a terminal, valid until `valid_until`; `None` when that moment has passed.
    fn answer(
        &self,
        now: OffsetDateTime,
        valid_until: OffsetDateTime,
    ) -> Option<RatesJson> {
        if now > valid_until {
            return None;
        }

        Some(RatesJson {
            base: self.base.clone(),
            source: self.source.clone(),
            kind: self.kind,
            as_of: self.as_of.format(&Rfc3339).ok()?,
            valid_until: valid_until.format(&Rfc3339).ok()?,
            rates: self.rates.clone(),
        })
    }
}

pub(crate) fn is_currency_code(code: &str) -> bool {
    code.len() == CURRENCY_CODE_LEN && code.bytes().all(|byte| byte.is_ascii_uppercase())
}

/// Digits, at most one decimal point with digits on both sides, within the digit limits, and
/// not zero.
fn is_positive_decimal(text: &str) -> bool {
    let (integer, fraction) = text.split_once('.').unwrap_or((text, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());

    !integer.is_empty()
        && integer.len() <= MAX_INTEGER_DIGITS
        && (fraction.is_empty() != text.contains('.'))
        && fraction.len() <= MAX_FRACTION_DIGITS
        && digits(integer)
        && digits(fraction)
        && text.bytes().any(|byte| (b'1'..=b'9').contains(&byte))
}

/// `value` as decimal text with at most ten decimals and no trailing zeros, when it is a finite
/// positive number that stays positive at that precision.
pub(crate) fn decimal_text(value: f64) -> Option<String> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }

    let fixed = format!("{value:.10}");
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');

    is_positive_decimal(trimmed).then(|| trimmed.to_owned())
}

/// Where the rate table comes from. Blocking: the book calls it on the blocking pool.
pub(crate) trait RateSource: Send + Sync + 'static {
    /// The current table, checked, at `now`.
    fn load(
        &self,
        now: OffsetDateTime,
    ) -> Result<RateTable, RateError>;

    /// What the logs call this source.
    fn describe(&self) -> String;
}

/// A JSON file kept current by someone else: the operator, a cron job, a bank feed.
#[derive(Debug, Clone)]
pub(crate) struct FileRateSource {
    path: PathBuf,
}

impl FileRateSource {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl RateSource for FileRateSource {
    fn load(
        &self,
        now: OffsetDateTime,
    ) -> Result<RateTable, RateError> {
        let text = std::fs::read_to_string(&self.path)
            .map_err(|error| RateError::Unreadable(error.to_string()))?;

        RateTable::parse(&text, now)
    }

    fn describe(&self) -> String {
        self.path.display().to_string()
    }
}

/// The tables the gateway can answer with. The source is read again at most every
/// `reload_every`; a failed or implausible read keeps the table already held. The answer falls
/// back from the live table (while younger than `max_age`) to the 30-day average and then to the
/// reference values, so a source that is down does not blank every terminal.
pub struct ExchangeRateBook {
    source: Arc<dyn RateSource>,
    max_age: time::Duration,
    reload_every: Duration,
    /// The last live table taken from the source.
    live: Mutex<Option<RateTable>>,
    /// When the source was last asked, successfully or not.
    asked_at: Mutex<Option<Instant>>,
    /// Serializes reloads so concurrent cold-start requests wait for the first fetch instead of
    /// returning a degraded fallback while the initial read is still in flight.
    reload_lock: tokio::sync::Mutex<()>,
    history: Mutex<RateHistory>,
    reference: Option<RateTable>,
}

impl std::fmt::Debug for ExchangeRateBook {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("ExchangeRateBook")
            .field("source", &self.source.describe())
            .field("max_age", &self.max_age)
            .field("reload_every", &self.reload_every)
            .finish_non_exhaustive()
    }
}

impl ExchangeRateBook {
    /// A book over `source` with an empty history in memory and no reference values.
    pub(crate) fn new(
        source: Arc<dyn RateSource>,
        max_age: time::Duration,
    ) -> Self {
        Self {
            source,
            max_age,
            reload_every: FILE_RELOAD_EVERY,
            live: Mutex::new(None),
            asked_at: Mutex::new(None),
            reload_lock: tokio::sync::Mutex::new(()),
            history: Mutex::new(RateHistory::open("UYU", None)),
            reference: None,
        }
    }

    /// How often the source is read again.
    #[must_use]
    pub fn with_reload_every(
        mut self,
        reload_every: Duration,
    ) -> Self {
        self.reload_every = reload_every;
        self
    }

    #[must_use]
    pub(crate) fn with_history(
        mut self,
        history: RateHistory,
    ) -> Self {
        self.history = Mutex::new(history);
        self
    }

    #[must_use]
    pub(crate) fn with_reference(
        mut self,
        reference: Option<RateTable>,
    ) -> Self {
        self.reference = reference;
        self
    }

    /// The table for a terminal at `now`: live, else the 30-day average, else the reference
    /// values; unavailable when there is none of them.
    #[tracing::instrument(skip_all, fields(source = %self.source.describe()))]
    pub(crate) async fn current(
        &self,
        now: OffsetDateTime,
    ) -> Result<RatesJson, ApiErrorKind> {
        if self.reload_due() {
            let _guard = self.reload_lock.lock().await;

            if self.reload_due() {
                self.read(now).await;
                *self.asked_at.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(Instant::now());
            }
        }

        if let Some(live) = self
            .live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|table| table.answer(now, table.as_of + self.max_age))
        {
            return Ok(live);
        }

        let average = self
            .history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .average(now);

        if let Some(answer) = average
            .and_then(|table| table.answer(now, table.as_of + time::Duration::days(HISTORY_DAYS)))
        {
            tracing::warn!("no fresh exchange rates; the 30-day average is served");

            return Ok(answer);
        }

        if let Some(answer) = self
            .reference
            .as_ref()
            .and_then(|table| table.answer(now, now + REFERENCE_VALIDITY))
        {
            tracing::warn!("no exchange-rate history; the built-in reference values are served");

            return Ok(answer);
        }

        Err(ApiErrorKind::TemporarilyUnavailable)
    }

    fn reload_due(&self) -> bool {
        let asked_at = self.asked_at.lock().unwrap_or_else(PoisonError::into_inner);
        asked_at.is_none_or(|asked| asked.elapsed() >= self.reload_every)
    }

    async fn read(
        &self,
        now: OffsetDateTime,
    ) {
        let source = Arc::clone(&self.source);
        let loaded = tokio::task::spawn_blocking(move || source.load(now))
            .await
            .unwrap_or_else(|error| Err(RateError::Unreadable(error.to_string())))
            .and_then(|table| self.plausible(table, now));

        match loaded {
            Ok(table) => {
                let pending_write = {
                    let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);

                    if live.as_ref() != Some(&table) {
                        tracing::info!(
                            base = %table.base,
                            source = %table.source,
                            as_of = %table.as_of,
                            rates = table.rates.len(),
                            "exchange-rate table read"
                        );
                    }

                    let pending = self
                        .history
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .record_deferred(&table, now);

                    *live = Some(table);

                    pending
                };

                if let Some(pending) = pending_write
                    && let Err(error) = tokio::task::spawn_blocking(move || pending.write()).await
                {
                    tracing::warn!(%error, "exchange-rate history write task failed");
                }
            }
            Err(error) => {
                tracing::warn!(%error, "exchange-rate table not taken; the previous one stays");
            }
        }
    }

    /// The table, unless a rate is far from its 30-day average.
    fn plausible(
        &self,
        table: RateTable,
        now: OffsetDateTime,
    ) -> Result<RateTable, RateError> {
        match self
            .history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .implausible(&table, now)
        {
            Some(currency) => {
                tracing::warn!(%currency, "a rate is more than twice off its 30-day average");

                Err(RateError::Invalid(
                    "a rate is more than twice off its 30-day average",
                ))
            }
            None => Ok(table),
        }
    }

    #[cfg(test)]
    pub(crate) fn history_days(&self) -> usize {
        self.history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

#[derive(Clone)]
struct RatesState {
    service: Arc<GatewayService>,
    book: Arc<ExchangeRateBook>,
}

/// `GET /api/v1/exchange-rates`, for a terminal the gateway knows (its certificate, request id,
/// nonce and timestamp, as on every terminal route).
pub(crate) fn routes(
    service: Arc<GatewayService>,
    book: Arc<ExchangeRateBook>,
) -> Router {
    Router::new()
        .route(ROUTE, get(exchange_rates))
        .with_state(RatesState { service, book })
}

#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty, terminal_id = tracing::field::Empty))]
async fn exchange_rates(
    State(state): State<RatesState>,
    fingerprint: Option<Extension<ClientCertFingerprint>>,
    headers: HeaderMap,
) -> Result<Json<RatesJson>, ApiError> {
    let started = std::time::Instant::now();
    let (terminal, meta) = state
        .service
        .admit(fingerprint.as_ref().map(|e| &e.0), &headers, false)
        .await?;
    let request_id = meta.request_id.to_string();
    let span = tracing::Span::current();

    span.record("request_id", request_id.as_str());
    span.record("terminal_id", tracing::field::display(terminal.id));

    let now = OffsetDateTime::from_unix_timestamp((state.service.clock)()).map_err(|_| {
        ApiError::new(ApiErrorKind::TemporarilyUnavailable).for_request(&request_id)
    })?;

    match state.book.current(now).await {
        Ok(rates) => {
            tracing::info!(
                request_id = %request_id,
                terminal_id = %terminal.id,
                tenant_id = %terminal.tenant_id,
                kind = ?rates.kind,
                elapsed_ms = elapsed_ms(started),
                "exchange rates served"
            );

            Ok(Json(rates))
        }
        Err(kind) => {
            tracing::warn!(
                request_id = %request_id,
                terminal_id = %terminal.id,
                tenant_id = %terminal.tenant_id,
                elapsed_ms = elapsed_ms(started),
                "exchange rates unavailable"
            );

            Err(ApiError::new(kind).for_request(&request_id))
        }
    }
}
