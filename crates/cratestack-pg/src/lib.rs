//! CrateStack server facade — Postgres (sqlx) + Axum.
//!
//! This crate is the server-side slice of the framework. It re-exports the
//! shared schema / parser / policy / SQL surface plus the sqlx (Postgres)
//! runtime, Axum HTTP bindings, and the generated Rust client runtime.
//!
//! It deliberately does **not** depend on `cratestack-rusqlite`. That keeps
//! `libsqlite3-sys` out of the dep graph, so consumers can use the official
//! `sqlx` umbrella crate (which optionally declares `sqlx-sqlite` and trips
//! Cargo's `links = "sqlite3"` collision rule) without needing a local
//! `sqlx-shim` workaround.
//!
//! For embedded / mobile / wasm targets, depend on `cratestack-sqlite`
//! instead. The two crates are strictly disjoint by design.
//!
//! Schema macros emit `::cratestack::*` paths, so consumers rename this
//! crate via Cargo's `package =` field:
//!
//! ```toml
//! [dependencies]
//! cratestack = { package = "cratestack-pg", version = "0.4" }
//! ```
//!
//! `sqlx`/`cratestack-sqlx` sit behind the default-on `postgres` Cargo
//! feature (cratestack#329). A `db = None`-only consumer
//! (`include_server_schema!(schema, db = None)`, cratestack#328) can drop
//! `sqlx` from its dependency graph entirely:
//!
//! ```toml
//! [dependencies]
//! cratestack = { package = "cratestack-pg", version = "0.4", default-features = false }
//! ```
//!
//! See `docs/design/no-database-mode.md` for when `db = None` applies and
//! what it gives up.

// Both `cratestack_core` and `cratestack_axum` expose `codec` and
// `transport` modules, and the facade re-exports both crates with a glob.
// The overlap is intentional — consumers reach those via the originating
// crate's path, not the facade root — so silence the ambiguity warning
// rather than dropping either glob.
#![allow(ambiguous_glob_reexports)]

// Re-exported so the axum dispatch tokens `cratestack-macros` generates
// for `@stream` procedures (`crate::axum::procedure::invoke_call`) can
// reference `::cratestack::async_stream::stream!` without every
// consumer adding `async-stream` to their own `Cargo.toml`. Needed
// because the `ProcedureRegistry` trait method's `db`/`ctx` parameters
// are borrowed (`&Cratestack`/`&CratestackContext`), and — per return-position
// `impl Trait` in traits' default lifetime-capture rules — the returned
// `Stream` is only valid as long as those borrows are; wrapping the
// call in a self-contained `async_stream::stream!` generator that owns
// `db`/`ctx`/`registry`/`args` internally is what lets the resulting
// `Stream` outlive the dispatch function's own stack frame (needed
// since it travels all the way into the HTTP response body). Mirrors
// how `futures` is re-exported below for the same
// "codegen references a fixed path, consumers shouldn't have to
// duplicate the dependency" reason.
pub use async_stream;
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
// Re-exported (renamed from the `futures-util` crate, which is what
// actually implements it) so `@stream` procedures' generated
// `ProcedureRegistry` trait method — `impl ::cratestack::futures::Stream<
// Item = Result<T, CratestackError>> + Send` (see
// `cratestack-macros/src/procedure.rs`) — has somewhere to point without
// every consumer adding its own `futures`/`futures-core`/`futures-util`
// dependency. Mirrors how `uuid` is re-exported above (and `DateTime` and
// `jiff` through `cratestack_core::*`) for the same "codegen references a
// fixed path, consumers shouldn't have to duplicate the dependency" reason.
pub use cratestack_macros::{
    include_client_schema, include_embedded_schema, include_server_schema,
};
pub use cratestack_parser::{SchemaError, parse_schema, parse_schema_file, parse_schema_named};
pub use cratestack_policy::{
    PolicyExpr, PolicyLiteral, ProcedureArgs, ProcedurePolicy, ProcedurePolicyExpr,
    ProcedurePolicyLiteral, ProcedurePredicate, ReadPolicy, ReadPredicate, RelationQuantifier,
    authorize_procedure, authorize_query,
};
pub use futures_util as futures;

