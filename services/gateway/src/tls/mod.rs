//! TLS for the gateway's listeners, shared by the terminal API (mutual TLS) and the bank
//! channel (server TLS). Settings: TLS 1.3 only, no session resumption, HTTP/1.1 only, the
//! `ring` crypto provider (no OpenSSL anywhere). The terminal's identity is taken from the
//! verified client certificate of the TLS session and from nowhere else.

mod config;
mod connection;
mod listener;
mod peer;
#[cfg(test)]
mod tests;

pub use config::TlsConfig;
pub use config::TlsEndpoint;
pub use config::TlsError;
pub use config::TlsLimits;
pub use connection::TlsConnection;
pub use listener::TlsListener;
pub use listener::TlsPeer;
pub use peer::with_tls_peer;
