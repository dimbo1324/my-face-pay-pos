//! Persistence behind two traits: [`Directory`] (PostgreSQL: terminals, users, template
//! metadata, audit) and [`VectorIndex`] (Qdrant: face vectors). Both have in-memory
//! implementations for unit tests of the services that use them.

mod directory;
mod error;
mod index;
mod memory;
mod postgres;
mod qdrant;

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
