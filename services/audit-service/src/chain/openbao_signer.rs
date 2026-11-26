use crate::chain::AnchorSigner;
use crate::chain::ChainError;
use facepay_platform::OpenBaoClient;
use std::sync::Arc;

const OPENBAO_TRANSIT_HMAC_ALGORITHM: &str = "openbao-transit-hmac-sha256";

/// [`AnchorSigner`] backed by `OpenBao` Transit HMAC-SHA256 (`v1/transit/hmac/{key}/sha2-256`).
/// Key material never leaves `OpenBao` (or its backing PKCS#11 HSM).
#[derive(Debug, Clone)]
pub struct OpenBaoTransitAnchorSigner {
    client: Arc<OpenBaoClient>,
    key_name: String,
    key_id: String,
}

impl OpenBaoTransitAnchorSigner {
    pub fn new(
        client: Arc<OpenBaoClient>,
        key_name: impl Into<String>,
        key_id: impl Into<String>,
    ) -> Result<Self, ChainError> {
        let key_name = key_name.into().trim().to_owned();
        let key_id = key_id.into().trim().to_owned();

        if key_name.is_empty() {
            return Err(ChainError::Configuration(
                "OpenBao anchor key_name must not be empty".to_owned(),
            ));
        }

        if key_id.is_empty() || key_id.len() > 128 {
            return Err(ChainError::Configuration(
                "anchor key_id must be 1..=128 characters".to_owned(),
            ));
        }

        Ok(Self {
            client,
            key_name,
            key_id,
        })
    }
}

impl AnchorSigner for OpenBaoTransitAnchorSigner {
    fn key_id(&self) -> &str {
        &self.key_id
    }

    fn algorithm(&self) -> &'static str {
        OPENBAO_TRANSIT_HMAC_ALGORITHM
    }

    fn sign(
        &self,
        payload: &[u8],
    ) -> Result<Vec<u8>, ChainError> {
        let hmac_tag = self
            .client
            .transit_hmac(&self.key_name, payload)
            .map_err(|error| ChainError::Configuration(format!("OpenBao sign failed: {error}")))?;

        Ok(hmac_tag.into_bytes())
    }

    fn verify(
        &self,
        payload: &[u8],
        signature: &[u8],
    ) -> Result<bool, ChainError> {
        let Ok(tag) = std::str::from_utf8(signature) else {
            return Ok(false);
        };

        self.client
            .transit_verify_hmac(&self.key_name, payload, tag)
            .map_err(|error| ChainError::Configuration(format!("OpenBao verify failed: {error}")))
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
    fn openbao_anchor_signer_signs_and_verifies_via_transit() {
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
                    let body = if req.contains("/hmac/") {
                        r#"{"data":{"hmac":"vault:v1:signed-anchor-tag"}}"#
                    } else {
                        r#"{"data":{"valid":true}}"#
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
        let signer =
            OpenBaoTransitAnchorSigner::new(client, "facepay-audit-anchor", "openbao-anchor-v1")
                .expect("signer");

        assert_eq!(signer.key_id(), "openbao-anchor-v1");
        assert_eq!(signer.algorithm(), "openbao-transit-hmac-sha256");

        let sig = signer.sign(b"chain-head").expect("sign");
        assert_eq!(sig, b"vault:v1:signed-anchor-tag");
        assert!(signer.verify(b"chain-head", &sig).expect("verify"));
    }
}
