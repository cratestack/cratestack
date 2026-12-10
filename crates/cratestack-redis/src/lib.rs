//! Redis-backed server-side infrastructure for cratestack.
//!
//! Three stores live here:
//!
//! - [`RedisIdempotencyStore`] — Redis implementation of
//!   [`cratestack_axum::idempotency::IdempotencyStore`], used by
//!   [`cratestack_axum::idempotency::IdempotencyLayer`].
//! - [`RedisRateLimitStore`] — Redis implementation of
//!   [`cratestack_axum::ratelimit::RateLimitStore`], used by
//!   [`cratestack_axum::ratelimit::RateLimitLayer`] so token-bucket
//!   state is shared across replicas.
//! - [`RedisReplayWindowStore`] — the per-device anti-replay window of the
//!   COSE envelope's `window` mode (ADR 0006 §5), one atomic Lua script.
//!
//! The Postgres equivalent of the idempotency store lives in
//! `cratestack-sqlx`; this crate is its sibling for deployments that
//! prefer Redis as the durable store for banking-grade guarantees.
//!
//! The client-side `ClientStateStore` Redis implementation (for the
//! generated Rust client's request journal) is a separate concern and
//! lives in `cratestack-client-store-redis`.

mod connection_config;
pub mod idempotency;
pub mod ratelimit;
mod replay_window;
#[cfg(test)]
mod test_support;

pub use idempotency::{RedisIdempotencyStore, RedisIdempotencyStoreConfig};
pub use ratelimit::{RedisRateLimitStore, RedisRateLimitStoreConfig};
pub use replay_window::RedisReplayWindowStore;
