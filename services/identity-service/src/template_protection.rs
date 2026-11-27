//! ISO/IEC 24745 cancelable biometric template protection.
//!
//! Binds stored Qdrant face vectors to a per-tenant secret key (loaded from a key file or derived
//! via `OpenBao` / HSM) using a keyed orthogonal transformation composed of a keyed signed
//! permutation followed by chained Householder reflections.
//!
//! Because every signed permutation and Householder reflection is orthogonal:
//! - Cosine similarity and Euclidean distances between templates of the same `(tenant, version)`
//!   are preserved to floating-point precision (zero FAR/FRR degradation).
//! - Templates from different tenants or different key versions are unlinkable (cross-tenant
//!   matching yields near-zero correlation).
//! - Rotating `key_version` or the master key revokes compromised templates and issues fresh,
//!   unlinkable protected templates (renewability / revocability).

use facepay_platform::SymmetricKey;
use hmac::Hmac;
use hmac::KeyInit as _;
use hmac::Mac as _;
use sha2::Sha256;
use std::path::Path;
use uuid::Uuid;

const MAX_KEY_VERSION_CHARS: usize = 32;

const HOUSEHOLDER_REFLECTIONS: u32 = 16;

const DOMAIN_TAG: &str = "facepay.iso24745.householder.v1";

type HmacSha256 = Hmac<Sha256>;

/// Errors returned when configuring or applying biometric template protection.
#[derive(Debug, thiserror::Error)]
pub enum TemplateProtectionError {
    #[error("template protection configuration error: {0}")]
    Configuration(String),
    #[error("cannot protect empty or non-finite embedding")]
    InvalidEmbedding,
}

/// Optional configuration for ISO/IEC 24745 template protection in `identity-service`.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TemplateProtectionConfig {
    /// Path to a base64 file holding a >= 32-byte master key (provisioned by `OpenBao` / HSM).
    pub key_file: std::path::PathBuf,
    /// Monotonic key version (`v1`, `v2`, ...) rotated on compromise to revoke old templates.
    #[serde(default = "default_key_version")]
    pub key_version: String,
}

fn default_key_version() -> String {
    "v1".to_owned()
}

/// Boundary for transforming raw face embeddings into protected templates before Qdrant indexing
/// and search.
pub trait TemplateProtector: Send + Sync + std::fmt::Debug {
    /// The key version the protected vectors are bound to; it names their Qdrant collection,
    /// so they are never compared with raw or differently keyed ones. `None` means vectors are
    /// stored as they come.
    fn key_version(&self) -> Option<&str>;

    fn protect(
        &self,
        tenant_id: Uuid,
        embedding: &[f32],
    ) -> Result<Vec<f32>, TemplateProtectionError>;
}

/// Default no-op protector used when template protection is not configured.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopTemplateProtector;

impl TemplateProtector for NoopTemplateProtector {
    fn key_version(&self) -> Option<&str> {
        None
    }

    fn protect(
        &self,
        _tenant_id: Uuid,
        embedding: &[f32],
    ) -> Result<Vec<f32>, TemplateProtectionError> {
        Ok(embedding.to_vec())
    }
}

/// ISO/IEC 24745 cancelable orthogonal protector backed by a zeroized master key.
pub struct CancelableOrthogonalProtector {
    master_key: SymmetricKey,
    key_version: String,
}

impl std::fmt::Debug for CancelableOrthogonalProtector {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("CancelableOrthogonalProtector")
            .field("key_version", &self.key_version)
            .field("master_key", &"<redacted>")
            .finish()
    }
}

impl CancelableOrthogonalProtector {
    /// Validates `master_key` (>= 32 bytes, non-uniform) and `key_version` (1 to 32 lowercase
    /// letters, digits or `_`: it names the collection verbatim, so two versions never share
    /// one).
    pub fn new(
        master_key: Vec<u8>,
        key_version: impl Into<String>,
    ) -> Result<Self, TemplateProtectionError> {
        let master_key = SymmetricKey::new(master_key).map_err(|error| Self::refused(&error))?;

        Self::with_key(master_key, key_version)
    }

