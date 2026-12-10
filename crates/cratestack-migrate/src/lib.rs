//! Schema diff and migration generator for `.cstack`.
//!
//! This crate is the **authoring** side of the migration story. The
//! runner that applies SQL to a database lives in `cratestack-sqlx`
//! (forward-only, checksum-protected) and consumes the SQL produced
//! here identically to hand-written migrations.
//!
//! See ADR 0004 for the full design:
//! <https://cratestack.dev/internals/schema-diff-adr>.

mod checksum;
mod convert;
mod diff;
pub mod emit;
mod error;
#[cfg(feature = "postgres-introspect")]
pub mod introspect;
pub mod ir;
mod naming;
mod projection;
mod snapshot;
mod storage_stamp;

pub use checksum::projections_checksum;
pub use convert::TableProjection;
pub use diff::views::ViewProjection;
pub use diff::{diff, diff_for_drift, diff_projections};
pub use emit::{EmittedMigration, ValidateMigration};
pub use error::MigrateError;
pub use naming::{check_name, column_name, fk_name, index_name_unique, not_null_name, table_name};
pub use projection::{EnumProjection, Projections, project};
pub use snapshot::{
    SNAPSHOT_FORMAT_VERSION, Snapshot, read_or_empty, read_snapshot, write_snapshot,
};
pub use storage_stamp::stamp_storage_names;