// SQL primitives shared by every backend — re-exported directly from
// `cratestack-sql` so consumers don't transit through `cratestack-sqlx`.
pub use cratestack_sql::{
    CoalesceExpr, CoalesceFilter, Collation, ConflictTarget, CreateDefault, CreateDefaultType,
    CreateModelInput, FieldRef, Filter, FilterExpr, FilterOp, GeneratedDefault, GeneratedValue,
    InsertIfAbsentOutcome, IntoColumnName, IntoSqlValue, JsonFilter, JsonTextPath, KeysetColumn,
    KeysetLeaf, ModelColumn, ModelDescriptor, ModelPrimaryKey, NullOrder, OrderCatalog,
    OrderClause, OrderRelationEdge, OrderTarget, Orderable, Projection, ReadSource,
    RelatedReadScope, RelationFilter, RelationHop, RelationInclude, ResolvedOrderTarget, SetExpr,
    SortDirection, SqlArray, SqlArrayElement, SqlColumnValue, SqlValue, Unorderable,
    UpdateModelInput, UpsertModelInput, ValueExpr, VectorDistanceExpr, VectorDistanceFilter,
    VectorMetric, ViewDescriptor, WriteSource, coalesce, is_orderable, keyset_after,
    keyset_order_spec, order_value_sql, parse_keyset_sort, resolve_order_target, wrap_filter,
};
/// PostGIS query surface (cratestack#842) — gated in
/// `cratestack-sql` and forwarded through this crate's own
/// `postgis` feature.
#[cfg(feature = "postgis")]
pub use cratestack_sql::{SpatialDistanceExpr, SpatialFilter, SpatialPoint, point};

pub use regex;
pub use serde;
pub use serde_json;
pub use tracing;
pub use uuid;

// `Json<T>` resolves to `cratestack_sqlx::Json<T>` on the server so
// `sqlx::FromRow` decodes Postgres `jsonb` columns into it directly, using
// the plain/untagged codec (cratestack#162) rather than going through
// `serde_json` generically. (For `T = Value`, `Value`'s own hand-written
// `Serialize`/`Deserialize` is untagged too, since cratestack#506 — the
// two codecs agree on shape, they're just independently maintained.) This is
// only possible with the `postgres` feature enabled (cratestack#329): models
// (the only place a "Json" column is decoded from a row) can never exist
// under `db = None` (cratestack#327's guard), so a `postgres`-disabled build
// falls back to `cratestack-core`'s own backend-agnostic `Json<T>` newtype,
// which is all a `db = None` schema's procedure args/returns ever need —
// they only flow through serde (JSON/CBOR codecs), never `sqlx::FromRow`.
#[cfg(not(feature = "postgres"))]
pub use cratestack_core::json::Json;
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::Json;

// `Vector(n)` model fields decode/encode through `pgvector::Vector` at
// the sqlx boundary (see `cratestack-macros`' generated `FromRow` impl
// and `SqlValue::Vector` bind path) — re-exported so macro-emitted
// `::cratestack::pgvector::Vector` paths resolve. Requires this
// facade's own `pgvector` feature, which forwards to both
// `cratestack-macros/pgvector` (the compile-time declaration gate)
// and `cratestack-sqlx/pgvector` (the real column codec) in lockstep.
#[cfg(feature = "pgvector")]
pub use cratestack_sqlx::pgvector;

// `Geography`/`Geometry` model fields decode through
// `cratestack_sqlx::Ewkb` at the sqlx row boundary, so the generated
// `::cratestack::Ewkb` path has to resolve here (cratestack#842).
// Requires this facade's own `postgis` feature, which forwards to both
// `cratestack-macros/postgis` (the compile-time declaration gate) and
// `cratestack-sqlx/postgis` (the column codec) in lockstep.
#[cfg(feature = "postgis")]
pub use cratestack_sqlx::Ewkb;

// -----------------------------------------------------------------------------
// Server surface — axum, audit/idempotency/migrations/isolation.
// -----------------------------------------------------------------------------

pub use cratestack_axum::axum;
pub use cratestack_axum::*;

// Disambiguate the `rpc` module path. Both `cratestack_core` (wire shapes)
// and `cratestack_axum` (binding helpers) expose an `rpc` module, so the
// two `pub use ..::*` globs collide on the name and `::cratestack::rpc::*`
// resolves non-deterministically. Macro-emitted code in `transport rpc`
// schemas references symbols like `encode_rpc_error`,
// `convert_handler_error_response`, `response_to_frame`, and
// `RPC_BINDING_CAPABILITIES` — all of which live in `cratestack-axum::rpc`.
// An explicit `pub use` re-export takes precedence over the globs, pinning
// `::cratestack::rpc` to the axum module (which itself re-exports the wire
// types from `cratestack-core::rpc`).
pub use cratestack_axum::rpc;

/// The MCP binding (ADR 0002, cratestack#1038), behind the `mcp` feature:
/// `StdioServer` and `StreamableHttpServer` (cratestack#1039), the `McpTools`
/// trait the generated `cratestack_schema::mcp` module implements, and the
/// runtime helpers it names.
#[cfg(feature = "mcp")]
pub use cratestack_mcp as mcp;

