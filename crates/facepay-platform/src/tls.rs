use serde::Deserialize;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

const PEM_MARKER: &[u8] = b"-----BEGIN ";
const PEM_PROBE_BYTES: u64 = 4096;

/// Files a client needs to talk TLS to another service: the CA that signed the server
/// certificate and, for mutual TLS, the client's own certificate and private key (PEM).
///
/// Only paths live here; key material is read by the connecting library. Settings arrive as
/// an optional block, for example `FACEPAY_IDENTITY_SERVICE__TLS__CA_FILE`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TlsClientConfig {
    pub ca_file: PathBuf,
    #[serde(default)]
    pub client_cert_file: Option<PathBuf>,
    #[serde(default)]
    pub client_key_file: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TlsConfigError {
    #[error("{role} file {path} does not exist")]
    Missing { role: &'static str, path: PathBuf },

    #[error("{role} file {path} is not a regular file")]
    NotAFile { role: &'static str, path: PathBuf },

    #[error("{role} file {path} cannot be read ({kind})")]
    Unreadable {
        role: &'static str,
        path: PathBuf,
        kind: std::io::ErrorKind,
    },

    #[error("{role} file {path} is not PEM encoded")]
    NotPem { role: &'static str, path: PathBuf },

    #[error("client_cert_file and client_key_file must be set together")]
    IncompleteClientIdentity,
}

impl TlsClientConfig {
    pub fn new(ca_file: impl Into<PathBuf>) -> Self {
        Self {
            ca_file: ca_file.into(),
            client_cert_file: None,
            client_key_file: None,
        }
    }

    #[must_use]
    pub fn with_client_identity(
        mut self,
        cert_file: impl Into<PathBuf>,
        key_file: impl Into<PathBuf>,
    ) -> Self {
        self.client_cert_file = Some(cert_file.into());
        self.client_key_file = Some(key_file.into());
        self
    }

    /// The client certificate and key paths, when mutual TLS is configured.
    pub fn client_identity(&self) -> Option<(&Path, &Path)> {
        Some((
            self.client_cert_file.as_deref()?,
            self.client_key_file.as_deref()?,
        ))
    }

    /// Checks at startup that every named file exists, is readable and looks like PEM, and
    /// that the client certificate and key come as a pair. Errors name paths, never content.
    pub fn validate(&self) -> Result<(), TlsConfigError> {
        Self::check_pem(&self.ca_file, "CA")?;

        match (&self.client_cert_file, &self.client_key_file) {
            (Some(cert), Some(key)) => {
                Self::check_pem(cert, "client certificate")?;
                Self::check_pem(key, "client private key")?;
            }
            (None, None) => {}
            _ => return Err(TlsConfigError::IncompleteClientIdentity),
        }

        Ok(())
    }

    fn check_pem(
        path: &Path,
        role: &'static str,
    ) -> Result<(), TlsConfigError> {
        let unreadable = |error: &std::io::Error| match error.kind() {
            std::io::ErrorKind::NotFound => TlsConfigError::Missing {
                role,
                path: path.to_owned(),
            },
            kind => TlsConfigError::Unreadable {
                role,
                path: path.to_owned(),
                kind,
            },
        };
        let file = std::fs::File::open(path).map_err(|error| unreadable(&error))?;
        let metadata = file.metadata().map_err(|error| unreadable(&error))?;

        if !metadata.is_file() {
            return Err(TlsConfigError::NotAFile {
                role,
                path: path.to_owned(),
            });
        }

        let mut head = Vec::new();

        file.take(PEM_PROBE_BYTES)
            .read_to_end(&mut head)
            .map_err(|error| unreadable(&error))?;

        if head
            .windows(PEM_MARKER.len())
            .any(|window| window == PEM_MARKER)
        {
            Ok(())
        } else {
            Err(TlsConfigError::NotPem {
                role,
                path: path.to_owned(),
            })
        }
    }
}
