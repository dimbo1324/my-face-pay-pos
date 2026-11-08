//! NATS subjects and JetStream streams. Names follow `facepay.<domain>.<version>.<action>`
//! so a breaking change moves to a new version segment instead of changing a payload in
//! place.

/// A NATS subject and how it is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject {
    name: &'static str,
    kind: SubjectKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubjectKind {
    /// Request-reply: the caller waits for one answer.
    RequestReply,
    /// Fire and forget into a JetStream stream.
    Event,
}

/// A JetStream stream with its retention in days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JetStreamStream {
    name: &'static str,
    subject_filter: &'static str,
    retention_days: u32,
}

impl Subject {
    pub const EXTRACT: Self = Self::request("facepay.biometrics.v1.extract");

    pub const EXTRACT_PHOTO: Self = Self::request("facepay.biometrics.v1.extract_photo");

    pub const IDENTIFY: Self = Self::request("facepay.identity.v1.identify");

    pub const ENROLL: Self = Self::request("facepay.identity.v1.enroll");

    pub const REVOKE: Self = Self::request("facepay.identity.v1.revoke");

    pub const ERASE: Self = Self::request("facepay.identity.v1.erase");

    pub const PAYMENT_SALE: Self = Self::request("facepay.payments.v1.sale");

    pub const PAYMENT_VOID: Self = Self::request("facepay.payments.v1.void");

    pub const PAYMENT_STATUS: Self = Self::request("facepay.payments.v1.status");

    pub const AUDIT_EVENT: Self = Self::event("facepay.audit.v1.event");

    pub const ALL: [Self; 10] = [
        Self::EXTRACT,
        Self::EXTRACT_PHOTO,
        Self::IDENTIFY,
        Self::ENROLL,
        Self::REVOKE,
        Self::ERASE,
        Self::PAYMENT_SALE,
        Self::PAYMENT_VOID,
        Self::PAYMENT_STATUS,
        Self::AUDIT_EVENT,
    ];

    const fn request(name: &'static str) -> Self {
        Self {
            name,
            kind: SubjectKind::RequestReply,
        }
    }

    const fn event(name: &'static str) -> Self {
        Self {
            name,
            kind: SubjectKind::Event,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn is_request_reply(&self) -> bool {
        matches!(self.kind, SubjectKind::RequestReply)
    }
}

impl JetStreamStream {
    /// Audit events; kept long enough for dispute handling, then dropped.
    pub const AUDIT: Self = Self {
        name: "AUDIT",
        subject_filter: "facepay.audit.v1.>",
        retention_days: 365,
    };

    /// Key-value bucket names live next to the streams that need them.
    pub const NONCE_BUCKET: &'static str = "FACEPAY_NONCES";

    pub const IDEMPOTENCY_BUCKET: &'static str = "FACEPAY_IDEMPOTENCY";

    /// Identification decisions that may authorise one payment; entries live 120 s.
    pub const DECISION_BUCKET: &'static str = "FACEPAY_DECISIONS";

    /// Receipts of consumed decisions; they outlive the decisions so that a decision cannot
    /// be spent after it expired, and so that a retried payment is recognised.
    pub const DECISION_RECEIPT_BUCKET: &'static str = "FACEPAY_DECISION_RECEIPTS";

    /// Audit events the gateway could not publish yet; each entry is removed once the AUDIT
    /// stream has acknowledged it. The bucket has no expiry: an event is never dropped by time.
    pub const AUDIT_OUTBOX_BUCKET: &'static str = "FACEPAY_AUDIT_OUTBOX";

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn subject_filter(&self) -> &'static str {
        self.subject_filter
    }

    pub const fn retention_days(&self) -> u32 {
        self.retention_days
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_subject_is_versioned_and_unique() {
        let names: HashSet<_> = Subject::ALL.iter().map(Subject::name).collect();

        assert_eq!(names.len(), Subject::ALL.len());

        for subject in Subject::ALL {
            let parts: Vec<_> = subject.name().split('.').collect();

            assert_eq!(parts.len(), 4, "{}", subject.name());
            assert_eq!(parts[0], "facepay");
            assert!(parts[2].starts_with('v') && parts[2][1..].parse::<u32>().is_ok());
        }
    }

    #[test]
    fn biometric_calls_wait_for_an_answer_and_audit_does_not() {
        assert!(Subject::EXTRACT.is_request_reply());
        assert!(Subject::EXTRACT_PHOTO.is_request_reply());
        assert!(Subject::IDENTIFY.is_request_reply());
        assert!(!Subject::AUDIT_EVENT.is_request_reply());
    }

    #[test]
    fn the_audit_stream_captures_the_audit_subject() {
        let prefix = JetStreamStream::AUDIT
            .subject_filter()
            .trim_end_matches('>');

        assert!(Subject::AUDIT_EVENT.name().starts_with(prefix));
        assert_eq!(JetStreamStream::AUDIT.retention_days(), 365);
        assert_eq!(JetStreamStream::AUDIT.name(), "AUDIT");
    }

    #[test]
    fn key_value_buckets_are_named_distinctly() {
        assert_ne!(
            JetStreamStream::NONCE_BUCKET,
            JetStreamStream::IDEMPOTENCY_BUCKET
        );
        assert_ne!(
            JetStreamStream::AUDIT_OUTBOX_BUCKET,
            JetStreamStream::DECISION_BUCKET
        );
    }
}
