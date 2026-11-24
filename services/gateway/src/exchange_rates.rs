//! The approximate amount in other currencies on the terminal (D-48): the gateway serves a table
//! of exchange rates to authenticated terminals, which show "≈ 41,20 USD · 37,90 EUR" under the
//! amount being entered.
//!
//! The rates only inform the customer; no amount, payment or decision depends on them, and the
//! terminal says "approximately", names the source and the time. The real rate is the card
//! issuer's.
//!
//! Where the rates come from is behind [`RateSource`]. The one source today is [`FileRateSource`]:
//! a JSON file the operator, a cron job or a bank feed keeps current (format in
//! `deploy/exchange-rates/rates.example.json`). A source for the Central Bank of Uruguay or the
//! partner bank is another implementation of the trait, nothing else changes.
//!
//! The whole feature is this module, its tests, one optional settings block
//! (`FACEPAY_GATEWAY__EXCHANGE_RATES__*`, absent means off and the route does not exist), one
//! line in the router and one in the metrics; `docs/architecture/exchange-rates.md` lists every
//! place to remove it.

use crate::GatewayService;
use crate::problem::ApiError;
use crate::problem::ApiErrorKind;
use crate::service::ClientCertFingerprint;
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

/// How often the source is read again; between reads the table is served from memory.
const RELOAD_EVERY: Duration = Duration::from_secs(60);

/// A table dated this far ahead of the gateway's clock is refused: a wrong clock or a wrong file.
const FUTURE_SKEW: time::Duration = time::Duration::minutes(5);

/// Rates in one table, at most.
const MAX_RATES: usize = 16;

/// Characters in the name of the source, at most.
const MAX_SOURCE_CHARS: usize = 64;

/// Digits before and after the decimal point of a rate, at most.
const MAX_INTEGER_DIGITS: usize = 15;
const MAX_FRACTION_DIGITS: usize = 10;

const fn default_max_age_hours() -> u64 {
    26
}

/// Settings of the feature (`FACEPAY_GATEWAY__EXCHANGE_RATES__*`); absent means off.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeRatesConfig {
    /// The JSON rate table (`..__FILE`), read again every minute.
    pub file: PathBuf,
    /// How old a table may get before it is no longer served, in hours (`..__MAX_AGE_HOURS`, 1
    /// to 168, default 26: a daily rate plus some slack).
    #[serde(default = "default_max_age_hours")]
    pub max_age_hours: u64,
}

impl ExchangeRatesConfig {
    /// The name of the setting that is out of range.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=168).contains(&self.max_age_hours) {
            return Err("exchange_rates.max_age_hours");
        }

        if self.file.as_os_str().is_empty() {
            return Err("exchange_rates.file");
        }

        Ok(())
    }

    /// The book this configuration describes.
    pub fn book(&self) -> ExchangeRateBook {
        let hours = i64::try_from(self.max_age_hours).unwrap_or(i64::MAX);

        ExchangeRateBook::new(
            Arc::new(FileRateSource::new(self.file.clone())),
            time::Duration::hours(hours),
        )
    }
}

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
    pub(crate) as_of: String,
    /// After this moment the terminal stops showing the rates, even if it cannot ask again.
    pub(crate) valid_until: String,
    pub(crate) rates: Vec<Rate>,
}

impl RateTable {
    /// Reads and checks a table at `now`: a three-letter base, a named source, a time in RFC 3339
    /// not ahead of `now` by more than five minutes, and one to sixteen rates of distinct
    /// three-letter currencies other than the base, each a positive decimal.
    pub(crate) fn parse(
        text: &str,
        now: OffsetDateTime,
    ) -> Result<Self, RateError> {
        let file: TableFile =
            serde_json::from_str(text).map_err(|error| RateError::Malformed(error.to_string()))?;
        let as_of = OffsetDateTime::parse(&file.as_of, &Rfc3339)
            .map_err(|_| RateError::Invalid("asOf is not an RFC 3339 time"))?;

        if !is_currency_code(&file.base) {
            return Err(RateError::Invalid(
                "base is not a three-letter currency code",
            ));
        }

        let source = file.source.trim();

        if source.is_empty()
            || source.chars().count() > MAX_SOURCE_CHARS
            || source.chars().any(char::is_control)
        {
            return Err(RateError::Invalid(
                "source must name where the rates come from",
            ));
        }

        if as_of > now + FUTURE_SKEW {
            return Err(RateError::Invalid("asOf is in the future"));
        }

        if file.rates.is_empty() || file.rates.len() > MAX_RATES {
            return Err(RateError::Invalid("a table holds one to sixteen rates"));
        }

        for (index, rate) in file.rates.iter().enumerate() {
            if !is_currency_code(&rate.currency) {
                return Err(RateError::Invalid("a currency is not a three-letter code"));
            }

            if rate.currency == file.base {
                return Err(RateError::Invalid(
                    "the base currency has no rate of its own",
                ));
            }

            if file.rates[..index]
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
            base: file.base,
            source: source.to_owned(),
            as_of,
            rates: file.rates,
        })
    }

    /// The answer for a terminal, valid for `max_age` after the table's time; `None` when that
    /// moment has passed.
    fn answer(
        &self,
        now: OffsetDateTime,
        max_age: time::Duration,
    ) -> Option<RatesJson> {
        let valid_until = self.as_of + max_age;

        if now > valid_until {
            return None;
        }

        Some(RatesJson {
            base: self.base.clone(),
            source: self.source.clone(),
            as_of: self.as_of.format(&Rfc3339).ok()?,
            valid_until: valid_until.format(&Rfc3339).ok()?,
            rates: self.rates.clone(),
        })
    }
}

