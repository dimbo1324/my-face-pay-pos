//! The admin API (`/admin/v1`): operators register, list, block, unblock and revoke
//! terminals. It is a separate route group on a separate listener with its own server
//! certificate and its own client CA (`cargo xtask pki admin`), so a terminal certificate or a
//! service certificate cannot even finish the handshake, and nothing of the terminal API or the
//! bank channel is reachable through it. The operator is the one registered for the verified
//! client certificate; no request header can name one.

mod config;
mod error;
mod json;
mod operator;
mod router;
mod server;
mod service;
#[cfg(test)]
mod tests;

pub use config::AdminConfig;
pub use config::AdminConfigError;
pub(crate) use config::Neighbour;
pub use error::AdminError;
pub use error::AdminErrorKind;
pub use operator::AdminOperatorEntry;
pub use operator::OperatorId;
pub use operator::OperatorRegistry;
pub use router::admin_router;
pub use server::AdminServer;
pub(crate) use server::AdminWiring;
pub use service::AdminService;
