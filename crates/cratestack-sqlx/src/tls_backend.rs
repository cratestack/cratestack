//! The TLS backend sqlx connects with: `tls-ring` (the default) or
//! `tls-aws-lc-rs`, a choice since meta-whatsapp-rs roadmap U2 (the second
//! step of cratestack#334). The workspace's `sqlx-core` entry names none, so
//! one of these two features is the only thing that gives sqlx TLS.
//!
//! Neither on is refused at compile time. sqlx without TLS still connects:
//! `sslmode=prefer`, the default, falls back to plain text, and
//! `sslmode=require` fails only when the first connection is opened. A
//! consumer that turns default features off (`default-features = false`)
//! and forgets the TLS feature gets this error instead of a silent
//! downgrade.

#[cfg(not(any(feature = "tls-ring", feature = "tls-aws-lc-rs")))]
compile_error!(
    "cratestack-sqlx needs a TLS backend for Postgres: enable `tls-ring` (the default) or \
     `tls-aws-lc-rs` on the facade you depend on (`cratestack-pg`, `cratestack-service`, \
     `cratestack-outbox`) or on `cratestack-sqlx` itself"
);
