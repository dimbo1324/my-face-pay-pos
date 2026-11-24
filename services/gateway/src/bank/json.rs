//! JSON shapes of the bank API (`contracts/openapi/bank-v1.yaml`) and their validation.

use crate::api::CONSENT_SKEW_SECONDS;
use crate::api::MAX_CONSENT_VERSION;
use crate::api::is_token_byte;
use crate::bank::error::BankErrorKind;
use crate::digest_key::DigestKey;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use facepay_proto::facepay::biometrics::v1::PhotoFormat;
use facepay_store::Consent;
use facepay_store::CustomerRecord;
use serde::Deserialize;
use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const MAX_CUSTOMER_REF: usize = 128;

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
    /// Keyed digest (HMAC-SHA-256 under the gateway's `DigestKey`, `hmac-sha256.v1:` form) of
    /// the canonical request: a retry must repeat it exactly. An entry written by an older
    /// gateway holds an unkeyed SHA-256 instead; it never matches, so a request that reuses
    /// such a key is refused as a key reuse until the entry expires (at most 24 hours).
    pub(crate) request_digest: String,
}

/// A customer reference is a bank-chosen pseudonym: short, printable, no spaces.
pub(crate) fn valid_customer_ref(reference: &str) -> bool {
    (1..=MAX_CUSTOMER_REF).contains(&reference.len()) && reference.bytes().all(is_token_byte)
}

fn rfc3339(unix: i64) -> Result<String, BankErrorKind> {
    OffsetDateTime::from_unix_timestamp(unix)
        .ok()
        .and_then(|moment| moment.format(&Rfc3339).ok())
        .ok_or(BankErrorKind::TemporarilyUnavailable)
}

impl ValidEnrollment {
    /// Keyed digest over the customer reference, the consent, the format and the photo bytes,
    /// each length-prefixed so no two requests share a digest by shifting bytes between
    /// fields. `None` if the MAC cannot be built, which is an outage, never "no digest".
    pub(crate) fn digest(
        &self,
        key: &DigestKey,
    ) -> Option<String> {
        self.with_fields(|fields| key.digest_fields(fields))
    }

    /// Whether `stored` is this request's digest under `key`. An unkeyed digest of an older
    /// gateway never matches.
    pub(crate) fn matches_digest(
        &self,
        key: &DigestKey,
        stored: &str,
    ) -> bool {
        self.with_fields(|fields| key.matches_fields(fields, stored))
    }

    fn with_fields<T>(
        &self,
        use_fields: impl FnOnce(&[&[u8]]) -> T,
    ) -> T {
        let granted_at = self.consent.granted_at_unix.to_be_bytes();
        let format = (self.format as i32).to_be_bytes();

        use_fields(&[
            self.customer_ref.as_bytes(),
            self.consent.version.as_bytes(),
            &granted_at,
            &format,
            &self.photo,
        ])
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

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use sha2::Digest;
    use sha2::Sha256;

    fn key(byte: u8) -> DigestKey {
        DigestKey::from_bytes((0_u8..32).map(|index| index.wrapping_add(byte)).collect()).unwrap()
    }

    fn enrollment(photo: &[u8]) -> ValidEnrollment {
        ValidEnrollment {
            customer_ref: "customer-1".to_owned(),
            consent: Consent {
                version: "v1".to_owned(),
                granted_at_unix: 1_700_000_000,
            },
            format: PhotoFormat::Jpeg,
            photo: photo.to_vec(),
        }
    }

    #[test]
    fn the_digest_is_keyed_and_in_the_shared_format() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let request = enrollment(b"photo");
        let first = request.digest(&key(1)).unwrap();

        assert!(first.starts_with("hmac-sha256.v1:"));
        assert_eq!(request.digest(&key(1)).unwrap(), first);
        assert_ne!(request.digest(&key(2)).unwrap(), first);
        assert!(request.matches_digest(&key(1), &first));
        assert!(!request.matches_digest(&key(2), &first));
    }

    #[test]
    fn another_request_does_not_match_the_stored_digest() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let stored = enrollment(b"photo").digest(&key(1)).unwrap();
        let mut other_reference = enrollment(b"photo");

        other_reference.customer_ref = "customer-2".to_owned();

        let mut other_consent = enrollment(b"photo");

        other_consent.consent.granted_at_unix += 1;

        let mut other_format = enrollment(b"photo");

        other_format.format = PhotoFormat::Png;

