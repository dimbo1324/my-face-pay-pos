//! What the audit service reports to Prometheus: events stored by kind, store failures and
//! dropped events. Event contents are never labels.

use facepay_platform::MetricsRegistry;
use facepay_platform::metrics::Counter;
use facepay_platform::metrics::CounterVec;

/// The audit service's metrics. Cloning shares the series.
#[derive(Debug, Clone)]
pub struct AuditMetrics {
    stored: CounterVec<1>,
    store_failures: Counter,
    dropped: Counter,
    duplicates: Counter,
    unreferenced: Counter,
    refused: Counter,
}

impl AuditMetrics {
    pub fn new(registry: &MetricsRegistry) -> Self {
        Self {
            stored: registry.counter_vec(
                "audit_events_stored",
                "Audit events written to the audit table, by kind",
                ["kind"],
            ),
            store_failures: registry.counter(
                "audit_store_failures",
                "Audit events that could not be written and wait for redelivery",
            ),
            duplicates: registry.counter(
                "audit_duplicate_events",
                "Audit events acknowledged without a row because the event id was already stored",
            ),
            unreferenced: registry.counter(
                "audit_events_unreferenced",
                "Audit events stored without their tenant, terminal, user and template references because the database knows none of them",
            ),
            refused: registry.counter(
                "audit_events_refused",
                "Audit events the table refuses for good, even without references; they are terminated, not redelivered",
            ),
            dropped: registry.counter(
                "audit_events_dropped",
                "Audit events dropped because they carry no usable request id or kind",
            ),
        }
    }

    /// Metrics nobody scrapes, for a consumer started without a registry.
    pub(crate) fn detached() -> Self {
        Self::new(&MetricsRegistry::new())
    }

    /// Counts a stored event; `kind` is the table's kind name, one of a fixed set.
    pub(crate) fn stored(
        &self,
        kind: &str,
    ) {
        let kind = [
            "identification",
            "enrollment",
            "revocation",
            "erasure",
            "access_denied",
            "payment",
            "terminal_admin",
        ]
        .into_iter()
        .find(|known| *known == kind)
        .unwrap_or("other");

        self.stored.inc([kind]);
    }

    pub(crate) fn store_failed(&self) {
        self.store_failures.inc();
    }

    pub(crate) fn duplicate(&self) {
        self.duplicates.inc();
    }

    pub(crate) fn unreferenced(&self) {
        self.unreferenced.inc();
    }

    pub(crate) fn refused(&self) {
        self.refused.inc();
    }

    pub(crate) fn dropped(&self) {
        self.dropped.inc();
    }

    pub fn stored_count(
        &self,
        kind: &'static str,
    ) -> u64 {
        self.stored.get([kind])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_outside_the_table_set_are_other() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = MetricsRegistry::new();
        let metrics = AuditMetrics::new(&registry);

        metrics.stored("payment");
        metrics.stored("4b1f0c1e-unexpected");
        metrics.store_failed();

        let text = registry.render().unwrap();

        assert_eq!(metrics.stored_count("payment"), 1);
        assert!(text.contains(r#"facepay_audit_events_stored_total{kind="other"} 1"#));
        assert!(text.contains("facepay_audit_store_failures_total 1"));
        assert!(!text.contains("4b1f0c1e"));
    }
}
