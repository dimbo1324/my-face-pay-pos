//! Persistence behind three traits: [`Directory`] (PostgreSQL: terminals, users, template
//! metadata, audit), [`VectorIndex`] (Qdrant: face vectors) and [`CustomerRegistry`] (the
//! bank's customer references and their consent). All have in-memory implementations for
//! unit tests of the services that use them.

mod customers;
mod directory;
mod error;
mod index;
mod memory;
mod postgres;
mod postgres_customers;
mod qdrant;
mod security;

pub use customers::Consent;
pub use customers::CustomerRecord;
pub use customers::CustomerRegistry;
pub use customers::InMemoryCustomerRegistry;
pub use customers::RegistryClock;
pub use directory::AuditRecord;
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
pub use postgres::PostgresDirectory;
pub use qdrant::QdrantIndex;
pub use security::PostgresSecurity;
pub use security::QdrantSecurity;
