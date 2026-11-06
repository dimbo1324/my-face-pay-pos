use facepay_platform::Secret;
use sha2::Digest;
use sha2::Sha256;

/// The shortest API key the gateway accepts at startup.
const MIN_KEY_BYTES: usize = 32;

/// Checks the partner API key. Only a SHA-256 digest of the configured key is kept, and both
/// digests are compared in constant time, so neither the key's length nor the position of the
/// first wrong byte shows in the response time.
pub struct ApiKeyAuth {
    digest: [u8; 32],
}

impl std::fmt::Debug for ApiKeyAuth {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("ApiKeyAuth(<redacted>)")
    }
}

impl ApiKeyAuth {
    /// `None` when the key is too short to be a real secret.
    pub fn new(key: &Secret) -> Option<Self> {
        (key.expose().len() >= MIN_KEY_BYTES).then(|| Self {
            digest: Sha256::digest(key.expose().as_bytes()).into(),
        })
    }

    pub fn accepts(
        &self,
        presented: &str,
    ) -> bool {
        let presented: [u8; 32] = Sha256::digest(presented.as_bytes()).into();

        presented
            .iter()
            .zip(&self.digest)
            .fold(0_u8, |difference, (left, right)| {
                difference | (left ^ right)
            })
            == 0
    }
}
