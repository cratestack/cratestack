//! CrateStack embedded facade — rusqlite + shared schema surface.
//!
//! This crate is the embedded slice of the framework. It re-exports the
//! shared schema / parser / policy / SQL surface plus the `rusqlite 0.40`
//! runtime, which compiles to native targets *and* to
//! `wasm32-unknown-unknown` (via rusqlite's transparent FFI switch to
//! `sqlite-wasm-rs`).
//!
//! It deliberately does **not** depend on `cratestack-sqlx` or
//! `cratestack-axum`. Neither compiles on `wasm32`, and keeping them out of
//! the dep graph also lets backend services depend on the official `sqlx`
//! umbrella crate alongside the server facade without `libsqlite3-sys`
//! collisions. It does re-export the generated HTTP client runtime
//! (`client_rust`), which builds for native and `wasm32` alike.
//!
//! For backend services on Postgres, depend on
//! [`cratestack-pg`](../cratestack-pg) instead. The two crates are
//! strictly disjoint by design.
//!
//! Schema macros emit `::cratestack::*` paths, so consumers rename this
//! crate via Cargo's `package =` field:
//!
//! ```toml
//! [dependencies]
//! cratestack = { package = "cratestack-sqlite", version = "0.4" }
//! ```

// Generated HTTP client runtime — so that hybrid consumers (e.g. a NAPI /
// Tauri shell, or a browser app, that ships an embedded SQLite DB *and*
// calls a remote backend over HTTP) can use `include_client_schema!`
// alongside `include_embedded_schema!`. On every target, `wasm32`
// included (cratestack#1104): there `reqwest` goes through `fetch`, and
// only the blocking `RuntimeHandle` is left out.
pub use cratestack_client_rust as client_rust;
// The wire codecs, at the facade root so a consumer never adds
// `cratestack-codec-cbor` / `cratestack-codec-json` just to name one
// (`envelope_layer`/`rpc_router` callers and `CratestackClient::new` take a
// codec). They are the same types as `client_rust::CborCodec` /
// `client_rust::JsonCodec`; this only makes the path discoverable.
pub use cratestack_client_rust::CborCodec;
#[cfg(feature = "codec-json")]
pub use cratestack_client_rust::JsonCodec;
pub use cratestack_core::*;
pub use cratestack_macros::{
    include_client_schema, include_embedded_schema, include_server_schema,
};
pub use cratestack_parser::{SchemaError, parse_schema, parse_schema_file, parse_schema_named};
pub use cratestack_policy::{
    PolicyExpr, PolicyLiteral, ProcedureArgs, ProcedurePolicy, ProcedurePolicyExpr,
    ProcedurePolicyLiteral, ProcedurePredicate, ReadPolicy, ReadPredicate, RelationQuantifier,
    authorize_procedure,
};

// SQL primitives shared by every backend — re-exported directly from
// `cratestack-sql` so consumers don't transit through any runtime crate.
pub use cratestack_sql::{
    CoalesceExpr, CoalesceFilter, Collation, ConflictTarget, CreateDefault, CreateDefaultType,
    CreateModelInput, DatabaseDefault, FieldRef, Filter, FilterExpr, FilterOp, GeneratedDefault,
    GeneratedValue, IntoColumnName, IntoSqlValue, JsonFilter, JsonTextPath, KeysetColumn,
    KeysetLeaf, LiteralDefault, ModelColumn, ModelDescriptor, ModelPrimaryKey, NullOrder,
    OrderClause, Orderable, Projection, ReadSource, RelatedReadScope, RelationFilter, RelationHop,
    RelationInclude, SortDirection, SqlColumnValue, SqlValue, Unorderable, UpdateModelInput,
    UpsertModelInput, VectorDistanceExpr, VectorDistanceFilter, VectorMetric, ViewDescriptor,
    WriteSource, coalesce, is_orderable, keyset_after, keyset_order_spec, order_value_sql,
    parse_keyset_sort, wrap_filter,
};
/// PostGIS query surface (cratestack#842) — gated in
/// `cratestack-sql` and forwarded through this crate's own
/// `postgis` feature.
#[cfg(feature = "postgis")]
pub use cratestack_sql::{SpatialFilter, SpatialPoint, point};

pub use regex;
pub use serde;
pub use serde_json;
pub use tracing;
pub use uuid;

// `Json<T>` is a serde-only newtype here — sqlx isn't in the dep graph,
// so the model struct can be assembled and read by the rusqlite-side
// `FromRusqliteRow` decoder without pulling tokio-net.
pub use cratestack_core::Json;

// Embedded SQLite backend — wasm32-compatible alongside native (mobile,
// desktop), via rusqlite 0.40's transparent FFI switch to `sqlite-wasm-rs`.
pub use cratestack_rusqlite as rusqlite_backend;
// `DecimalColumn` only exists when a decimal backend is selected
// (cratestack#505) — see `cratestack-core/src/decimal.rs`'s module doc.
#[cfg(any(feature = "decimal-rust-decimal", feature = "decimal-bigdecimal"))]
pub use cratestack_rusqlite::DecimalColumn;
pub use cratestack_rusqlite::{
    DateTimeColumn, FromPartialRusqliteRow, FromRusqliteRow, JsonColumn, RusqliteError,
    RusqliteRuntime, SqlValueParam, SqliteKey, UuidColumn, rusqlite,
};
// Store lifecycle (cratestack#1382): `delete_store` removes a file store with its sidecars.
#[cfg(not(target_arch = "wasm32"))]
pub use cratestack_rusqlite::delete_store;