/// The RFC 9727 API catalogue, behind the `catalog` feature: the `catalog`
/// config section ([`catalog::CatalogSection`]), its rules, and
/// [`catalog::Catalog`], which answers `/.well-known/api-catalog`
/// (`Catalog::router` for axum, `Catalog::response` without it). Mounted
/// by hand beside the generated routes, outside any authentication layer.
#[cfg(feature = "catalog")]
pub use cratestack_catalog as catalog;

/// The WebTransport subscription binding
/// (`docs/design/subscriptions-websocket.md` §6a). A schema declaring
/// `extension webtransport { }` binds it to its generated dispatcher with
/// `db.subscriptions().webtransport(config, auth)`.
#[cfg(feature = "webtransport")]
pub use cratestack_webtransport as webtransport;

/// The WebSocket subscription binding
/// (`docs/design/subscriptions-websocket.md` §6). A schema declaring
/// `extension websocket { }` mounts it with
/// `router.merge(db.subscriptions().websocket(config, auth))`.
#[cfg(feature = "websocket")]
pub use cratestack_websocket as websocket;

// Everything below is sqlx (Postgres)-backed and only compiled in when the
// default-on `postgres` feature is enabled (cratestack#329). A `db = None`
// -only consumer builds with `default-features = false` (or explicitly
// disables `postgres`) to drop `sqlx`/`cratestack-sqlx` from its dependency
// graph entirely — nothing generated under `db = None` ever references these
// symbols, since models (the only consumers of them) can never exist in a
// `datasource { provider = "none" }` schema.
/// Without `postgres` (`db = None`) the backplane-only handle, which
/// `cratestack-api` exports too, rather than the glob's schema-AST `Topic`.
#[cfg(not(feature = "postgres"))]
pub use cratestack_core::TopicHandle as Topic;
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::AUDIT_TABLE_DDL;
/// Subscription backplanes (`docs/design/subscriptions-websocket.md` §4):
/// `PgNotifyBackplane` is the default; `InProcessBackplane` serves a single
/// replica. Swap with `Cratestack::builder(pool).with_backplane(..)`.
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::backplane::{InProcessBackplane, PgNotifyBackplane};
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::sqlx;
/// A schema `topic`'s handle (slice S4): `db.topics().<topic>(key)`.
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::topic::Topic;
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::{
    AdvisoryKey, Isolation, MAX_ATTEMPTS_CEILING, PgKey, PgPoolConfig, RetryPolicy, Tx, TxOptions,
    cratestack_error_from_sqlx, run_in_isolated_tx, run_in_isolated_tx_with_retries,
};
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::{
    Aggregate, AggregateColumn, AggregateCount, AggregateExpr, Claim, ClaimSet, CreateRecord,
    CreateWithoutReturning, DeleteMany, DeleteRecord, FindMany, FindManyWith, FindUnique,
    FromPartialPgRow, GroupedAggregate, HavingExpr, InsertIfAbsent, Lock, ModelDelegate, NoValues,
    ProjectedFindMany, ProjectedFindUnique, RunInTxOutcome, ScopedAggregate, ScopedAggregateColumn,
    ScopedAggregateCount, ScopedClaim, ScopedClaimSet, ScopedCreateRecord,
    ScopedCreateWithoutReturning, ScopedDeleteMany, ScopedDeleteRecord, ScopedFindMany,
    ScopedFindManyWith, ScopedFindUnique, ScopedGroupedAggregate, ScopedInsertIfAbsent,
    ScopedModelDelegate, ScopedProjectedFindMany, ScopedProjectedFindUnique, ScopedShapedFindMany,
    ScopedUpdateMany, ScopedUpdateManySet, ScopedUpdateRecord, ScopedUpdateRecordSet,
    ScopedUpsertRecord, ScopedUpsertRecordDoNothing, ShapedFindMany, SqlxIdempotencyStore,
    SqlxReplayWindowStore, UpdateMany, UpdateManySet, UpdateRecord, UpdateRecordSet, UpsertOutcome,
    UpsertRecord, UpsertRecordDoNothing, ViewDelegate, ViewDelegateNoUnique, WideInt, agg,
    create_record_with_executor, update_record_with_executor,
};
#[cfg(feature = "postgres")]
pub use cratestack_sqlx::{
    DATABASE_AHEAD_CODE, MIGRATION_LOCK_KEY, MIGRATIONS_TABLE_DDL, Migration, MigrationState,
    MigrationStatus, apply_pending, ensure_migrations_table, status,
};

