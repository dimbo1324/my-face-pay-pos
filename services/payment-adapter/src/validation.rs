use facepay_proto::facepay::payments::v1::SaleRequest;
use facepay_store::Currency;
use facepay_store::NewPayment;
use sha2::Digest;
use sha2::Sha256;
use std::fmt::Write;
use uuid::Uuid;

/// A sale request that passed every check. The terminal's amount and currency are taken as
/// they are; nothing here, or anywhere in the adapter, derives them from identification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidSale {
    tenant_id: Uuid,
    terminal_id: Uuid,
    user_id: Uuid,
    idempotency_key: String,
    amount_minor: i64,
    currency: Currency,
    merchant_reference: Option<String>,
}

impl ValidSale {
    const MAX_REFERENCE_CHARS: usize = 64;

    const MAX_KEY_CHARS: usize = 64;

    /// `None` when any field is missing, malformed or out of range.
    pub(crate) fn parse(request: &SaleRequest) -> Option<Self> {
        let key = request.idempotency_key.as_str();
        let reference = request.merchant_reference.as_str();

        if key.is_empty()
            || key.len() > Self::MAX_KEY_CHARS
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || request.amount_minor <= 0
            || reference.chars().count() > Self::MAX_REFERENCE_CHARS
            || reference.chars().any(char::is_control)
        {
            return None;
        }

        Some(Self {
            tenant_id: Uuid::parse_str(&request.tenant_id).ok()?,
            terminal_id: Uuid::parse_str(&request.terminal_id).ok()?,
            user_id: Uuid::parse_str(&request.user_id).ok()?,
            idempotency_key: key.to_owned(),
            amount_minor: request.amount_minor,
            currency: Currency::parse(&request.currency)?,
            merchant_reference: (!reference.is_empty()).then(|| reference.to_owned()),
        })
    }

    /// SHA-256, lower-case hex, over every field except the idempotency key. Fields are
    /// length-prefixed so two different requests cannot produce the same input.
    pub(crate) fn fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        let reference = self.merchant_reference.as_deref().unwrap_or_default();

        for field in [
            self.tenant_id.to_string(),
            self.terminal_id.to_string(),
            self.user_id.to_string(),
            self.amount_minor.to_string(),
            self.currency.code().to_owned(),
            reference.to_owned(),
        ] {
            hasher.update((field.len() as u64).to_be_bytes());
            hasher.update(field.as_bytes());
        }

        hasher
            .finalize()
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}");

                hex
            })
    }

    pub(crate) fn into_new_payment(
        self,
        id: Uuid,
    ) -> NewPayment {
        NewPayment {
            id,
            request_hash: self.fingerprint(),
            tenant_id: self.tenant_id,
            terminal_id: self.terminal_id,
            user_id: self.user_id,
            idempotency_key: self.idempotency_key,
            amount_minor: self.amount_minor,
            currency: self.currency,
            merchant_reference: self.merchant_reference,
            trace: None,
        }
    }
}
