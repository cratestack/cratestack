//! L3 — Execution. The transport-neutral middle of an operation.
//!
//! This crate is the `OpExecutor` [`docs/design/rpc-transport.md`][rpc] §4
//! has specified since 2026-05-15 and [`docs/design/layering.md`][lay] §2
//! has named as the one layer that did not exist. ADR 0015 (accepted,
//! amended 2026-09-03) settles building it, one concern per slice. Slices
//! 1 and 2 are here: **idempotency and rate-limit admission** — see
//! "Scope" below.
//!
//! [rpc]: https://github.com/cratestack/cratestack/blob/main/docs/design/README.md
//! [lay]: https://github.com/cratestack/cratestack/blob/main/docs/design/README.md
//!
//! # Why the dependency list is one workspace crate long
//!
//! `layering.md` §2's L3 section states two exclusions, and both of them
//! are load-bearing rather than stylistic:
//!
//! - **Nothing transport-shaped.** No `http::HeaderMap`, no `tower::Layer`,
//!   no `axum::Response`. That is why [`OpInput::fingerprint`] arrives
//!   already computed instead of being hashed here: method, path+query and
//!   content-type are transport facts, and a `[u8; 32]` that the HTTP
//!   adapter still produces byte-for-byte the way it always did is what
//!   makes "the wire did not change" a provable claim rather than a hope.
//! - **Nothing backend-shaped.** No `sqlx::Transaction`, no `rusqlite`.
//!   Audit *persistence* in particular cannot move here — it commits inside
//!   the mutation's own transaction (`cratestack-sqlx/src/audit.rs`), and
//!   threading `&mut Transaction` through a transport-neutral interface is
//!   exactly what this exclusion forbids (ADR 0015, Consequences).
//!
//! Subtract both and what is left needs `cratestack-core` (for
//! [`cratestack_core::IdempotencyStore`], `CratestackError`,
//! `OpDescriptor`/`RouteTransportDescriptor`) and `uuid` (the reservation
//! token type the L1 store trait already uses). There is no third
//! dependency to justify, which is the shape the layer was supposed to
//! have.
//!
//! # ADR 0012: a function over collaborators, never a registry
//!
//! [`OpExecutor`] is constructed with the collaborators it will use and
//! holds them in named fields. It does not look anything up by type at
//! runtime. ADR 0012 (accepted) rejects an IoC container specifically
//! because a type-keyed lookup would make
//! `examples/no-database-verification`'s proof — `cargo tree | grep -i
//! sqlx` returning nothing — unstateable: what a container resolves is not
//! visible in the dependency graph. ADR 0015's decision text repeats the
//! constraint for this crate by name ("a function over an already-chosen
//! set of collaborators, never a registry").
//!
//! # Scope: slices 1 and 2
//!
//! - **Slice 1, idempotency admission** — [`OpExecutor::admit`],
//!   [`OpExecutor::complete`], [`OpExecutor::release`].
//! - **Slice 2, rate-limit admission** (cratestack#877) —
//!   [`OpExecutor::with_rate_limit`], [`OpExecutor::rate_limit_applies`],
//!   [`OpExecutor::admit_rate_limit`]. The decision (is this op limited,
//!   and what does an unidentified op get) and the store call live here;
//!   key derivation, enforcing the lookup timeout, applying the
//!   store-error policy and the rendered responses stay at the transport.
//!   See the `rate_limit` module for why it answers with
//!   [`RateLimitAdmission`] rather than a new [`Admission`] variant.
//! - **The store-error policy type** (cratestack#1038 decision,
//!   2026-09-24) — [`StoreErrorPolicy`] and [`DEFAULT_STORE_TIMEOUT`],
//!   moved from `cratestack-axum` so HTTP and MCP take the same setting.
//!   A value, not a collaborator: the executor does not hold it, and each
//!   transport applies it to the error [`OpExecutor::admit_rate_limit`]
//!   hands back.
//!
//! Audit stays where it is, row-level policy on subscriptions stays
//! unenforced, and [`OpInput::ctx`] is always `None`. Those are later
//! slices, not omissions.

mod admission;
mod executor;
mod input;
mod rate_limit;
mod signed_identity;
mod store_error;

#[cfg(test)]
mod tests_admission;
#[cfg(test)]
mod tests_executor;
#[cfg(test)]
mod tests_rate_limit;
#[cfg(test)]
mod tests_rate_limit_fail;
#[cfg(test)]
mod tests_signed_identity;
#[cfg(test)]
mod tests_store_error;

pub use admission::Admission;
pub use executor::OpExecutor;
pub use input::{OpAdmission, OpInput};
pub use rate_limit::{RateLimitAdmission, RateLimitBucket};
pub use signed_identity::SignedIdentity;
pub use store_error::{DEFAULT_STORE_TIMEOUT, StoreErrorPolicy};
