//! Messaging between services.
//!
//! Services talk to a [`Transport`] through the typed [`Bus`]; production uses NATS
//! ([`NatsTransport`]), tests use [`InMemoryTransport`]. Replay protection stores nonces
//! behind [`NonceStore`] and idempotent answers behind [`IdempotencyStore`] (JetStream
//! key-value in production).

mod bus;
mod error;
mod handler;
mod idempotency;
mod memory;
mod nats;
mod nonce;
mod transport;

pub use bus::Bus;
pub use error::MessagingError;
pub use handler::typed_handler;
pub use idempotency::IdempotencyStore;
pub use idempotency::InMemoryIdempotencyStore;
pub use idempotency::KvIdempotencyStore;
pub use memory::InMemoryNonceStore;
pub use memory::InMemoryTransport;
pub use nats::NatsTransport;
pub use nats::connect;
pub use nonce::KvNonceStore;
pub use nonce::NonceStore;
pub use transport::Handler;
pub use transport::Transport;
