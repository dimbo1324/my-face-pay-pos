use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use facepay_platform::Secret;
use hmac::Hmac;
use hmac::KeyInit;
use hmac::Mac;
use sha2::Sha256;
use std::path::Path;
use std::path::PathBuf;
use zeroize::Zeroizing;

/// Marks a digest written by [`DigestKey`]. An entry without it (the unkeyed SHA-256 that
/// older gateways stored) can never match.
const DIGEST_PREFIX: &str = "hmac-sha256.v1:";

/// Domain separation: the label is the first length-prefixed field of every MAC input, so a
/// digest made for one use can never verify for the other under the same key.
const TERMINAL_LABEL: &[u8] = b"facepay/terminal-enrollment/v1";

const BANK_LABEL: &[u8] = b"facepay/bank-enrollment/v1";

#[derive(Debug, thiserror::Error)]
pub enum DigestKeyError {
    #[error(
        "the enrollment digest key is not configured: set enrollment_digest_key or enrollment_digest_key_file"
    )]
    Missing,
    #[error("set only one of enrollment_digest_key and enrollment_digest_key_file")]
    Ambiguous,
    #[error("the enrollment digest key must be at least {minimum} bytes")]
    TooShort { minimum: usize },
    #[error("the enrollment digest key is trivially weak: all its bytes are equal")]
    Weak,
    #[error("the enrollment digest key must be standard base64")]
    NotBase64,
    #[error("the enrollment digest key file {path} cannot be read: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
}

/// The server secret that keys the digest of an enrollment body in the idempotency store.
///
/// The digest lets a retry be told from a different request that reuses the key. Unkeyed, it
/// would let anyone who can read the store confirm a guessed face image, so it is an
/// HMAC-SHA-256 under this key. The key is never logged or shown in `Debug`. Changing it
/// makes digests that are still in the store (at most 24 hours old) stop matching: a retry
/// of such a request is refused as a key reuse.
#[derive(Clone)]
pub struct DigestKey(Zeroizing<Vec<u8>>);

impl DigestKey {
    /// The shortest accepted key, the size of the SHA-256 output.
    pub const MINIMUM_BYTES: usize = 32;

    /// Wraps raw key bytes. There is no default key: callers, tests included, supply one.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, DigestKeyError> {
        let bytes = Zeroizing::new(bytes);

        if bytes.len() < Self::MINIMUM_BYTES {
            return Err(DigestKeyError::TooShort {
                minimum: Self::MINIMUM_BYTES,
            });
        }

        if bytes.windows(2).all(|pair| pair[0] == pair[1]) {
            return Err(DigestKeyError::Weak);
        }

        Ok(Self(bytes))
    }

    /// Parses a standard base64 key; surrounding whitespace (a trailing newline in a file)
    /// is ignored.
    pub fn from_base64(text: &str) -> Result<Self, DigestKeyError> {
        let bytes = STANDARD
            .decode(text.trim())
            .map_err(|_| DigestKeyError::NotBase64)?;

        Self::from_bytes(bytes)
    }

    /// Loads the key from the configured value or file; exactly one must be set.
    #[tracing::instrument(skip_all, fields(from_file = file.is_some()))]
    pub fn from_settings(
        value: Option<&Secret>,
        file: Option<&PathBuf>,
    ) -> Result<Self, DigestKeyError> {
        match (value, file) {
            (Some(_), Some(_)) => Err(DigestKeyError::Ambiguous),
            (None, None) => Err(DigestKeyError::Missing),
            (Some(value), None) => Self::from_base64(value.expose()),
            (None, Some(path)) => Self::from_base64(&Self::read(path)?),
        }
    }

    /// The file's text is wiped from memory when it is dropped, like the key decoded from it.
    fn read(path: &Path) -> Result<Zeroizing<String>, DigestKeyError> {
        std::fs::read_to_string(path)
            .map(Zeroizing::new)
            .map_err(|source| DigestKeyError::Read {
                path: path.display().to_string(),
                source,
            })
    }

    fn keyed(
        &self,
        label: &[u8],
    ) -> Option<Hmac<Sha256>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0).ok()?;

        Self::feed(&mut mac, label);

        Some(mac)
    }

    fn feed(
        mac: &mut Hmac<Sha256>,
        field: &[u8],
    ) {
        mac.update(&(field.len() as u64).to_be_bytes());
        mac.update(field);
    }

    fn stored_form(mac: Hmac<Sha256>) -> String {
        format!(
            "{DIGEST_PREFIX}{}",
            STANDARD.encode(mac.finalize().into_bytes())
        )
    }

    /// The stored form of the digest of `body`, or `None` if the MAC cannot be built (it
    /// accepts every key length, so this does not happen).
    pub(crate) fn digest(
        &self,
        body: &[u8],
    ) -> Option<String> {
        let mut mac = self.keyed(TERMINAL_LABEL)?;

        Self::feed(&mut mac, body);

        Some(Self::stored_form(mac))
    }

    /// The stored form of the digest of several fields, each prefixed with its length so no
    /// two requests share a digest by shifting bytes between fields. The fields are fed to
    /// the MAC one by one, so a large field is not copied.
    pub(crate) fn digest_fields(
        &self,
        fields: &[&[u8]],
    ) -> Option<String> {
        self.keyed_over_fields(fields).map(Self::stored_form)
    }

    fn keyed_over_fields(
        &self,
        fields: &[&[u8]],
    ) -> Option<Hmac<Sha256>> {
        let mut mac = self.keyed(BANK_LABEL)?;

        for field in fields {
            Self::feed(&mut mac, field);
        }

        Some(mac)
    }

    /// Whether `stored` is the digest of `body` under this key. The comparison runs in
    /// constant time. An entry in any other format (an unkeyed digest from an older gateway)
    /// does not match.
    pub(crate) fn matches(
        &self,
        body: &[u8],
        stored: &str,
    ) -> bool {
        let Some(mut mac) = self.keyed(TERMINAL_LABEL) else {
            return false;
        };

        Self::feed(&mut mac, body);

        Self::verifies(mac, stored)
    }

    /// Whether `stored` is [`Self::digest_fields`] of `fields`; the same rules as
    /// [`Self::matches`].
    pub(crate) fn matches_fields(
        &self,
        fields: &[&[u8]],
        stored: &str,
    ) -> bool {
        self.keyed_over_fields(fields)
            .is_some_and(|mac| Self::verifies(mac, stored))
    }

    fn verifies(
        mac: Hmac<Sha256>,
        stored: &str,
    ) -> bool {
        let Some(encoded) = stored.strip_prefix(DIGEST_PREFIX) else {
            return false;
        };
        let Ok(tag) = STANDARD.decode(encoded) else {
            return false;
        };

        mac.verify_slice(&tag).is_ok()
    }
}

