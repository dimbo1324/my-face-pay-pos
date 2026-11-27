use crate::StoreError;
use facepay_platform::OpenBaoClient;
use std::sync::Arc;
use uuid::Uuid;

/// Application-level encryption boundary for personal data stored in PostgreSQL
/// (`users.display_name` and `bank_customers.customer_ref`).
///
/// Implementations that protect `customer_ref` MUST be deterministic per `(tenant_id, plaintext)`
/// (for example `OpenBao` Transit with `derived=true, convergent_encryption=true`) so exact-match
/// lookups on `(tenant_id, customer_ref)` keep working without storing plaintext in the database.
pub trait PiiCipher: Send + Sync + std::fmt::Debug {
    fn encrypt(
        &self,
        tenant_id: Uuid,
        plaintext: &str,
    ) -> Result<String, StoreError>;

    fn decrypt(
        &self,
        tenant_id: Uuid,
        stored: &str,
    ) -> Result<String, StoreError>;
}

/// Default no-op cipher used when `OpenBao` Transit PII encryption is not configured.
#[derive(Debug, Default, Clone, Copy)]
pub struct PlaintextPiiCipher;

impl PiiCipher for PlaintextPiiCipher {
    fn encrypt(
        &self,
        _tenant_id: Uuid,
        plaintext: &str,
    ) -> Result<String, StoreError> {
        Ok(plaintext.to_owned())
    }

    fn decrypt(
        &self,
        _tenant_id: Uuid,
        stored: &str,
    ) -> Result<String, StoreError> {
        Ok(stored.to_owned())
    }
}

/// `OpenBao` Transit-backed [`PiiCipher`]. Uses `tenant_id` bytes as the Transit derivation
/// context so every tenant gets an isolated subkey and ciphertexts cannot be correlated across
/// tenants.
#[derive(Debug, Clone)]
pub struct OpenBaoTransitPiiCipher {
    client: Arc<OpenBaoClient>,
    key_name: String,
}

impl OpenBaoTransitPiiCipher {
    pub fn new(
        client: Arc<OpenBaoClient>,
        key_name: impl Into<String>,
    ) -> Result<Self, StoreError> {
        let key_name = key_name.into().trim().to_owned();

        if key_name.is_empty() {
            return Err(StoreError::Database(
                "OpenBao Transit PII key_name must not be empty".to_owned(),
            ));
        }

        Ok(Self { client, key_name })
    }
}

impl PiiCipher for OpenBaoTransitPiiCipher {
    fn encrypt(
        &self,
        tenant_id: Uuid,
        plaintext: &str,
    ) -> Result<String, StoreError> {
        self.client
            .transit_encrypt(
                &self.key_name,
                plaintext.as_bytes(),
                Some(tenant_id.as_bytes()),
            )
            .map_err(|error| StoreError::Database(format!("PII encrypt failed: {error}")))
    }

    fn decrypt(
        &self,
        tenant_id: Uuid,
        stored: &str,
    ) -> Result<String, StoreError> {
        if !stored.starts_with("vault:") {
            return Ok(stored.to_owned());
        }

        let bytes = self
            .client
            .transit_decrypt(&self.key_name, stored, Some(tenant_id.as_bytes()))
            .map_err(|error| StoreError::Database(format!("PII decrypt failed: {error}")))?;

        String::from_utf8(bytes)
            .map_err(|error| StoreError::Database(format!("PII UTF-8 decode failed: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::OpenBaoConfig;
    use facepay_platform::Secret;
    use std::io::Read as _;
    use std::io::Write as _;
    use std::net::TcpListener;

    #[test]
    fn plaintext_cipher_passes_through_unchanged() {
        let cipher = PlaintextPiiCipher;
        let tenant = Uuid::new_v4();

        assert_eq!(cipher.encrypt(tenant, "Alice").expect("enc"), "Alice");
        assert_eq!(cipher.decrypt(tenant, "Alice").expect("dec"), "Alice");
    }

    #[test]
    fn openbao_transit_pii_cipher_roundtrips_and_passes_legacy_plaintext() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 4096];
                    loop {
                        let n = stream.read(&mut buf).unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        raw.extend_from_slice(&buf[..n]);
                        if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            let hdr = String::from_utf8_lossy(&raw[..end]);
                            let cl = hdr
                                .lines()
                                .find_map(|l| {
                                    let (k, v) = l.split_once(':')?;
                                    k.eq_ignore_ascii_case("content-length")
                                        .then(|| v.trim().parse::<usize>().ok())
                                        .flatten()
                                })
                                .unwrap_or(0);
                            if raw.len() >= end + 4 + cl {
                                break;
                            }
                        }
                    }
                    let req = String::from_utf8_lossy(&raw);
                    let body = if req.contains("/encrypt/") {
                        r#"{"data":{"ciphertext":"vault:v1:encrypted-alice"}}"#
                    } else {
                        r#"{"data":{"plaintext":"QWxpY2U="}}"#
                    };
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(reply.as_bytes());
                    let _ = stream.flush();
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                }
            }
        });

        let client = Arc::new(
            OpenBaoClient::from_config(&OpenBaoConfig {
                address: format!("http://{addr}"),
                token_file: None,
                token: Some(Secret::new("s.test".to_owned())),
                ca_file: None,
                timeout_seconds: 5,
            })
            .expect("client"),
        );
        let cipher = OpenBaoTransitPiiCipher::new(client, "facepay-pii").expect("cipher");
        let tenant = Uuid::new_v4();

        let encrypted = cipher.encrypt(tenant, "Alice").expect("encrypt");
        assert_eq!(encrypted, "vault:v1:encrypted-alice");

        let decrypted = cipher.decrypt(tenant, &encrypted).expect("decrypt");
        assert_eq!(decrypted, "Alice");

        // Pre-migration plaintext values pass through cleanly during rolling migration.
        assert_eq!(cipher.decrypt(tenant, "Legacy").expect("legacy"), "Legacy");
    }
}
