use std::time::SystemTime;
use time::OffsetDateTime;
use time::format_description::BorrowedFormatItem;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;

const READABLE: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second] UTC");

const EPOCH_RFC3339: &str = "1970-01-01T00:00:00Z";

const EPOCH_READABLE: &str = "1970-01-01 00:00:00 UTC";

/// An instant rendered in UTC: RFC 3339 at full precision for machines, and to the second
/// with the zone spelled out for people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UtcInstant(OffsetDateTime);

impl UtcInstant {
    /// An instant the calendar cannot hold (before the epoch, past year 9999) reads as the
    /// epoch, which no real operation carries.
    pub(crate) fn new(at: SystemTime) -> Self {
        let nanos = at
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| i128::try_from(elapsed.as_nanos()).ok())
            .unwrap_or(0);

        Self(OffsetDateTime::from_unix_timestamp_nanos(nanos).unwrap_or(OffsetDateTime::UNIX_EPOCH))
    }

    /// `2026-11-21T14:03:12.5Z`.
    pub(crate) fn rfc3339(self) -> String {
        self.0
            .format(&Rfc3339)
            .unwrap_or_else(|_| EPOCH_RFC3339.to_owned())
    }

    /// `2026-11-21 14:03:12 UTC`.
    pub(crate) fn readable(self) -> String {
        self.0
            .format(READABLE)
            .unwrap_or_else(|_| EPOCH_READABLE.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn an_instant_renders_in_utc_with_seconds_and_the_zone() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let at = SystemTime::UNIX_EPOCH + Duration::new(1_795_269_792, 250_000_000);
        let instant = UtcInstant::new(at);

        assert_eq!(instant.rfc3339(), "2026-11-21T14:03:12.25Z");
        assert_eq!(instant.readable(), "2026-11-21 14:03:12 UTC");
    }

    #[test]
    fn an_instant_before_the_epoch_reads_as_the_epoch() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let instant = UtcInstant::new(SystemTime::UNIX_EPOCH - Duration::from_secs(5));

        assert_eq!(instant.rfc3339(), "1970-01-01T00:00:00Z");
    }
}