        for other in [
            enrollment(b"other photo"),
            other_reference,
            other_consent,
            other_format,
        ] {
            assert!(!other.matches_digest(&key(1), &stored));
        }
    }

    #[test]
    fn the_digest_does_not_contain_the_unkeyed_hash_of_the_photo() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let digest = enrollment(b"photo").digest(&key(1)).unwrap();

        assert!(!digest.contains(&STANDARD.encode(Sha256::digest(b"photo"))));
    }

    #[test]
    fn an_unkeyed_digest_of_an_older_gateway_never_matches() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let request = enrollment(b"photo");
        let mut hasher = Sha256::new();
        let mut field = |bytes: &[u8]| {
            hasher.update((bytes.len() as u64).to_be_bytes());
            hasher.update(bytes);
        };

        field(request.customer_ref.as_bytes());
        field(request.consent.version.as_bytes());
        field(&request.consent.granted_at_unix.to_be_bytes());
        field(&(request.format as i32).to_be_bytes());
        field(&request.photo);

        let legacy = STANDARD.encode(hasher.finalize());

        assert!(!request.matches_digest(&key(1), &legacy));
        assert!(!request.matches_digest(&key(1), ""));
    }

    #[test]
    fn a_stored_enrollment_with_a_legacy_digest_still_deserializes() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let stored: StoredEnrollment = serde_json::from_str(
            r#"{"customerRef":"customer-1","userId":"u","requestDigest":"AAAA"}"#,
        )
        .unwrap();

        assert!(!enrollment(b"photo").matches_digest(&key(1), &stored.request_digest));
    }

    fn request_json(
        customer_ref: &str,
        granted: bool,
        granted_at: &str,
        format: &str,
        data_base64: &str,
    ) -> EnrollmentRequestJson {
        serde_json::from_value(serde_json::json!({
            "customerRef": customer_ref,
            "consent": {
                "granted": granted,
                "version": "v1",
                "grantedAt": granted_at,
            },
            "photo": {
                "format": format,
                "dataBase64": data_base64,
            },
        }))
        .unwrap()
    }

    #[test]
    fn customer_ref_enforces_token_charset_and_length_bounds() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let max_len = "a".repeat(MAX_CUSTOMER_REF);
        let too_long = "a".repeat(MAX_CUSTOMER_REF + 1);

        for good in ["a", "cust_01:branch-2.ref", max_len.as_str()] {
            assert!(valid_customer_ref(good), "{good}");
        }

        for bad in [
            "",
            too_long.as_str(),
            "has space",
            "bad\nline",
            "bad\rline",
            "bad\0null",
            "bad\x07bell",
            "a/b",
            "a=b",
            "a@b",
            "café",
        ] {
            assert!(!valid_customer_ref(bad), "{bad:?}");
        }
    }

    #[test]
    fn enrollment_validation_enforces_consent_skew_format_and_unknown_fields() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        // 2027-01-15T08:00:00Z
        let now = 1_800_000_000;
        let at_limit = "2027-01-15T08:05:00Z";
        let past_limit = "2027-01-15T08:05:01Z";
        let photo = STANDARD.encode([1_u8, 2, 3, 4]);

        assert!(
            request_json("cust-1", true, at_limit, "jpeg", &photo)
                .validate(64, now)
                .is_ok()
        );
        assert!(
            request_json("cust-1", true, at_limit, "png", &photo)
                .validate(64, now)
                .is_ok()
        );
        assert_eq!(
            request_json("cust-1", false, at_limit, "png", &photo)
                .validate(64, now)
                .unwrap_err(),
            BankErrorKind::ConsentRequired
        );
        assert_eq!(
            request_json("cust-1", true, past_limit, "png", &photo)
                .validate(64, now)
                .unwrap_err(),
            BankErrorKind::InvalidRequest
        );
        assert_eq!(
            request_json("cust-1", true, "not-a-date", "png", &photo)
                .validate(64, now)
                .unwrap_err(),
            BankErrorKind::InvalidRequest
        );
        assert_eq!(
            request_json("bad ref", true, at_limit, "png", &photo)
                .validate(64, now)
                .unwrap_err(),
            BankErrorKind::InvalidRequest
        );

        for bad_format in ["webp", "JPEG", "PNG", ""] {
            assert_eq!(
                request_json("cust-1", true, at_limit, bad_format, &photo)
                    .validate(64, now)
                    .unwrap_err(),
                BankErrorKind::InvalidRequest
            );
        }

        for bad_photo in ["", "not base64!"] {
            assert_eq!(
                request_json("cust-1", true, at_limit, "png", bad_photo)
                    .validate(64, now)
                    .unwrap_err(),
                BankErrorKind::InvalidRequest
            );
        }

        let extra_field = serde_json::json!({
            "customerRef": "cust-1",
            "consent": { "granted": true, "version": "v1", "grantedAt": at_limit },
            "photo": { "format": "png", "dataBase64": photo },
            "extra": true,
        });

        assert!(serde_json::from_value::<EnrollmentRequestJson>(extra_field).is_err());
    }

    #[test]
    fn enrollment_validation_enforces_exact_photo_byte_limit() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let now = 1_800_000_000;
        let granted_at = "2027-01-15T08:00:00Z";
        let max_bytes = 10;
        let exact = STANDARD.encode(vec![0xab_u8; max_bytes]);
        let one_over = STANDARD.encode(vec![0xab_u8; max_bytes + 1]);
        let huge = STANDARD.encode(vec![0xab_u8; max_bytes + 100]);

        let valid = request_json("cust-1", true, granted_at, "jpeg", &exact)
            .validate(max_bytes, now)
            .unwrap();

        assert_eq!(valid.photo.len(), max_bytes);
        assert!(!format!("{valid:?}").contains("171"));
        assert_eq!(
            request_json("cust-1", true, granted_at, "jpeg", &one_over)
                .validate(max_bytes, now)
                .unwrap_err(),
            BankErrorKind::PayloadTooLarge
        );
        assert_eq!(
            request_json("cust-1", true, granted_at, "jpeg", &huge)
                .validate(max_bytes, now)
                .unwrap_err(),
            BankErrorKind::PayloadTooLarge
        );
    }
}
