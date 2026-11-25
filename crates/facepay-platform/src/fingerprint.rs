use std::fmt;
use std::str::FromStr;

/// Length in characters of a lower-case SHA-256 certificate fingerprint (32 bytes = 64 hex chars).
pub const CERT_FINGERPRINT_HEX_LEN: usize = 64;

const HEX_LOWER_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Encodes `bytes` as lower-case ASCII hexadecimal.
pub fn hex_lower(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().saturating_mul(2));

    for &byte in bytes {
        encoded.push(HEX_LOWER_DIGITS[usize::from(byte >> 4)] as char);
        encoded.push(HEX_LOWER_DIGITS[usize::from(byte & 0x0f)] as char);
    }

    encoded
}

/// Validation failure when parsing a [`CertFingerprint`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FingerprintError {
    #[error("certificate fingerprint must be {CERT_FINGERPRINT_HEX_LEN} lower-case hex characters")]
    InvalidFormat,
}

/// Validated SHA-256 certificate fingerprint encoded as 64 lower-case ASCII hex characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CertFingerprint(String);

impl CertFingerprint {
    /// Parses and validates a 64-character lower-case hexadecimal SHA-256 fingerprint.
    pub fn parse(value: &str) -> Result<Self, FingerprintError> {
        if !Self::is_valid_hex(value) {
            return Err(FingerprintError::InvalidFormat);
        }

        Ok(Self(value.to_owned()))
    }

    /// Encodes a 32-byte SHA-256 digest as a [`CertFingerprint`].
    pub fn from_sha256_digest(digest: &[u8; 32]) -> Self {
        Self(hex_lower(digest))
    }

    /// Returns `true` when `value` is exactly 64 lower-case ASCII hex characters (`0-9`, `a-f`).
    pub fn is_valid_hex(value: &str) -> bool {
        value.len() == CERT_FINGERPRINT_HEX_LEN
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }

    /// Returns the full 64-character lower-case hex fingerprint.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the first `len` characters (clamped to the fingerprint length) for safe logging.
    pub fn prefix(
        &self,
        len: usize,
    ) -> &str {
        &self.0[..len.min(self.0.len())]
    }
}

impl AsRef<str> for CertFingerprint {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for CertFingerprint {
    fn fmt(
        &self,
        formatter: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for CertFingerprint {
    type Err = FingerprintError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_lower_encodes_bytes_in_lowercase() {
        assert_eq!(hex_lower(&[]), "");
        assert_eq!(hex_lower(&[0x00, 0x0a, 0x9f, 0xff]), "000a9fff");
    }

    #[test]
    fn cert_fingerprint_validates_parses_and_prefixes() {
        let valid = "0123456789abcdef".repeat(4);
        let parsed = CertFingerprint::parse(&valid).unwrap();

        assert!(CertFingerprint::is_valid_hex(&valid));
        assert_eq!(parsed.as_str(), valid);
        assert_eq!(parsed.as_ref(), valid.as_str());
        assert_eq!(parsed.to_string(), valid);
        assert_eq!(parsed.prefix(8), "01234567");
        assert_eq!(parsed.prefix(999), valid);
        assert_eq!(valid.parse::<CertFingerprint>(), Ok(parsed));

        let from_digest = CertFingerprint::from_sha256_digest(&[0xab; 32]);

        assert_eq!(from_digest.as_str(), "ab".repeat(32));
        assert_eq!(from_digest.prefix(4), "abab");
    }

    #[test]
    fn cert_fingerprint_rejects_invalid_formats() {
        let cases = [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            "A".repeat(64),
            format!("{}g", "a".repeat(63)),
            format!("{} ", "a".repeat(63)),
        ];

        for bad in cases {
            assert!(!CertFingerprint::is_valid_hex(&bad), "{bad:?}");
            assert_eq!(
                CertFingerprint::parse(&bad),
                Err(FingerprintError::InvalidFormat),
                "{bad:?}"
            );
        }
    }
}
