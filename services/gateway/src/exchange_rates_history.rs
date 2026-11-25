//! The memory of the exchange-rate hint (D-48): one table a day for the last 30 days, their
//! average when the live source cannot be reached, a plausibility check of new tables against
//! that average, and reference values built into the code for a gateway that has never read a
//! table.
//!
//! The average is a plain mean of the daily values. Exchange rates move like a random walk:
//! extrapolating a trend adds error instead of removing it, so the hint falls back to the
//! average and says so ("30-day average"), never to a guess presented as current.

use crate::exchange_rates::Rate;
use crate::exchange_rates::RateKind;
use crate::exchange_rates::RateTable;
use crate::exchange_rates::decimal_text;
use serde::Deserialize;
use serde::Serialize;
use std::path::PathBuf;
use time::Date;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Days of history kept and averaged.
pub(crate) const HISTORY_DAYS: i64 = 30;

/// Days of history needed before new tables are checked against the average.
const PLAUSIBILITY_MIN_DAYS: usize = 3;

/// A new rate more than this many times above or below the average is refused as implausible.
/// Generous on purpose: the Argentine peso has lost half its value overnight before.
const PLAUSIBILITY_FACTOR: f64 = 2.0;

/// The day the built-in reference values were taken (ExchangeRate-API, UYU base).
const REFERENCE_DATE: &str = "2026-11-24T00:02:31Z";

/// Units of the Uruguayan peso per unit of each currency on [`REFERENCE_DATE`], from the
/// ExchangeRate-API answer of that day inverted (1 / 0.024608 for the dollar). Shown only when no
/// table was ever read, and labelled "reference values".
const REFERENCE_UYU: [(&str, &str); 4] = [
    ("USD", "40.64"),
    ("EUR", "44.51"),
    ("ARS", "0.025786"),
    ("BRL", "6.7945"),
];

/// One day of rates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Day {
    date: String,
    as_of: String,
    rates: Vec<Rate>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HistoryFile {
    base: String,
    days: Vec<Day>,
}

/// A serialized history snapshot ready to be persisted to disk off the async runtime.
pub(crate) struct PendingHistoryWrite {
    path: PathBuf,
    stored: HistoryFile,
}

impl PendingHistoryWrite {
    /// Writes the history next to its final name and renames it, so a crash never leaves half a
    /// file. Blocking: call from a blocking thread pool when invoked from async code.
    pub(crate) fn write(self) {
        let written = serde_json::to_string_pretty(&self.stored)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                if let Some(parent) = self.path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                }

                let partial = self.path.with_extension("partial");

                std::fs::write(&partial, text).map_err(|error| error.to_string())?;
                std::fs::rename(&partial, &self.path).map_err(|error| error.to_string())
            });

        if let Err(error) = written {
            tracing::warn!(%error, path = %self.path.display(), "exchange-rate history not written");
        }
    }
}

/// The daily tables of one base currency, newest last, kept in a file when one is configured.
#[derive(Debug)]
pub(crate) struct RateHistory {
    base: String,
    days: Vec<Day>,
    file: Option<PathBuf>,
}

impl RateHistory {
    /// The history of `base`, read from `file` when it exists. A file that cannot be read, holds
    /// another base or breaks a rule is set aside with a warning: the history starts empty.
    pub(crate) fn open(
        base: &str,
        file: Option<PathBuf>,
    ) -> Self {
        let mut history = Self {
            base: base.to_owned(),
            days: Vec::new(),
            file,
        };

        if let Some(path) = &history.file
            && path.exists()
        {
            match std::fs::read_to_string(path)
                .map_err(|error| error.to_string())
                .and_then(|text| {
                    serde_json::from_str::<HistoryFile>(&text).map_err(|error| error.to_string())
                }) {
                Ok(stored) if stored.base == base => {
                    history.days = stored.days;
                    history.days.sort_by(|a, b| a.date.cmp(&b.date));
                    tracing::info!(days = history.days.len(), "exchange-rate history read");
                }
                Ok(_) => {
                    tracing::warn!("exchange-rate history holds another base; it starts again");
                }
                Err(error) => {
                    tracing::warn!(%error, "exchange-rate history unreadable; it starts again");
                }
            }
        }

        history
    }

