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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;

    const SAMPLE_PEM: &str = "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n";

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join("facepay-platform-tls")
                .join(format!("{}-{seq}", std::process::id()));

            std::fs::create_dir_all(&path).unwrap();

            Self(path)
        }

        fn write(
            &self,
            name: &str,
            content: &str,
        ) -> PathBuf {
            let file = self.0.join(name);

            std::fs::write(&file, content).unwrap();

            file
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn valid_ca_only_and_mtls_configs_pass_validation() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let dir = TempDir::new();
        let ca = dir.write("ca.pem", SAMPLE_PEM);
        let cert = dir.write("client.pem", SAMPLE_PEM);
        let key = dir.write(
            "client.key",
            "-----BEGIN PRIVATE KEY-----\nBBBB\n-----END PRIVATE KEY-----\n",
        );

        let ca_only = TlsClientConfig {
            ca_file: ca.clone(),
            client_cert_file: None,
            client_key_file: None,
        };

        assert_eq!(ca_only.validate(), Ok(()));
        assert_eq!(ca_only.client_identity(), None);

        let mtls = TlsClientConfig {
            ca_file: ca,
            client_cert_file: Some(cert.clone()),
            client_key_file: Some(key.clone()),
        };

        assert_eq!(mtls.validate(), Ok(()));
        assert_eq!(
            mtls.client_identity(),
            Some((cert.as_path(), key.as_path()))
        );
    }

    #[test]
    fn incomplete_client_identity_is_rejected_in_both_directions() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let dir = TempDir::new();
        let ca = dir.write("ca.pem", SAMPLE_PEM);
        let cert = dir.write("client.pem", SAMPLE_PEM);
        let key = dir.write("client.key", SAMPLE_PEM);

        let cert_without_key = TlsClientConfig {
            ca_file: ca.clone(),
            client_cert_file: Some(cert),
            client_key_file: None,
        };
        let key_without_cert = TlsClientConfig {
            ca_file: ca,
            client_cert_file: None,
            client_key_file: Some(key),
        };

        assert_eq!(
            cert_without_key.validate(),
            Err(TlsConfigError::IncompleteClientIdentity)
        );
        assert_eq!(cert_without_key.client_identity(), None);
        assert_eq!(
            key_without_cert.validate(),
            Err(TlsConfigError::IncompleteClientIdentity)
        );
        assert_eq!(key_without_cert.client_identity(), None);
    }

    #[test]
    fn missing_directory_and_non_pem_files_are_refused_without_leaking_content() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let dir = TempDir::new();
        let ca = dir.write("ca.pem", SAMPLE_PEM);
        let missing = dir.0.join("missing.pem");
        let empty = dir.write("empty.pem", "");
        let bad_key = dir.write("bad.key", "RAW-SECRET-KEY-MATERIAL-NOT-PEM");

        assert!(matches!(
            TlsClientConfig {
                ca_file: missing,
                client_cert_file: None,
                client_key_file: None,
            }
            .validate(),
            Err(TlsConfigError::Missing { role: "CA", .. })
        ));
        assert!(matches!(
            TlsClientConfig {
                ca_file: dir.0.clone(),
                client_cert_file: None,
                client_key_file: None,
            }
            .validate(),
            Err(TlsConfigError::NotAFile { role: "CA", .. }
                | TlsConfigError::Unreadable { role: "CA", .. })
        ));
        assert!(matches!(
            TlsClientConfig {
                ca_file: empty,
                client_cert_file: None,
                client_key_file: None,
            }
            .validate(),
            Err(TlsConfigError::NotPem { role: "CA", .. })
        ));

        let key_error = TlsClientConfig {
            ca_file: ca.clone(),
            client_cert_file: Some(ca),
            client_key_file: Some(bad_key),
        }
        .validate()
        .unwrap_err();

        assert!(matches!(
            key_error,
            TlsConfigError::NotPem {
                role: "client private key",
                ..
            }
        ));
        assert!(!key_error.to_string().contains("RAW-SECRET-KEY-MATERIAL"));
    }
}
