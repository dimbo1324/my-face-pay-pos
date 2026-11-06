//! JSON shapes of the bank API (`contracts/openapi/bank-v1.yaml`) and their validation.

use crate::bank::error::BankErrorKind;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use facepay_proto::facepay::biometrics::v1::PhotoFormat;
use facepay_store::Consent;
use facepay_store::CustomerRecord;
use serde::Deserialize;
use serde::Serialize;
use sha2::Digest;
use sha2::Sha256;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const MAX_CUSTOMER_REF: usize = 128;

const MAX_CONSENT_VERSION: usize = 64;

/// How far ahead of the gateway clock a consent moment may lie (clock skew).
const CONSENT_SKEW_SECONDS: i64 = 300;

// No `Debug` on the types that hold the photo: a stray `{:?}` must not be able to print it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EnrollmentRequestJson {
    customer_ref: String,
    consent: ConsentJson,
    photo: PhotoJson,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConsentJson {
    granted: bool,
    version: String,
    granted_at: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PhotoJson {
    format: String,
    data_base64: String,
}

/// An enrollment request that passed every check; the photo is still undecoded pixels.
pub(crate) struct ValidEnrollment {
    pub(crate) customer_ref: String,
    pub(crate) consent: Consent,
    pub(crate) format: PhotoFormat,
    pub(crate) photo: Vec<u8>,
}

impl std::fmt::Debug for ValidEnrollment {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("ValidEnrollment")
            .field("photo_bytes", &self.photo.len())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnrolledJson {
    pub(crate) user_id: String,
    pub(crate) status: &'static str,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConsentView {
    version: String,
    granted_at: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnrollmentStatusJson {
    customer_ref: String,
    user_id: String,
    status: &'static str,
    enrolled_at: String,
    consent: ConsentView,
}

/// What a successful enrollment leaves in the idempotency store.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredEnrollment {
    pub(crate) customer_ref: String,
    pub(crate) user_id: String,
    /// SHA-256 (base64) of the canonical request: a retry must repeat it exactly.
    pub(crate) request_digest: String,
}

/// A customer reference is a bank-chosen pseudonym: short, printable, no spaces.
pub(crate) fn valid_customer_ref(reference: &str) -> bool {
    (1..=MAX_CUSTOMER_REF).contains(&reference.len()) && reference.bytes().all(is_token_byte)
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
}

fn rfc3339(unix: i64) -> Result<String, BankErrorKind> {
    OffsetDateTime::from_unix_timestamp(unix)
        .ok()
        .and_then(|moment| moment.format(&Rfc3339).ok())
        .ok_or(BankErrorKind::TemporarilyUnavailable)
}

impl ValidEnrollment {
    /// SHA-256 over the customer reference, the consent, the format and the photo bytes, each
    /// length-prefixed so no two requests share a digest by shifting bytes between fields.
    pub(crate) fn digest(&self) -> String {
        let mut hasher = Sha256::new();
        let mut field = |bytes: &[u8]| {
            hasher.update((bytes.len() as u64).to_be_bytes());
            hasher.update(bytes);
        };

        field(self.customer_ref.as_bytes());
        field(self.consent.version.as_bytes());
        field(&self.consent.granted_at_unix.to_be_bytes());
        field(&(self.format as i32).to_be_bytes());
        field(&self.photo);

        STANDARD.encode(hasher.finalize())
    }
}

impl EnrollmentRequestJson {
    /// Checks the request against the contract and the photo size limit.
    pub(crate) fn validate(
        self,
        max_photo_bytes: usize,
        now_unix: i64,
    ) -> Result<ValidEnrollment, BankErrorKind> {
        if !valid_customer_ref(&self.customer_ref)
            || self.consent.version.is_empty()
            || self.consent.version.len() > MAX_CONSENT_VERSION
            || !self.consent.version.bytes().all(is_token_byte)
        {
            return Err(BankErrorKind::InvalidRequest);
        }

        let granted_at = OffsetDateTime::parse(&self.consent.granted_at, &Rfc3339)
            .map_err(|_| BankErrorKind::InvalidRequest)?
            .unix_timestamp();

        if granted_at > now_unix.saturating_add(CONSENT_SKEW_SECONDS) {
            return Err(BankErrorKind::InvalidRequest);
        }

        if !self.consent.granted {
            return Err(BankErrorKind::ConsentRequired);
        }

        let format = match self.photo.format.as_str() {
            "jpeg" => PhotoFormat::Jpeg,
            "png" => PhotoFormat::Png,
            _ => return Err(BankErrorKind::InvalidRequest),
        };

        if self.photo.data_base64.len() > max_photo_bytes.div_ceil(3) * 4 {
            return Err(BankErrorKind::PayloadTooLarge);
        }

        let photo = STANDARD
            .decode(&self.photo.data_base64)
            .ok()
            .filter(|bytes| !bytes.is_empty())
            .ok_or(BankErrorKind::InvalidRequest)?;

        if photo.len() > max_photo_bytes {
            return Err(BankErrorKind::PayloadTooLarge);
        }

        Ok(ValidEnrollment {
            customer_ref: self.customer_ref,
            consent: Consent {
                version: self.consent.version,
                granted_at_unix: granted_at,
            },
            format,
            photo,
        })
    }
}

impl EnrollmentStatusJson {
    pub(crate) fn new(
        customer_ref: &str,
        record: &CustomerRecord,
    ) -> Result<Self, BankErrorKind> {
        Ok(Self {
            customer_ref: customer_ref.to_owned(),
            user_id: record.user_id.to_string(),
            status: "enrolled",
            enrolled_at: rfc3339(record.enrolled_at_unix)?,
            consent: ConsentView {
                version: record.consent.version.clone(),
                granted_at: rfc3339(record.consent.granted_at_unix)?,
            },
        })
    }
}
