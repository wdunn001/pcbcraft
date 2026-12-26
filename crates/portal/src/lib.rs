//! Portal service types: HTTP bodies, SQL rows, and storage or database traits.
//! No server binary here. Callers and future binaries share these definitions.
//!
//! # Rules
//! - JSON types use `deny_unknown_fields` unless the value is an open policy map.
//! - Content reads use lowercase sha256 hex keys. Uploads are init then complete.
//! - The static registry feed matches crates/library static registry work (#987).
//!
//! # Dependencies
//! - docs/portal-api.md
//! - crates/portal/tests/fixtures/
//!
//! # Do not
//! - Commit deployment secrets, hostnames or lab addresses.
//! - Panic, unwrap or expect in library code paths.
pub mod accounts;
pub mod api;
pub mod blob_local;
pub mod blob_memory;
pub mod config;
pub mod error;
pub mod feed;
pub mod moderation;
pub mod policy;
pub mod rate_limit;
pub mod schema;
pub mod storage;

pub use error::PortalError;
pub mod workflow;
