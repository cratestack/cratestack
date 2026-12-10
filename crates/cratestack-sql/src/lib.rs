//! Dialect-agnostic SQL primitives shared by the Postgres (`cratestack-sqlx`)
//! and SQLite (`cratestack-rusqlite`) backends.
//!
//! This crate carries the type definitions every backend agrees on:
//!
//! - [`SqlValue`] / [`SqlColumnValue`] — value envelopes used to bind data
//! - [`CreateModelInput`] / [`UpdateModelInput`] / [`UpsertModelInput`] —
//!   traits the codegen emits
//! - [`Filter`] / [`FilterExpr`] / [`FieldRef`] — query AST
//! - [`OrderClause`] / [`SortDirection`] — ordering AST
//! - [`ModelDescriptor`] / [`ModelColumn`] / [`CreateDefault`] — schema
//!   metadata baked into compiled code by `include_schema!`
//!
//! Rendering SQL strings, executing queries, and any DB-driver coupling
//! live in the backend crates.

mod collation;
mod descriptor;
mod dialect;
mod filter;
mod idempotency;
mod keyset;
mod order;
mod order_catalog;
mod relation_path;
mod relation_scope;
mod values;

pub use collation::Collation;
pub use descriptor::{
    CreateDefault, CreateDefaultType, DatabaseDefault, EventTarget, GeneratedDefault,
    GeneratedValue, LiteralDefault, ModelColumn, ModelDescriptor, ReadSource, ViewDescriptor,
    WriteSource,
};
pub use dialect::{Dialect, PostgresDialect, SqliteDialect};
pub use filter::eval::{in_memory_columns as filter_in_memory_columns, matches as filter_matches};
pub use filter::{
    CoalesceExpr, CoalesceFilter, FieldRef, Filter, FilterExpr, FilterOp, IntoColumnName,
    JsonFilter, JsonTextPath, RelationFilter, RelationQuantifier, VectorDistanceExpr,
    VectorDistanceFilter, VectorMetric, coalesce,
};
/// PostGIS query surface (cratestack#842) — gated behind this crate's
/// `postgis` feature, which the backend facades forward from their own.
#[cfg(feature = "postgis")]
pub use filter::{SpatialDistanceExpr, SpatialFilter, SpatialPoint, point};
pub use idempotency::IDEMPOTENCY_TABLE_DDL;
pub use keyset::{KeysetColumn, KeysetLeaf, keyset_after, keyset_order_spec, parse_keyset_sort};
pub use order::{NullOrder, OrderClause, OrderTarget, SortDirection};
pub use order_catalog::{
    OrderCatalog, OrderRelationEdge, ResolvedOrderTarget, resolve_order_target,
};
pub use relation_path::{
    Orderable, RelationHop, Unorderable, is_orderable, order_value_sql, wrap_filter,
};
pub use relation_scope::RelatedReadScope;
pub use values::{
    ConflictTarget, CreateModelInput, DecimalLike, FilterValue, InsertIfAbsentOutcome,
    IntoSqlValue, ModelPrimaryKey, Projection, RelationInclude, SetExpr, SqlArray, SqlArrayElement,
    SqlColumnValue, SqlValue, UpdateModelInput, UpsertModelInput, ValueExpr,
    find_duplicate_sql_value,
};
