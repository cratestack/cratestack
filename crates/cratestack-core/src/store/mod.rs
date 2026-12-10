//! Pluggable storage traits for idempotency, rate limiting, and client state,
//! shared between transport and backend-runtime crates.

pub mod client_state;
pub mod idempotency;
pub mod offline_queue;
pub mod ratelimit;

pub use client_state::{
    ClientStateStore, InMemoryStateStore, JsonFileStateStore, PersistedClientState,
    RequestJournalEntry,
};
pub use idempotency::IdempotencyStore;
pub use offline_queue::{Enqueued, OfflineQueueStore, QueueItem, QueueStatus, QueuedRequest};
pub use ratelimit::{
    BoundedOutcome, BucketBudget, Charged, ConsumeRequest, MAX_TTL_SECS, RateLimitConfig,
    RateLimitDecision, RateLimitStore, bucket_ttl_secs, scope_ttl_secs,
};
