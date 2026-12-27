//! Idempotency-key middleware.
//!
//! Protects mutating routes against duplicate execution. On the first request
//! with a given `Idempotency-Key`, the handler runs and the captured response
//! is persisted. Subsequent requests with the same key replay the stored
//! response if the request body hashes match, or return `422` with a
//! `idempotency_key_conflict` code if a different body is sent under the same
//! key (per the draft IETF spec).
//!
//! Usage:
//! ```text
//! use cratestack_axum::idempotency::{IdempotencyLayer, SqlxIdempotencyStore};
//! use std::net::SocketAddr;
//! let store = std::sync::Arc::new(SqlxIdempotencyStore::new(pool.clone()));
//! let router = generated_router.layer(IdempotencyLayer::new(store, std::time::Duration::from_secs(24 * 3600)));
//!
//! // The default principal fingerprint keys on a `VerifiedPrincipal`
//! // extension when one is present (the COSE envelope layer inserts it),
//! // otherwise hashes `Authorization` when present
//! // and otherwise falls back to the verified TCP peer address, which
//! // axum only populates via `ConnectInfo<SocketAddr>` when the server is
//! // served through `into_make_service_with_connect_info`:
//! let listener = tokio::net::TcpListener::bind(addr).await?;
//! axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await?;
//! ```
//!
//! **This wiring matters.** Nothing in this crate — and, as of this
//! writing, no example shipped in this repository — serves through
//! `into_make_service_with_connect_info` by default; every example uses
//! plain `into_make_service()`. Without it, `ConnectInfo<SocketAddr>` is
//! never present in request extensions, so *every* request without an
//! `Authorization` header is refused with `412 Precondition Failed`
//! (cratestack#416 — the default used to silently collapse such requests
//! onto a shared `"anonymous"` namespace instead; it now refuses rather
//! than risk that collision). Consumers who authenticate via cookies/mTLS
//! rather than an `Authorization` header — and who cannot serve through
//! `into_make_service_with_connect_info` — must supply
//! [`IdempotencyLayer::with_principal_fingerprint`] explicitly.
//!
//! # Where the decision is made
//!
//! Not here. Since ADR 0015 slice 1, everything in this module is the
//! HTTP adapter around [`cratestack_exec::OpExecutor`] (L3): it derives
//! the principal, parses the key, hashes the request, and renders the
//! answer — but whether to reserve is `OpExecutor::admit`'s call. The
//! split follows `docs/design/layering.md` §2's L3 exclusions: a method,
//! a `HeaderMap` and a `Response` are transport facts and stay at L4.
//!
//! # Honouring `@no_idempotency`
//!
//! The layer is opt-in at the consumer's router, and by default it
//! reserves for every keyed request on a mutating method — exactly as it
//! always did. To let a schema's `@no_idempotency` procedures (and its
//! reads) skip reservation, install a resolver over the generated
//! descriptors:
//!
//! ```text
//! // transport rpc
//! IdempotencyLayer::new(store, ttl)
//!     .with_op_resolver(build_rpc_op_resolver(cratestack_schema::axum::OPS));
//! // REST
//! IdempotencyLayer::new(store, ttl)
//!     .with_op_resolver(build_rest_op_resolver(cratestack_schema::axum::ROUTE_TRANSPORTS));
//! ```
//!
//! Both resolvers fail closed toward **reserving** on any lookup miss —
//! the opposite polarity from `crate::ratelimit`'s filters, and
//! deliberately so; see [`build_rest_op_resolver`]'s module docs.
//!
//! Two things to know before installing one:
//!
//! - **A nested router needs its mount prefix.** Descriptors record the
//!   path the schema declares, but `MatchedPath`/`Uri::path` report the
//!   full path including the mount, so under `Router::nest("/api", ..)`
//!   every lookup misses and `@no_idempotency` silently does nothing. Use
//!   [`build_rest_op_resolver_with_prefix`] /
//!   [`build_rpc_op_resolver_with_prefix`].
//! - **The exemption is wider than the attribute.** A resolver exempts
//!   everything marked `idempotent_by_default`, which is annotated
//!   procedures *and* every read op (`query procedure`, model
//!   `list`/`get`). "Read op" is not "`GET` request": under `transport
//!   rpc` reads are dispatched by `POST /rpc/{op_id}`, so they do reach
//!   this layer and are exempted; under REST they are `GET` and never
//!   reach it, so there the exemption is a no-op. Nothing stops a `query
//!   procedure` from writing; if one does, installing a resolver removes
//!   its protection, and on RPC that is a live path.

mod complete;
mod fingerprint;
mod finish;
mod hash;
mod headers;
mod layer;
pub(crate) mod mount_prefix;
mod parse;
mod record;
mod reserve;
mod responses;
mod rest_op_resolver;
mod rpc_op_resolver;
mod service;
mod store;
mod stream_bypass;
mod unrecorded;

#[cfg(test)]
mod tests_error_body;
#[cfg(test)]
mod tests_fingerprint;
#[cfg(test)]
mod tests_fingerprint_principal;
#[cfg(test)]
mod tests_hash;
#[cfg(test)]
mod tests_headers;
#[cfg(test)]
mod tests_op_resolver;
#[cfg(test)]
mod tests_op_resolver_nested;
#[cfg(test)]
mod tests_parse;
#[cfg(test)]
mod tests_stream_bypass;
#[cfg(test)]
mod tests_unrecorded;

pub use fingerprint::legacy_principal_fingerprint;
pub use hash::{hash_request, is_idempotent_target_method};
pub use headers::{decode_headers, encode_headers};
pub use layer::IdempotencyLayer;
pub use parse::parse_idempotency_key;
pub use record::{IdempotencyRecord, ReservationOutcome};
pub use rest_op_resolver::{build_rest_op_resolver, build_rest_op_resolver_with_prefix};
pub use rpc_op_resolver::{build_rpc_op_resolver, build_rpc_op_resolver_with_prefix};
pub use service::IdempotencyService;
pub use store::{IDEMPOTENCY_TABLE_DDL, IdempotencyStore};
pub(crate) use unrecorded::{
    answered, disowned, tag_of, unrecorded_response, unrecorded_tag, with_tag,
};

/// Re-exported so `with_op_resolver` callers can name the type a custom
/// resolver returns without adding a `cratestack-exec` dependency of
/// their own — the crate arrives transitively through whichever facade
/// the consumer already picked.
pub use cratestack_exec::OpAdmission;
