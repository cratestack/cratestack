//! The COSE signed transport for the web (cratestack#1026, ADR 0006 §11):
//! a `ClientEnvelope` class that seals requests and opens responses with
//! `cratestack-cose`, the one implementation. Behind the `cose` feature,
//! which the codec artifact of `@cratestack/cbor-web` is built without; the
//! Dart package's web artifact and `@cratestack/cbor-web`'s separate
//! `./cose` artifact (cratestack#1010) have it.
//!
//! ```text
//! JS binding object ──▶ CallBinding ──▶ Binding ──▶ CoseEnvelope
//!   ▲                   (canonical query, AAD inputs: cratestack-cose)
//!   └── Promise<Uint8Array> / { payload, kid, alg, thumbprint } / { code, message }
//! ```
//!
//! A call returns a `Promise`: the envelope's methods are async (a signer
//! may be), and the future runs on the browser's microtask queue through
//! `future_to_promise` over a clone of the envelope, which is an `Arc`.
//! Errors are plain `{ code, message }` objects, `code` being `"rejected"`
//! (every failed verification, with an empty message) or `"misuse"`. A
//! keystore signer whose callback resolves to a tagged outcome (the Dart
//! package's) adds `"signer_cancelled"`, `"signer_timed_out"` and
//! `"signer_failed"` (cratestack#1151).

mod convert;
mod envelope;
mod error;
mod external;
mod opened;
mod outcome;
mod resume;
mod stream;

#[cfg(test)]
mod tests;

pub use envelope::ClientEnvelope;
pub use opened::{canonical_query, contract_header_value};
pub use stream::{StreamOpener, pinned_server_keys};
