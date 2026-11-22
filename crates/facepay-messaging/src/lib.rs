//! Messaging between services.
//!
//! Services talk to a [`Transport`] through the typed [`Bus`]; production uses NATS
//! ([`NatsTransport`]), tests use [`InMemoryTransport`]. Replay protection stores nonces
//! behind [`NonceStore`], idempotent answers behind [`IdempotencyStore`] and identification
//! decisions behind [`DecisionStore`] and events waiting to be published behind [`OutboxStore`]
//! (JetStream key-value in production).

mod bounded;
mod bus;
mod decision;
mod error;
mod handler;
mod idempotency;
mod kv;
mod memory;
mod metrics;
mod nats;
mod nonce;
mod options;
mod outbox;
mod transport;

pub use bus::Bus;
pub use decision::Consumption;
pub use decision::DecisionStore;
pub use decision::InMemoryDecisionStore;
pub use decision::KvDecisionStore;
pub use error::MessagingError;
pub use handler::typed_handler;
pub use idempotency::IdempotencyStore;
pub use idempotency::InMemoryIdempotencyStore;
pub use idempotency::KvIdempotencyStore;
pub use memory::AckFailure;
pub use memory::InMemoryNonceStore;
pub use memory::InMemoryTransport;
pub use metrics::DispatcherMetrics;
pub use nats::DEFAULT_REQUEST_TIMEOUT;
pub use nats::NatsTransport;
pub use nats::connect;
pub use nats::connect_with;
pub use nonce::KvNonceStore;
pub use nonce::NonceStore;
pub use options::ConnectOptions;
pub use options::NatsAuth;
pub use outbox::InMemoryOutboxStore;
pub use outbox::KvOutboxStore;
pub use outbox::OutboxItem;
pub use outbox::OutboxPage;
pub use outbox::OutboxStore;
pub use transport::Handler;
pub use transport::Transport;