/// Crypto provider selection for FIPS-validated deployments.
///
/// **`crypto-aws-lc-rs` is not implemented yet.** Enabling it is a hard
/// `compile_error!`, not a working FIPS mode — this used to return `Ok(())`
/// without installing any provider, which is a false assurance in a
/// compliance-facing API: a service that called this and checked for `Ok`
/// got an affirmative return while still running on the non-FIPS `ring`
/// backend. See <https://github.com/cratestack/cratestack/issues/334>.
///
/// Making this real requires the TLS backend becoming a genuine choice
/// across `cratestack-sqlx` and `cratestack-client-rust` (both currently
/// hard-select `ring`), not just adding `aws-lc-rs` as a dependency here —
/// Cargo features are additive, so enabling `crypto-aws-lc-rs` today would
/// only add a second provider alongside `ring`, not replace it. Until that
/// backend-selection work lands, this function fails to compile under the
/// feature rather than silently lying about what it installed.
pub fn install_fips_crypto_provider() -> Result<(), cratestack_core::CratestackError> {
    #[cfg(feature = "crypto-aws-lc-rs")]
    {
        compile_error!(
            "cratestack-pg's `crypto-aws-lc-rs` feature does not install a FIPS-validated \
             crypto provider yet — see install_fips_crypto_provider's doc comment and \
             https://github.com/cratestack/cratestack/issues/334. Do not enable this feature."
        )
    }
    #[cfg(not(feature = "crypto-aws-lc-rs"))]
    {
        Err(cratestack_core::CratestackError::Internal(
            "cratestack was not compiled with `crypto-aws-lc-rs` feature; \
             FIPS-validated crypto provider is unavailable"
                .to_owned(),
        ))
    }
}

mod envelope_fn;

// Doctest-only: the compile-time half of the `@isolation` escape test.
#[cfg(all(doctest, feature = "postgres"))]
mod isolation_doctests;

#[doc(hidden)]
pub mod __private {
    /// The generated `envelope_layer`'s body, which this facade's
    /// `__envelope_layer_fn!` forwards to under its `envelope` feature
    /// (`envelope_fn.rs`).
    #[cfg(feature = "envelope")]
    pub use cratestack_axum::__envelope_layer_fn_body as envelope_layer_fn_body;

    #[cfg(feature = "postgres")]
    pub use cratestack_sqlx::SqlxRuntime;
    // Not part of the public API surface — the generated
    // `Cratestack::dispatch_audit_sink` (cratestack#534) is the
    // consumer-facing wrapper around this; see its doc comment.
    #[cfg(feature = "postgres")]
    pub use cratestack_sqlx::dispatch_audit_sink;

    pub use cratestack_axum::rpc::{cbor_frame_headers, is_cbor_seq_batch, serve_cbor_seq_batch};
    /// Re-exports for the macro-emitted RPC dispatcher. Not part of the
    /// public API surface — schema authors should never reference these
    /// directly. Public helpers live at `cratestack::rpc::*`.
    pub use cratestack_axum::rpc::{decode_rpc_body, encode_rpc_value, response_to_frame};

    pub use cratestack_axum::rpc::StreamBounds;
    /// `@@subscribe` SSE dispatch (`GET /rpc/subscribe/{op_id}`, design
    /// doc §3.4a, cratestack#390): the bounded-channel bridge from a
    /// `CratestackEventBus` push callback to a `Stream`, and the encoder that
    /// turns that `Stream` into a `text/event-stream` response. Not
    /// part of the public API surface for the same reason as the rest
    /// of this module.
    pub use cratestack_axum::rpc::{
        FeedEvent, SseCodec, SubscribeBinding, SubscribeQuery, admit_subscribe_stream,
        decode_subscribe_open_body, encode_model_event_sse_response, encode_subscribe_error,
        guarded_receiver_stream, model_events, model_feed, negotiate_subscribe_binding,
        project_event_fields, route_event, serve_subscription, serve_subscription_admitted,
        serve_subscription_with, split_subscribe_query, subscribe_input_query,
        subscription_channel, until_credential_expires, until_principal_ends,
    };
    /// `transport rpc cbor_only` (cratestack#1380): the CBOR sequence
    /// binding alone, with CBOR refusals.
    pub use cratestack_axum::rpc::{
        encode_cbor_only_subscribe_error, negotiate_cbor_only_subscribe_binding,
        serve_cbor_only_subscription,
    };
    /// A `subscription procedure`'s arguments and items (slice S4).
    pub use cratestack_axum::rpc::{procedure_feed, procedure_input_query, procedure_query_args};
    /// A subscription feed's filter, decided in memory per event (slice S3).
    pub use cratestack_sql::{filter_in_memory_columns, filter_matches};
    /// The subscriber's read policy, decided per event in the same
    /// dispatch (an event has no query to push the policy into).
    #[cfg(feature = "postgres")]
    pub use cratestack_sqlx::{
        missing_policy_columns, record_readable, refuse_unreadable_subscription,
    };
}
