//! Operational administration CLI (`facepay-admin`) for FacePay POS.
//!
//! Communicates exclusively with the gateway's isolated `/admin/v1` listener over mutual TLS
//! (TLS 1.3 via `rustls` + `ring`). Every state-changing command requires a validated operational
//! reason (`--reason`), interactive confirmation (or `--yes`), and supports `--dry-run`.

pub mod app;
pub mod cli;
pub mod client;
pub mod commands;
pub mod config;
pub mod docs;
pub mod engine;
pub mod error;
pub mod launch;
pub mod output;
pub mod policy;
pub mod safety;
pub mod schema;

pub use commands::system::DEFAULT_HEALTH_TARGETS;

#[cfg(test)]
mod tests;
