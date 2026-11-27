use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::path::Path;
use zeroize::Zeroizing;

/// Minimum length of a symmetric secret key in bytes (256 bits).
pub const MIN_SYMMETRIC_KEY_BYTES: usize = 32;

/// Reasons a symmetric key file was refused.
#[derive(Debug, thiserror::Error)]
pub enum SymmetricKeyError {
    #[error("cannot read key file {path}: {message}")]
    Read { path: String, message: String },
    #[error("key file {path} does not hold standard base64")]
    NotBase64 { path: String },
    #[error("key must be at least {MIN_SYMMETRIC_KEY_BYTES} bytes")]
    TooShort,
    #[error("key must not consist of identical bytes")]
    Uniform,
}

/// A symmetric secret key held in a zeroized buffer; its `Debug` output is redacted.
pub struct SymmetricKey(Zeroizing<Vec<u8>>);

impl std::fmt::Debug for SymmetricKey {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("SymmetricKey(<redacted>)")
    }
}

impl SymmetricKey {
    /// Accepts at least [`MIN_SYMMETRIC_KEY_BYTES`] bytes that are not all the same byte.
    pub fn new(bytes: Vec<u8>) -> Result<Self, SymmetricKeyError> {
        let bytes = Zeroizing::new(bytes);

        if bytes.len() < MIN_SYMMETRIC_KEY_BYTES {
            return Err(SymmetricKeyError::TooShort);
        }

        if bytes.iter().all(|byte| *byte == bytes[0]) {
            return Err(SymmetricKeyError::Uniform);
        }

        Ok(Self(bytes))
    }

    /// Reads a key file holding the key in standard base64 (surrounding whitespace ignored).
    /// Raw bytes are refused: a raw text key that happens to be valid base64 would silently
    /// turn into a different, shorter key.
    pub fn from_file(path: &Path) -> Result<Self, SymmetricKeyError> {
        let raw = Zeroizing::new(std::fs::read_to_string(path).map_err(|error| {
            SymmetricKeyError::Read {
                path: path.display().to_string(),
                message: error.to_string(),
            }
        })?);
        let trimmed = raw.trim();
        let decoded = BASE64
            .decode(trimmed)
            .map_err(|_| SymmetricKeyError::NotBase64 {
                path: path.display().to_string(),
            })?;

        Self::new(decoded)
    }

    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;

    #[test]
    fn reads_base64_keys_and_refuses_raw_and_weak_ones() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let dir = tempfile::TempDir::new().expect("tempdir");
        let key: Vec<u8> = (0u8..32).collect();
        let encoded = dir.path().join("encoded.key");
        let raw = dir.path().join("raw.key");

        std::fs::write(&encoded, format!("{}\n", BASE64.encode(&key))).expect("write");
        std::fs::write(&raw, "a raw key that is not base64 at all!").expect("write");

        assert_eq!(
            SymmetricKey::from_file(&encoded).expect("base64").expose(),
            key
        );
        assert!(matches!(
            SymmetricKey::from_file(&raw),
            Err(SymmetricKeyError::NotBase64 { .. })
        ));
        assert!(matches!(
            SymmetricKey::new(vec![1; 16]),
            Err(SymmetricKeyError::TooShort)
        ));
        assert!(matches!(
            SymmetricKey::new(vec![0xAA; 32]),
            Err(SymmetricKeyError::Uniform)
        ));
        assert!(!format!("{:?}", SymmetricKey::new(key).expect("key")).contains('0'));
    }
}