    /// Loads a base64-encoded master key of at least 32 bytes from `path`.
    pub fn from_key_file(
        path: &Path,
        key_version: impl Into<String>,
    ) -> Result<Self, TemplateProtectionError> {
        let master_key = SymmetricKey::from_file(path).map_err(|error| Self::refused(&error))?;

        Self::with_key(master_key, key_version)
    }

    fn with_key(
        master_key: SymmetricKey,
        key_version: impl Into<String>,
    ) -> Result<Self, TemplateProtectionError> {
        let key_version = key_version.into().trim().to_owned();
        let valid = !key_version.is_empty()
            && key_version.len() <= MAX_KEY_VERSION_CHARS
            && key_version
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');

        if !valid {
            return Err(TemplateProtectionError::Configuration(format!(
                "key_version must be 1..={MAX_KEY_VERSION_CHARS} lowercase letters, digits or '_'"
            )));
        }

        Ok(Self {
            master_key,
            key_version,
        })
    }

    fn refused(error: &facepay_platform::SymmetricKeyError) -> TemplateProtectionError {
        TemplateProtectionError::Configuration(format!("template protection key: {error}"))
    }

    #[allow(clippy::expect_used)]
    fn new_mac(&self) -> HmacSha256 {
        HmacSha256::new_from_slice(self.master_key.expose())
            .expect("HMAC-SHA256 accepts keys of any size")
    }

    /// Applies a keyed signed permutation (Fisher-Yates shuffle + keyed sign flips) so all `dim`
    /// coordinates are mixed before the dense Householder reflections.
    fn apply_signed_permutation(
        &self,
        tenant_id: Uuid,
        state: &mut [f64],
    ) {
        let dim = state.len();
        let mut mac_counter: u32 = 0;
        let mut pool = Vec::new();
        let mut next_u32 = || -> u32 {
            if pool.is_empty() {
                let mut mac = self.new_mac();

                mac.update(DOMAIN_TAG.as_bytes());
                mac.update(b"|perm|");
                mac.update(tenant_id.as_bytes());
                mac.update(b"|");
                mac.update(self.key_version.as_bytes());
                mac.update(&mac_counter.to_be_bytes());
                mac_counter = mac_counter.wrapping_add(1);

                let digest = mac.finalize().into_bytes();

                for chunk in digest.as_chunks::<4>().0 {
                    pool.push(u32::from_be_bytes(*chunk));
                }
            }

            pool.pop().unwrap_or(0)
        };

        for i in (1..dim).rev() {
            let j = (next_u32() as usize) % (i + 1);
            state.swap(i, j);
        }

        for value in state.iter_mut() {
            if (next_u32() & 1) == 1 {
                *value = -*value;
            }
        }
    }

    /// Derives a deterministic unit-scale reflection vector `u` of length `dim` for step `round`
    /// using HMAC-SHA256 in counter mode.
    fn derive_reflection_vector(
        &self,
        tenant_id: Uuid,
        round: u32,
        dim: usize,
    ) -> Vec<f64> {
        let mut vector = Vec::with_capacity(dim);
        let mut counter: u32 = 0;

        while vector.len() < dim {
            let mut mac = self.new_mac();

            mac.update(DOMAIN_TAG.as_bytes());
            mac.update(b"|");
            mac.update(tenant_id.as_bytes());
            mac.update(b"|");
            mac.update(self.key_version.as_bytes());
            mac.update(b"|");
            mac.update(&round.to_be_bytes());
            mac.update(&counter.to_be_bytes());

            let digest = mac.finalize().into_bytes();

            for chunk in digest.as_chunks::<4>().0 {
                if vector.len() == dim {
                    break;
                }

                // Map u32 uniformly onto (-1.0, 1.0) in f64.
                let bits = u32::from_be_bytes(*chunk);
                let scaled = (f64::from(bits) / f64::from(u32::MAX)) * 2.0 - 1.0;

                vector.push(scaled);
            }

            counter = counter.wrapping_add(1);
        }

        vector
    }
}

impl TemplateProtector for CancelableOrthogonalProtector {
    fn key_version(&self) -> Option<&str> {
        Some(&self.key_version)
    }