impl std::fmt::Debug for DigestKey {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("DigestKey(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use sha2::Digest;

    fn varied() -> [u8; 32] {
        std::array::from_fn(|index| u8::try_from(index).unwrap_or(0) ^ 0xa5)
    }

    fn key(byte: u8) -> DigestKey {
        let bytes = (0_u8..32).map(|index| byte.wrapping_add(index)).collect();

        DigestKey::from_bytes(bytes).unwrap()
    }

    #[test]
    fn the_two_uses_digest_the_same_input_differently() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let terminal = key(1).digest(b"body").unwrap();
        let bank = key(1).digest_fields(&[b"body"]).unwrap();

        assert_ne!(terminal, bank);
        assert!(!key(1).matches(b"body", &bank));
        assert!(!key(1).matches_fields(&[b"body"], &terminal));
    }

    #[test]
    fn a_trivially_weak_key_is_rejected() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for length in [DigestKey::MINIMUM_BYTES, 64] {
            for byte in [0_u8, 0x5a, 0xff] {
                let error = DigestKey::from_bytes(vec![byte; length]).unwrap_err();

                assert!(matches!(error, DigestKeyError::Weak));
            }
        }

        let mut almost_equal = vec![0x42_u8; DigestKey::MINIMUM_BYTES];

        almost_equal[DigestKey::MINIMUM_BYTES - 1] = 0x43;