fn is_currency_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_uppercase())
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

/// Where the rate table comes from. Blocking: the book calls it on the blocking pool.
pub trait RateSource: Send + Sync + 'static {
    /// The table as JSON text.
    fn load(&self) -> Result<String, RateError>;

    /// What the logs call this source.
    fn describe(&self) -> String;
}

/// A JSON file kept current by someone else: the operator, a cron job, a bank feed.
#[derive(Debug, Clone)]
pub struct FileRateSource {
    path: PathBuf,
}

impl FileRateSource {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl RateSource for FileRateSource {
    fn load(&self) -> Result<String, RateError> {
        std::fs::read_to_string(&self.path)
            .map_err(|error| RateError::Unreadable(error.to_string()))
    }

    fn describe(&self) -> String {
        self.path.display().to_string()
    }
}

/// The table in memory, read again from its source at most once a minute. A failed read keeps
/// the table already held (stale tables are still refused by their age), so a feed that is
/// briefly broken does not blank every terminal at once.
pub struct ExchangeRateBook {
    source: Arc<dyn RateSource>,
    max_age: time::Duration,
    reload_every: Duration,
    cache: Mutex<Option<Cached>>,
}

struct Cached {
    table: RateTable,
    read_at: Instant,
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
            .finish_non_exhaustive()
    }
}

impl ExchangeRateBook {
    pub fn new(
        source: Arc<dyn RateSource>,
        max_age: time::Duration,
    ) -> Self {
        Self {
            source,
            max_age,
            reload_every: RELOAD_EVERY,
            cache: Mutex::new(None),
        }
    }

    /// The table for a terminal at `now`. Unavailable when no valid table was ever read or the
    /// one held is older than the maximum age.
    #[tracing::instrument(skip_all, fields(source = %self.source.describe()))]
    pub(crate) async fn current(
        &self,
        now: OffsetDateTime,
    ) -> Result<RatesJson, ApiErrorKind> {
        if self.needs_reading() {
            self.read(now).await;
        }

        let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(cached) = cache.as_ref() else {
            return Err(ApiErrorKind::TemporarilyUnavailable);
        };

        cached.table.answer(now, self.max_age).ok_or_else(|| {
            tracing::warn!(
                as_of = %cached.table.as_of,
                "the exchange-rate table is too old; terminals hide the rates until it is renewed"
            );

            ApiErrorKind::TemporarilyUnavailable
        })
    }

    fn needs_reading(&self) -> bool {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_none_or(|cached| cached.read_at.elapsed() >= self.reload_every)
    }

    async fn read(
        &self,
        now: OffsetDateTime,
    ) {
        let source = Arc::clone(&self.source);
        let loaded = tokio::task::spawn_blocking(move || source.load())
            .await
            .unwrap_or_else(|error| Err(RateError::Unreadable(error.to_string())))
            .and_then(|text| RateTable::parse(&text, now));
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);

        match loaded {
            Ok(table) => {
                if cache.as_ref().is_none_or(|cached| cached.table != table) {
                    tracing::info!(
                        base = %table.base,
                        source = %table.source,
                        as_of = %table.as_of,
                        rates = table.rates.len(),
                        "exchange-rate table read"
                    );
                }

                *cache = Some(Cached {
                    table,
                    read_at: Instant::now(),
                });
            }
            Err(error) => {
                tracing::warn!(%error, "exchange-rate table not taken; the previous one stays");

                if let Some(cached) = cache.as_mut() {
                    // Try again after the usual pause, not on every request.
                    cached.read_at = Instant::now();
                }
            }
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_reload_every(
        mut self,
        reload_every: Duration,
    ) -> Self {
        self.reload_every = reload_every;
        self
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

async fn exchange_rates(
    State(state): State<RatesState>,
    fingerprint: Option<Extension<ClientCertFingerprint>>,
    headers: HeaderMap,
) -> Result<Json<RatesJson>, ApiError> {
    let (_terminal, meta) = state
        .service
        .admit(fingerprint.as_ref().map(|e| &e.0), &headers, false)
        .await?;
    let request_id = meta.request_id.to_string();
    let now = OffsetDateTime::from_unix_timestamp((state.service.clock)()).map_err(|_| {
        ApiError::new(ApiErrorKind::TemporarilyUnavailable).for_request(&request_id)
    })?;

    state
        .book
        .current(now)
        .await
        .map(Json)
        .map_err(|kind| ApiError::new(kind).for_request(&request_id))
}
