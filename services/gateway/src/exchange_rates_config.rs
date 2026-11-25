use crate::exchange_rates::ExchangeRateBook;
use crate::exchange_rates::FILE_RELOAD_EVERY;
use crate::exchange_rates::FileRateSource;
use crate::exchange_rates::MAX_RATES;
use crate::exchange_rates::RateSource;
use crate::exchange_rates::is_currency_code;
use crate::exchange_rates_history::RateHistory;
use crate::exchange_rates_history::reference_table;
use crate::exchange_rates_live::HttpRateSource;
use serde::Deserialize;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_BASE_CURRENCY: &str = "UYU";
const DEFAULT_CURRENCIES: &str = "USD,EUR,ARS,BRL";
const DEFAULT_REFRESH_MINUTES: u64 = 60;
const DEFAULT_MAX_AGE_HOURS: u64 = 26;
const REFRESH_MINUTES_RANGE: RangeInclusive<u64> = 15..=1440;
const MAX_AGE_HOURS_RANGE: RangeInclusive<u64> = 1..=168;
const SECONDS_PER_MINUTE: u64 = 60;

const fn default_max_age_hours() -> u64 {
    DEFAULT_MAX_AGE_HOURS
}

const fn default_refresh_minutes() -> u64 {
    DEFAULT_REFRESH_MINUTES
}

const fn default_builtin_fallback() -> bool {
    true
}

fn default_base() -> String {
    DEFAULT_BASE_CURRENCY.to_owned()
}

fn default_currencies() -> String {
    DEFAULT_CURRENCIES.to_owned()
}

/// Settings of the feature (`FACEPAY_GATEWAY__EXCHANGE_RATES__*`); absent means off. Exactly one
/// of `url` and `file` names the source.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeRatesConfig {
    /// An HTTPS API in the format of ExchangeRate-API's open access endpoint (`..__URL`), for
    /// example `https://open.er-api.com/v6/latest/UYU`.
    #[serde(default)]
    pub url: Option<String>,
    /// A JSON rate table someone keeps current (`..__FILE`), read again every minute.
    #[serde(default)]
    pub file: Option<PathBuf>,
    /// The currency every rate is quoted in (`..__BASE`, default `UYU`); the URL must ask for it.
    #[serde(default = "default_base")]
    pub base: String,
    /// The currencies taken from the API, in the order the terminal shows them (`..__CURRENCIES`,
    /// comma-separated, default `USD,EUR,ARS,BRL`).
    #[serde(default = "default_currencies")]
    pub currencies: String,
    /// How often the API is asked, in minutes (`..__REFRESH_MINUTES`, 15 to 1440, default 60: the
    /// API changes once a day and asks not to be called more often than hourly).
    #[serde(default = "default_refresh_minutes")]
    pub refresh_minutes: u64,
    /// How old a live table may get before the average takes its place, in hours
    /// (`..__MAX_AGE_HOURS`, 1 to 168, default 26: a daily rate plus some slack).
    #[serde(default = "default_max_age_hours")]
    pub max_age_hours: u64,
    /// Where the daily values of the last 30 days are kept (`..__HISTORY_FILE`); without it the
    /// history lives in memory and starts again with every start of the gateway.
    #[serde(default)]
    pub history_file: Option<PathBuf>,
    /// Show the reference values built into the code when nothing else is known
    /// (`..__BUILTIN_FALLBACK`, default true).
    #[serde(default = "default_builtin_fallback")]
    pub builtin_fallback: bool,
}

impl ExchangeRatesConfig {
    /// The name of the setting that is out of range.
    pub fn validate(&self) -> Result<(), &'static str> {
        match (&self.url, &self.file) {
            (Some(url), None) if !url.starts_with("https://") => {
                return Err("exchange_rates.url");
            }
            (None, Some(file)) if file.as_os_str().is_empty() => {
                return Err("exchange_rates.file");
            }
            (Some(_), None) | (None, Some(_)) => {}
            _ => return Err("exchange_rates.url"),
        }

        if !is_currency_code(&self.base) {
            return Err("exchange_rates.base");
        }

        let currencies = self.currency_list();

        if currencies.is_empty()
            || currencies.len() > MAX_RATES
            || currencies
                .iter()
                .any(|code| !is_currency_code(code) || *code == self.base)
            || (1..currencies.len()).any(|index| currencies[..index].contains(&currencies[index]))
        {
            return Err("exchange_rates.currencies");
        }

        if !REFRESH_MINUTES_RANGE.contains(&self.refresh_minutes) {
            return Err("exchange_rates.refresh_minutes");
        }

        if !MAX_AGE_HOURS_RANGE.contains(&self.max_age_hours) {
            return Err("exchange_rates.max_age_hours");
        }

        Ok(())
    }

    /// The currencies as a list, in order.
    fn currency_list(&self) -> Vec<String> {
        self.currencies
            .split(',')
            .map(|code| code.trim().to_owned())
            .filter(|code| !code.is_empty())
            .collect()
    }

    /// The book this configuration describes. Reads the history file, if any.
    pub fn book(&self) -> ExchangeRateBook {
        let hours = i64::try_from(self.max_age_hours).unwrap_or(i64::MAX);
        let currencies = self.currency_list();
        let (source, reload_every): (Arc<dyn RateSource>, Duration) = match (&self.url, &self.file)
        {
            (Some(url), _) => (
                Arc::new(HttpRateSource::new(
                    url.clone(),
                    self.base.clone(),
                    currencies.clone(),
                )),
                Duration::from_secs(self.refresh_minutes.saturating_mul(SECONDS_PER_MINUTE)),
            ),
            (None, Some(file)) => (
                Arc::new(FileRateSource::new(file.clone())),
                FILE_RELOAD_EVERY,
            ),
            (None, None) => (
                Arc::new(FileRateSource::new(PathBuf::new())),
                FILE_RELOAD_EVERY,
            ),
        };

        ExchangeRateBook::new(source, time::Duration::hours(hours))
            .with_reload_every(reload_every)
            .with_history(RateHistory::open(&self.base, self.history_file.clone()))
            .with_reference(
                self.builtin_fallback
                    .then(|| reference_table(&self.base, &currencies))
                    .flatten(),
            )
    }
}