    /// Days held now.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.days.len()
    }

    /// Keeps `table` as the value of its day (a later table of the same day replaces it), drops
    /// days older than the window and returns a snapshot to persist on a blocking thread when a
    /// history file is configured.
    pub(crate) fn record_deferred(
        &mut self,
        table: &RateTable,
        now: OffsetDateTime,
    ) -> Option<PendingHistoryWrite> {
        if table.base() != self.base {
            return None;
        }

        let Ok(as_of) = table.as_of().format(&Rfc3339) else {
            return None;
        };
        let date = table.as_of().date().to_string();

        self.days.retain(|day| day.date != date);
        self.days.push(Day {
            date,
            as_of,
            rates: table.rates().to_vec(),
        });
        self.days.sort_by(|a, b| a.date.cmp(&b.date));
        self.forget_before(now);

        self.file.as_ref().map(|path| PendingHistoryWrite {
            path: path.clone(),
            stored: HistoryFile {
                base: self.base.clone(),
                days: self.days.clone(),
            },
        })
    }

    /// Synchronous helper for tests: updates memory and writes the history file immediately.
    #[cfg(test)]
    pub(crate) fn record(
        &mut self,
        table: &RateTable,
        now: OffsetDateTime,
    ) {
        if let Some(pending) = self.record_deferred(table, now) {
            pending.write();
        }
    }

    /// The mean of each currency over the days in the window, as a table of kind
    /// [`RateKind::Average`] dated by the newest day; `None` without any day in the window.
    pub(crate) fn average(
        &self,
        now: OffsetDateTime,
    ) -> Option<RateTable> {
        let first = (now - time::Duration::days(HISTORY_DAYS)).date();
        let days: Vec<&Day> = self
            .days
            .iter()
            .filter(|day| Self::date(&day.date).is_some_and(|date| date >= first))
            .collect();
        let newest = days.last()?;
        let as_of = OffsetDateTime::parse(&newest.as_of, &Rfc3339).ok()?;
        let mut rates = Vec::new();

        for rate in &newest.rates {
            let values: Vec<f64> = days
                .iter()
                .filter_map(|day| day.rates.iter().find(|r| r.currency == rate.currency))
                .filter_map(|r| r.rate.parse::<f64>().ok())
                .collect();
            // At most 30 values: the count converts to f64 exactly.
            #[allow(clippy::cast_precision_loss)]
            let mean = values.iter().sum::<f64>() / values.len() as f64;

            if let Some(text) = decimal_text(mean) {
                rates.push(Rate {
                    currency: rate.currency.clone(),
                    rate: text,
                });
            }
        }

        RateTable::new(
            &self.base,
            "30-day average",
            as_of,
            rates,
            RateKind::Average,
        )
        .ok()
    }

    /// Whether every rate of `table` is within a factor of two of the average, once there are
    /// enough days to judge; the first currency that is not is named.
    pub(crate) fn implausible(
        &self,
        table: &RateTable,
        now: OffsetDateTime,
    ) -> Option<String> {
        if self.days.len() < PLAUSIBILITY_MIN_DAYS {
            return None;
        }

        let average = self.average(now)?;

        table.rates().iter().find_map(|rate| {
            let mean = average
                .rates()
                .iter()
                .find(|r| r.currency == rate.currency)?
                .rate
                .parse::<f64>()
                .ok()?;
            let value = rate.rate.parse::<f64>().ok()?;
            let ratio = value / mean;

            (!(1.0 / PLAUSIBILITY_FACTOR..=PLAUSIBILITY_FACTOR).contains(&ratio))
                .then(|| rate.currency.clone())
        })
    }

    fn forget_before(
        &mut self,
        now: OffsetDateTime,
    ) {
        let first = (now - time::Duration::days(HISTORY_DAYS)).date();

        self.days
            .retain(|day| Self::date(&day.date).is_some_and(|date| date >= first));
    }

    fn date(text: &str) -> Option<Date> {
        Date::parse(
            text,
            time::macros::format_description!("[year]-[month]-[day]"),
        )
        .ok()
    }
}

/// The reference values built into the code, for `base` and the wanted `currencies`; `None` for
/// a base other than the Uruguayan peso or when none of the currencies has a reference value.
pub(crate) fn reference_table(
    base: &str,
    currencies: &[String],
) -> Option<RateTable> {
    if base != "UYU" {
        return None;
    }

    let as_of = OffsetDateTime::parse(REFERENCE_DATE, &Rfc3339).ok()?;
    let rates: Vec<Rate> = currencies
        .iter()
        .filter_map(|currency| {
            REFERENCE_UYU
                .iter()
                .find(|(code, _)| code == currency)
                .map(|(code, rate)| Rate {
                    currency: (*code).to_owned(),
                    rate: (*rate).to_owned(),
                })
        })
        .collect();

    RateTable::new(base, "reference values", as_of, rates, RateKind::Reference).ok()
}
