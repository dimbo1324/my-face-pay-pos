use crate::admin::operator::AdminOperatorEntry;
use crate::admin::operator::OperatorRegistry;
use crate::tls::TlsConfig;
use crate::tls::TlsEndpoint;
use crate::tls::TlsError;
use facepay_platform::AndroidKeyAttestationVerifier;
use facepay_platform::AttestationPolicy;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum AdminConfigError {
    #[error("admin.tls.client_ca_file is required: administrators must present a certificate")]
    ClientCaMissing,
    #[error(
        "admin.tls.client_ca_file holds the same CA as {other}: the admin listener must trust the admin CA alone"
    )]
    SharedClientCa { other: &'static str },
    #[error(
        "admin.tls.client_ca_file holds more than one certificate: it must be the admin CA alone"
    )]
    MultipleClientCas,
    #[error("admin.bind_address equals the address of the {0}: the admin listener needs its own")]
    SharedAddress(&'static str),
    #[error("admin.operators must list at least one operator")]
    NoOperators,
    #[error("admin.operators is invalid: {0}")]
    Operators(String),
    #[error("admin setting {0} is out of range")]
    Setting(&'static str),
    #[error("a CA file cannot be compared: {0}")]
    Read(String),
    #[error(transparent)]
    Tls(#[from] TlsError),
}

/// The admin listener (`FACEPAY_GATEWAY__ADMIN__*`). Without the block the admin API is off:
/// no socket is opened.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminConfig {
    /// A listener of its own, never the terminal or the bank address. Bind it to a management
    /// network only.
    pub bind_address: String,
    /// Server certificate and key of the listener, and `client_ca_file`: the admin CA
    /// (`out/pki/admin-ca.crt`), which must not be the terminal or the service CA. Mutual
    /// TLS is always on.
    pub tls: TlsConfig,
    /// The registered operators: `[{ id = "alice", fingerprint = "<sha256 hex of the DER
    /// certificate>" }]`, as `cargo xtask pki admin alice` prints it. Remove an entry and
    /// restart to revoke an operator.
    #[serde(default)]
    pub operators: Vec<AdminOperatorEntry>,
    /// Requests per minute per operator.
    #[serde(default = "AdminConfig::default_rate_limit_per_minute")]
    pub rate_limit_per_minute: u32,
    /// Total time one request may take, in seconds (5 to 600).
    #[serde(default = "crate::bank::default_request_timeout_seconds")]
    pub request_timeout_seconds: u64,
    /// When true, `POST /admin/v1/tenants/{tenantId}/terminals` requires a verified Android
    /// Hardware Key Attestation chain (TEE or `StrongBox`) bound to the terminal's fingerprint.
    #[serde(default)]
    pub require_hardware_attestation: bool,
    /// PEM bundle of trusted Android Hardware Attestation root CAs (required when
    /// `require_hardware_attestation = true`).
    #[serde(default)]
    pub attestation_roots_file: Option<PathBuf>,
    /// When true alongside `require_hardware_attestation`, demands a `StrongBox` secure element
    /// instead of TEE.
    #[serde(default)]
    pub require_strongbox: bool,
}

impl AdminConfig {
    const fn default_rate_limit_per_minute() -> u32 {
        60
    }

    /// Checks everything that needs no connection and builds the listener's TLS settings and
    /// the operator registry. `others` names the other listeners: their addresses and, where
    /// they verify client certificates, their client CA files.
    pub(crate) fn prepare(
        &self,
        others: &[Neighbour<'_>],
    ) -> Result<(TlsEndpoint, OperatorRegistry), AdminConfigError> {
        let Some(ca) = &self.tls.client_ca_file else {
            return Err(AdminConfigError::ClientCaMissing);
        };

        if Self::der_blobs(ca)?.len() > 1 {
            return Err(AdminConfigError::MultipleClientCas);
        }

        for other in others {
            if other.address == self.bind_address {
                return Err(AdminConfigError::SharedAddress(other.name));
            }

            if let Some(other_ca) = other.client_ca
                && Self::share_certificate(ca, other_ca)?
            {
                return Err(AdminConfigError::SharedClientCa { other: other.name });
            }
        }

        if self.operators.is_empty() {
            return Err(AdminConfigError::NoOperators);
        }

        if self.rate_limit_per_minute == 0 {
            return Err(AdminConfigError::Setting("rate_limit_per_minute"));
        }

        if !crate::bank::REQUEST_TIMEOUT_RANGE_SECONDS.contains(&self.request_timeout_seconds) {
            return Err(AdminConfigError::Setting("request_timeout_seconds"));
        }

        let registry =
            OperatorRegistry::from_entries(&self.operators).map_err(AdminConfigError::Operators)?;

        Ok((self.tls.endpoint()?, registry))
    }

    /// Builds an [`AndroidKeyAttestationVerifier`] when `require_hardware_attestation` is true.
    pub(crate) fn attestation_verifier(
        &self
    ) -> Result<Option<AndroidKeyAttestationVerifier>, AdminConfigError> {
        if !self.require_hardware_attestation {
            if self.require_strongbox || self.attestation_roots_file.is_some() {
                return Err(AdminConfigError::Setting("require_hardware_attestation"));
            }

            return Ok(None);
        }

        let Some(roots_path) = &self.attestation_roots_file else {
            return Err(AdminConfigError::Setting("attestation_roots_file"));
        };
        let roots = Self::der_blobs(roots_path)?;

        if roots.is_empty() {
            return Err(AdminConfigError::Setting("attestation_roots_file"));
        }

        let policy = if self.require_strongbox {
            AttestationPolicy::strongbox(roots)
        } else {
            AttestationPolicy::hardware_tee(roots)
        };

        Ok(Some(AndroidKeyAttestationVerifier::new(policy)))
    }

    /// Compares CA files by the certificates inside, so a bundle, a re-encoded copy or a DER
    /// copy of another listener's CA is caught as well as a byte-identical file.
    fn share_certificate(
        first: &Path,
        second: &Path,
    ) -> Result<bool, AdminConfigError> {
        let first = Self::der_blobs(first)?;
        let second = Self::der_blobs(second)?;

        Ok(first.iter().any(|blob| second.contains(blob)))
    }

    fn der_blobs(path: &Path) -> Result<Vec<Vec<u8>>, AdminConfigError> {
        let unreadable =
            |error: String| AdminConfigError::Read(format!("{}: {error}", path.display()));
        let bytes = std::fs::read(path).map_err(|error| unreadable(error.to_string()))?;

        if bytes.starts_with(&[0x30]) {
            return Ok(vec![bytes]);
        }

        Ok(TlsConfig::certificates(path)
            .map_err(|error| unreadable(error.to_string()))?
            .into_iter()
            .map(|certificate| certificate.as_ref().to_vec())
            .collect())
    }
}

/// Another listener of the gateway, as the admin listener must differ from it.
#[derive(Debug)]
pub(crate) struct Neighbour<'a> {
    pub name: &'static str,
    pub address: &'a str,
    pub client_ca: Option<&'a Path>,
}
