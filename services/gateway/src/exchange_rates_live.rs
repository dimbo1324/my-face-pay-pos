//! The live source of the exchange-rate hint (D-48): an internet API in the format of
//! ExchangeRate-API's open access endpoint (`https://open.er-api.com/v6/latest/<BASE>`, no key,
//! updated once a day, attribution "Rates By Exchange Rate API" required; the terminal shows the
//! source name with every rate).
//!
//! Every value of the answer is checked before it is used: the call succeeded, the base is the
//! one asked for, the time is not in the future, every rate is a finite positive number in a sane
//! range. The API gives units of each currency per one unit of the base; the hint needs the
//! opposite (units of the base per one unit of the currency), so each rate is inverted.

use crate::RateError;
use crate::exchange_rates::Rate;
use crate::exchange_rates::RateKind;
use crate::exchange_rates::RateSource;
use crate::exchange_rates::RateTable;
use crate::exchange_rates::decimal_text;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read as _;
use std::time::Duration;
use time::OffsetDateTime;

/// The name the terminal shows next to live rates (the attribution the API asks for).
pub(crate) const LIVE_SOURCE: &str = "ExchangeRate-API";

/// The whole answer is about 4 KiB; anything far larger is not this API.
const MAX_ANSWER_BYTES: u64 = 256 * 1024;

/// A call that takes longer is abandoned; the previous table stays.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// A rate of the API outside this range is refused: no currency trades at a billion or a
/// billionth of another.
const SANE_RANGE: std::ops::RangeInclusive<f64> = 1e-9..=1e9;

/// A table dated this far ahead of the gateway's clock is refused.
const FUTURE_SKEW: time::Duration = time::Duration::minutes(5);

/// The parts of the answer the hint reads; the API sends more, which is ignored.
#[derive(Debug, Deserialize)]
struct Answer {
    result: String,
    base_code: Option<String>,
    time_last_update_unix: Option<i64>,
    rates: Option<HashMap<String, serde_json::Value>>,
}

/// Asks the API at `url` for `base` and keeps `currencies`, in that order.
pub(crate) struct HttpRateSource {
    url: String,
    base: String,
    currencies: Vec<String>,
    agent: ureq::Agent,
}

impl std::fmt::Debug for HttpRateSource {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("HttpRateSource")
            .field("url", &self.url)
            .field("base", &self.base)
            .field("currencies", &self.currencies)
            .finish_non_exhaustive()
    }
}

impl HttpRateSource {
    pub(crate) fn new(
        url: String,
        base: String,
        currencies: Vec<String>,
    ) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(CALL_TIMEOUT))
            .build()
            .into();

        Self {
            url,
            base,
            currencies,
            agent,
        }
    }
}

impl RateSource for HttpRateSource {
    fn load(
        &self,
        now: OffsetDateTime,
    ) -> Result<RateTable, RateError> {
        let response = self
            .agent
            .get(&self.url)
            .call()
            .map_err(|error| RateError::Unreadable(error.to_string()))?;
        let mut text = String::new();

        response
            .into_body()
            .into_reader()
            .take(MAX_ANSWER_BYTES)
            .read_to_string(&mut text)
            .map_err(|error| RateError::Unreadable(error.to_string()))?;

        parse_answer(&text, &self.base, &self.currencies, now)
    }

    fn describe(&self) -> String {
        self.url.clone()
    }
}

/// The table in an answer of the API, checked and inverted.
pub(crate) fn parse_answer(
    text: &str,
    base: &str,
    currencies: &[String],
    now: OffsetDateTime,
) -> Result<RateTable, RateError> {
    let answer: Answer =
        serde_json::from_str(text).map_err(|error| RateError::Malformed(error.to_string()))?;

    if answer.result != "success" {
        return Err(RateError::Invalid("the source reported an error"));
    }

    if answer.base_code.as_deref() != Some(base) {
        return Err(RateError::Invalid("the source answered for another base"));
    }

    let as_of = answer
        .time_last_update_unix
        .and_then(|unix| OffsetDateTime::from_unix_timestamp(unix).ok())
        .ok_or(RateError::Invalid("the source gave no time"))?;

    if as_of > now + FUTURE_SKEW {
        return Err(RateError::Invalid("asOf is in the future"));
    }

    let quoted = answer
        .rates
        .ok_or(RateError::Invalid("the source gave no rates"))?;
    let mut rates = Vec::with_capacity(currencies.len());

    for currency in currencies {
        let Some(value) = quoted.get(currency) else {
            tracing::warn!(%currency, "the source has no rate for this currency; it is left out");
            continue;
        };
        let per_base = value
            .as_f64()
            .filter(|number| number.is_finite() && SANE_RANGE.contains(number))
            .ok_or(RateError::Invalid(
                "a rate is not a positive number in range",
            ))?;
        let rate = decimal_text(1.0 / per_base)
            .ok_or(RateError::Invalid("a rate cannot be written as a decimal"))?;

        rates.push(Rate {
            currency: currency.clone(),
            rate,
        });
    }

    RateTable::new(base, LIVE_SOURCE, as_of, rates, RateKind::Live)
}