        assert!(DigestKey::from_bytes(almost_equal).is_ok());
    }

    #[test]
    fn the_same_body_and_key_give_the_same_digest() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(key(1).digest(b"body"), key(1).digest(b"body"));
    }

    #[test]
    fn another_body_gives_another_digest() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_ne!(key(1).digest(b"body"), key(1).digest(b"other"));
    }

    #[test]
    fn another_key_gives_another_digest() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_ne!(key(1).digest(b"body"), key(2).digest(b"body"));
    }

    #[test]
    fn a_digest_matches_its_own_body_only() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let stored = key(1).digest(b"body").unwrap();

        assert!(key(1).matches(b"body", &stored));
        assert!(!key(1).matches(b"other", &stored));
        assert!(!key(2).matches(b"body", &stored));
    }

    #[test]
    fn an_unkeyed_digest_of_an_older_gateway_never_matches() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let legacy = STANDARD.encode(Sha256::digest(b"body"));

        assert!(!key(1).matches(b"body", &legacy));
        assert!(!key(1).matches(b"body", ""));
        assert!(!key(1).matches(b"body", &format!("{DIGEST_PREFIX}not base64!")));
    }

    #[test]
    fn fields_are_keyed_and_length_prefixed() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let stored = key(1).digest_fields(&[b"ab", b"c"]).unwrap();

        assert!(stored.starts_with(DIGEST_PREFIX));
        assert!(key(1).matches_fields(&[b"ab", b"c"], &stored));
        assert!(!key(1).matches_fields(&[b"a", b"bc"], &stored));
        assert!(!key(1).matches_fields(&[b"abc"], &stored));
        assert!(!key(2).matches_fields(&[b"ab", b"c"], &stored));
    }

    #[test]
    fn an_unkeyed_digest_never_matches_fields() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let legacy = STANDARD.encode(Sha256::digest(b"body"));

        assert!(!key(1).matches_fields(&[b"body"], &legacy));
        assert!(!key(1).matches_fields(&[b"body"], ""));
    }

    #[test]
    fn a_short_key_is_rejected() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for length in [0, 1, DigestKey::MINIMUM_BYTES - 1] {
            let bytes = (0..length)
                .map(|index| u8::try_from(index).unwrap_or(0))
                .collect();
            let error = DigestKey::from_bytes(bytes).unwrap_err();

            assert!(matches!(error, DigestKeyError::TooShort { minimum: 32 }));
        }

        assert!(DigestKey::from_bytes(varied().to_vec()).is_ok());
    }

    #[test]
    fn base64_keys_are_parsed_and_checked() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let long = STANDARD.encode(varied());
        let short = STANDARD.encode([9_u8; 16]);
        let weak = STANDARD.encode([0xaa_u8; DigestKey::MINIMUM_BYTES]);

        assert!(DigestKey::from_base64(&format!("  {long}\r\n")).is_ok());
        assert!(matches!(
            DigestKey::from_base64(&short),
            Err(DigestKeyError::TooShort { minimum: 32 })
        ));
        assert!(matches!(
            DigestKey::from_base64(&weak),
            Err(DigestKeyError::Weak)
        ));
        assert!(matches!(
            DigestKey::from_base64("***"),
            Err(DigestKeyError::NotBase64)
        ));
        assert!(matches!(
            DigestKey::from_base64(&format!("{} {}", &long[..10], &long[10..])),
            Err(DigestKeyError::NotBase64)
        ));
    }

    #[test]
    fn settings_need_exactly_one_source() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let value = Secret::new(STANDARD.encode(varied()));
        let file = PathBuf::from("unused");

        assert!(DigestKey::from_settings(Some(&value), None).is_ok());
        assert!(matches!(
            DigestKey::from_settings(None, None),
            Err(DigestKeyError::Missing)
        ));
        assert!(matches!(
            DigestKey::from_settings(Some(&value), Some(&file)),
            Err(DigestKeyError::Ambiguous)
        ));
    }

    #[test]
    fn a_key_file_is_read_and_a_missing_one_fails() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("digest.key");

        std::fs::write(&path, format!("{}\n", STANDARD.encode(varied()))).unwrap();

        assert!(DigestKey::from_settings(None, Some(&path)).is_ok());
        assert!(matches!(
            DigestKey::from_settings(None, Some(&directory.path().join("absent"))),
            Err(DigestKeyError::Read { .. })
        ));
    }

    #[test]
    fn debug_output_hides_the_key() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(format!("{:?}", key(1)), "DigestKey(<redacted>)");
    }

    #[test]
    fn cross_channel_domain_separation_holds_for_empty_and_multi_field_inputs() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let secret = key(7);
        let terminal_empty = secret.digest(b"").unwrap();
        let bank_none = secret.digest_fields(&[]).unwrap();
        let bank_one_empty = secret.digest_fields(&[b""]).unwrap();
        let bank_two_empty = secret.digest_fields(&[b"", b""]).unwrap();

        assert_ne!(terminal_empty, bank_none);
        assert_ne!(terminal_empty, bank_one_empty);
        assert_ne!(bank_none, bank_one_empty);
        assert_ne!(bank_one_empty, bank_two_empty);
        assert!(!secret.matches(b"", &bank_one_empty));
        assert!(!secret.matches_fields(&[b""], &terminal_empty));
    }

    #[test]
    fn tampered_truncated_or_extended_tags_never_verify() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let secret = key(3);
        let stored = secret.digest(b"face-payload").unwrap();
        let encoded = stored.strip_prefix(DIGEST_PREFIX).unwrap();
        let raw = STANDARD.decode(encoded).unwrap();
        let mut flipped = raw.clone();

        flipped[0] ^= 0x01;

        let mut extended = raw.clone();

        extended.push(0x00);

        let tampered_cases = [
            format!("{DIGEST_PREFIX}{}", STANDARD.encode(&flipped)),
            format!("{DIGEST_PREFIX}{}", STANDARD.encode(&raw[..raw.len() - 1])),
            format!("{DIGEST_PREFIX}{}", STANDARD.encode(&extended)),
            format!("hmac-sha256.v2:{encoded}"),
        ];

        for candidate in &tampered_cases {
            assert!(!secret.matches(b"face-payload", candidate), "{candidate}");
        }
    }
}