    fn protect(
        &self,
        tenant_id: Uuid,
        embedding: &[f32],
    ) -> Result<Vec<f32>, TemplateProtectionError> {
        if embedding.is_empty() || embedding.iter().any(|v| !v.is_finite()) {
            return Err(TemplateProtectionError::InvalidEmbedding);
        }

        let dim = embedding.len();
        let mut state: Vec<f64> = embedding.iter().map(|&v| f64::from(v)).collect();

        self.apply_signed_permutation(tenant_id, &mut state);

        for round in 0..HOUSEHOLDER_REFLECTIONS {
            let u = self.derive_reflection_vector(tenant_id, round, dim);
            let norm_sq: f64 = u.iter().map(|v| v * v).sum();

            if norm_sq <= f64::EPSILON {
                continue;
            }

            let dot: f64 = state.iter().zip(&u).map(|(x, ui)| x * ui).sum();
            let factor = 2.0 * dot / norm_sq;

            for (x, ui) in state.iter_mut().zip(&u) {
                *x -= factor * ui;
            }
        }

        #[allow(clippy::cast_possible_truncation)]
        Ok(state.into_iter().map(|v| v as f32).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    fn cosine(
        a: &[f32],
        b: &[f32],
    ) -> f32 {
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();

        dot / (na * nb)
    }

    fn sample_vector(seed: f32) -> Vec<f32> {
        let mut v: Vec<f32> = (0_u8..128)
            .map(|i| ((f32::from(i) + seed) * 0.37).sin())
            .collect();
        let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();

        for x in &mut v {
            *x /= norm;
        }

        v
    }

    fn key_bytes(seed: u8) -> Vec<u8> {
        (0u8..32).map(|i| i.wrapping_add(seed)).collect()
    }

    #[test]
    fn preserves_cosine_similarity_and_norm_to_machine_precision() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let protector = CancelableOrthogonalProtector::new(key_bytes(7), "v1").expect("protector");
        let tenant = Uuid::new_v4();
        let a = sample_vector(1.0);
        let b = sample_vector(1.3);
        let raw_cos = cosine(&a, &b);

        let pa = protector.protect(tenant, &a).expect("protect a");
        let pb = protector.protect(tenant, &b).expect("protect b");
        let prot_cos = cosine(&pa, &pb);

        assert!(
            (raw_cos - prot_cos).abs() < 1e-5,
            "cosine drifted: raw={raw_cos}, protected={prot_cos}"
        );

        let norm_pa: f32 = pa.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm_pa - 1.0).abs() < 1e-5);
    }

    #[test]
    fn enforces_cross_tenant_unlinkability_and_key_version_renewability() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let protector_v1 =
            CancelableOrthogonalProtector::new(key_bytes(11), "v1").expect("protector v1");
        let protector_v2 =
            CancelableOrthogonalProtector::new(key_bytes(11), "v2").expect("protector v2");
        let tenant_a = Uuid::new_v4();
        let tenant_b = Uuid::new_v4();
        let face = sample_vector(3.5);

        let ta = protector_v1.protect(tenant_a, &face).expect("ta");
        let tb = protector_v1.protect(tenant_b, &face).expect("tb");
        let ta_v2 = protector_v2.protect(tenant_a, &face).expect("ta v2");

        // Same face across different tenants or rotated key versions must not match.
        assert!(cosine(&ta, &tb).abs() < 0.35);
        assert!(cosine(&ta, &ta_v2).abs() < 0.35);
        assert!(cosine(&ta, &face).abs() < 0.35);
    }

    #[test]
    fn rejects_short_or_uniform_keys() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert!(CancelableOrthogonalProtector::new(vec![1; 16], "v1").is_err());
        assert!(CancelableOrthogonalProtector::new(vec![0xAA; 32], "v1").is_err());
        assert!(CancelableOrthogonalProtector::new(key_bytes(1), "v1/../x").is_err());
        assert!(CancelableOrthogonalProtector::new(key_bytes(1), "v1.0").is_err());
        assert!(CancelableOrthogonalProtector::new(key_bytes(1), "V1").is_err());
        assert!(CancelableOrthogonalProtector::new(key_bytes(1), "").is_err());
        assert_eq!(
            CancelableOrthogonalProtector::new(key_bytes(1), "v2")
                .expect("protector")
                .key_version(),
            Some("v2")
        );
        assert_eq!(NoopTemplateProtector.key_version(), None);
    }
}
