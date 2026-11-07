use std::net::ToSocketAddrs;

#[derive(Debug, thiserror::Error)]
pub enum ListenError {
    #[error("{listener}: cannot resolve the address {address}")]
    Unresolvable { listener: String, address: String },
    #[error(
        "{listener}: {address} is not a loopback address and the listener has no tls block and serves plain HTTP; configure tls, or terminate TLS in front of it and set allow_plaintext_http, or bind to 127.0.0.1"
    )]
    Plaintext { listener: String, address: String },
}

/// Guards a listener that has no TLS of its own (no `tls` block is configured): it may bind
/// to a loopback address freely, and to anything else only when the operator said so.
#[derive(Debug, Clone, Copy)]
pub struct ListenAddress;

impl ListenAddress {
    /// Checks `address` for the listener called `listener`. `allow_plaintext` is the explicit
    /// operator flag; using it is logged as a warning.
    pub fn check(
        listener: &str,
        address: &str,
        allow_plaintext: bool,
    ) -> Result<(), ListenError> {
        let resolved: Vec<_> = address
            .to_socket_addrs()
            .map_err(|_| ListenError::Unresolvable {
                listener: listener.to_owned(),
                address: address.to_owned(),
            })?
            .collect();

        if resolved.is_empty() {
            return Err(ListenError::Unresolvable {
                listener: listener.to_owned(),
                address: address.to_owned(),
            });
        }

        if resolved.iter().all(|socket| socket.ip().is_loopback()) {
            return Ok(());
        }

        if !allow_plaintext {
            return Err(ListenError::Plaintext {
                listener: listener.to_owned(),
                address: address.to_owned(),
            });
        }

        tracing::warn!(
            listener,
            address,
            "plain HTTP on a non-loopback address is allowed by configuration"
        );

        Ok(())
    }
}
