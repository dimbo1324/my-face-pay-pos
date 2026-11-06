//! The bank channel (`/bank/v1`): a partner bank enrols and revokes its own customers from a
//! photo. It is a separate route group with its own authentication (a partner API key) and
//! its own listener; nothing of the terminal API is reachable through it.

mod auth;
#[cfg(feature = "demo")]
mod demo;
mod error;
mod json;
mod router;
mod service;

pub use auth::ApiKeyAuth;
pub use error::BankError;
pub use error::BankErrorKind;
use facepay_platform::Secret;
pub use router::bank_router;
pub use service::BankAccess;
pub use service::BankService;
pub use service::BankSettings;
pub use service::BankStores;

/// The bank channel's settings (`FACEPAY_GATEWAY__BANK__*`). Without them the channel is off.
#[derive(Debug, serde::Deserialize)]
pub struct BankConfig {
    /// Where the bank channel listens: a listener of its own, never the terminal one.
    pub bind_address: String,
    /// The tenant all bank customers belong to; it must exist in the database.
    pub tenant_id: uuid::Uuid,
    /// The partner API key, at least 32 characters.
    pub api_key: Secret,
    /// Valid requests per minute, and failed key attempts per minute.
    pub rate_limit_per_minute: u32,
    /// Largest accepted photo before base64. The NATS `max_payload` must exceed it.
    pub max_photo_bytes: usize,
}
