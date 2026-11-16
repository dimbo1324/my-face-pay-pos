//! Persistence behind four traits: [`Directory`] (PostgreSQL: terminals, users, template
//! metadata, audit), [`VectorIndex`] (Qdrant: face vectors) and [`CustomerRegistry`] (the
//! bank's customer references and their consent) and [`PaymentStore`] (payments with
//! idempotency and a guarded state machine). All have in-memory implementations for
//! unit tests of the services that use them.

mod audit_chain;
mod customers;
mod directory;
mod error;
mod index;
mod memory;
mod memory_payments;
mod memory_terminal_admin;
mod payments;
mod postgres;
mod postgres_audit_chain;
mod postgres_customers;
mod postgres_payments;
mod postgres_terminal_admin;
mod qdrant;
mod security;
mod terminal_admin;
mod trace;

pub use audit_chain::AuditChainSource;
pub use audit_chain::CHAIN_FORMAT;
pub use audit_chain::ChainHash;
pub use audit_chain::ChainHead;
pub use audit_chain::ChainedAuditRow;
pub use audit_chain::GENESIS_SEED;
pub use audit_chain::InMemoryAuditChain;
pub use customers::Consent;
pub use customers::CustomerRecord;
pub use customers::CustomerRegistry;
pub use customers::InMemoryCustomerRegistry;
pub use customers::RegistryClock;
pub use directory::AuditRecord;
pub use directory::AuditWrite;
pub use directory::Directory;
pub use directory::NewTemplate;
pub use directory::TemplateRecord;
pub use directory::TenantRecord;
pub use directory::TerminalRecord;
pub use error::StoreError;
pub use index::IndexedPoint;
pub use index::VectorHit;
pub use index::VectorIndex;
pub use index::collection_name;
pub use memory::InMemoryDirectory;
pub use memory::InMemoryIndex;
pub use memory_payments::InMemoryPaymentStore;
pub use payments::Admission;
pub use payments::Currency;
pub use payments::NewPayment;
pub use payments::PaymentReason;
pub use payments::PaymentRecord;
pub use payments::PaymentStatus;
pub use payments::PaymentStore;
pub use payments::PaymentUpdate;
pub use payments::ReconcileItem;
pub use payments::ReconcileWindow;
pub use payments::StuckPayments;
pub use postgres::PostgresDirectory;
pub use postgres_audit_chain::PostgresAuditChain;
pub use qdrant::QdrantIndex;
pub use security::PostgresSecurity;
pub use security::QdrantSecurity;
pub use terminal_admin::NewTerminal;
pub use terminal_admin::StatusChange;
pub use terminal_admin::TERMINAL_LIST_LIMIT;
pub use terminal_admin::TerminalAdmin;
pub use terminal_admin::TerminalAdminError;
pub use terminal_admin::TerminalEntry;
pub use terminal_admin::TerminalStatus;
pub use trace::InMemoryTraceAllocator;
pub use trace::Stan;
pub use trace::Trace;
pub use trace::TraceAllocator;
