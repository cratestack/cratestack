//! On-device SQLite backend for the CrateStack ORM.
//!
//! Designed to run inside a mobile app via FFI: synchronous (no tokio),
//! single-connection (single-user device), and **policy-free** (authorization
//! is the app's concern on-device, not the storage layer's). The public
//! surface mirrors `cratestack-sqlx`'s ergonomics so the same `.cstack`
//! schemas drive both backends.

mod batch;
mod create_defaults;
mod delegate;
mod key;
mod render;
mod row;
mod runtime;
#[cfg(not(target_arch = "wasm32"))]
mod store_files;
mod value;

pub mod bootstrap;
pub mod ddl;
pub mod ffi;
#[cfg(target_arch = "wasm32")]
pub mod opfs;

pub use cratestack_sql::{
    CoalesceExpr, CoalesceFilter, ConflictTarget, CreateDefault, CreateDefaultType,
    CreateModelInput, DatabaseDefault, FieldRef, Filter, FilterExpr, FilterOp, GeneratedDefault,
    GeneratedValue, InsertIfAbsentOutcome, IntoColumnName, IntoSqlValue, JsonFilter, JsonTextPath,
    LiteralDefault, ModelColumn, ModelDescriptor, ModelPrimaryKey, NullOrder, OrderClause,
    Orderable, Projection, RelatedReadScope, RelationFilter, RelationHop, RelationInclude,
    RelationQuantifier, SortDirection, SqlColumnValue, SqlValue, SqliteDialect, Unorderable,
    UpdateModelInput, UpsertModelInput, VectorDistanceExpr, VectorDistanceFilter, VectorMetric,
    coalesce, is_orderable, order_value_sql, wrap_filter,
};
// Re-exported only so a workspace that enables `postgis` elsewhere still
// resolves these paths through this facade; the embedded backend fails
// loud on any actual spatial op (see `render::filter`).
#[cfg(feature = "postgis")]
pub use cratestack_sql::{SpatialFilter, SpatialPoint, point};

pub use batch::{BatchCreate, BatchDelete, BatchGet, BatchUpdate, BatchUpdateItem, BatchUpsert};
pub use create_defaults::UnfilledDefault;
pub use delegate::agg;
pub use delegate::{
    Aggregate, AggregateColumn, AggregateCount, AggregateExpr, CreateRecord, DeleteMany,
    DeleteRecord, FindMany, FindManyWith, FindUnique, GroupedAggregate, HavingExpr, InsertIfAbsent,
    ModelDelegate, ProjectedFindMany, ProjectedFindUnique, UpdateMany, UpdateManySet, UpdateRecord,
    UpdateRecordSet, UpsertRecord, ViewDelegate, ViewDelegateNoUnique,
};
pub use key::SqliteKey;
pub use render::{
    render_delete, render_delete_by_key, render_delete_many, render_insert,
    render_insert_if_absent, render_insert_if_absent_read_back, render_select,
    render_select_by_key, render_select_by_pk, render_update, render_update_by_key,
    render_update_many, render_upsert, render_upsert_with_conflict,
};
pub use row::{FromPartialRusqliteRow, FromRusqliteRow};
pub use runtime::{RusqliteError, RusqliteRuntime};
#[cfg(not(target_arch = "wasm32"))]
pub use store_files::delete_store;
pub use value::{
    DateTimeColumn, DecimalColumn, JsonColumn, SqlValueParam, UuidColumn, decode_datetime,
    decode_decimal, decode_json, decode_uuid,
};

pub use rusqlite;
