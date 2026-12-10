//! Publishes a server's COSE verification keys at
//! `/.well-known/cratestack/cose-keys` (ADR 0006 §8, cratestack#1012).
//!
//! Feature `cose`. Takes [`CoseVerifyKey`]s, which hold no private half
//! (an HMAC key, whose secret is its signing key, is refused), so a private
//! key cannot reach the endpoint by construction. List the key that signs
//! now first and the keys kept for rotation after it; clients pin their
//! thumbprints at enrolment and the `kid` selects between them.

use axum::{Router, http::header, routing::get};
use bytes::Bytes;
use cratestack_core::CratestackError;
use cratestack_cose::CoseVerifyKey;
use cratestack_cose::keyset::{
    COSE_KEY_SET_MEDIA_TYPE, COSE_KEYS_WELL_KNOWN_PATH, encode_cose_keyset,
};

/// `Cache-Control` of the key set: the same five minutes as `jwks_router`.
/// A key set is not a trust anchor (the pin is), so a stale copy only
/// delays a rotation's new key, never grants trust.
pub const COSE_KEYS_CACHE_CONTROL: &str = "public, max-age=300";

/// A router serving `keys` as a COSE_KeySet (`application/cose-key-set`)
/// at [`COSE_KEYS_WELL_KNOWN_PATH`]. Encoded once, here: fails with
/// `CratestackError::Validation` for an empty or oversized set or an HMAC
/// key. Merge it next to `jwks_router`; it adds no state and no layer.
pub fn cose_keys_router(keys: &[CoseVerifyKey]) -> Result<Router, CratestackError> {
    let body = Bytes::from(encode_cose_keyset(keys)?);
    Ok(Router::new().route(
        COSE_KEYS_WELL_KNOWN_PATH,
        get(move || {
            let body = body.clone();
            async move {
                (
                    [
                        (header::CONTENT_TYPE, COSE_KEY_SET_MEDIA_TYPE),
                        (header::CACHE_CONTROL, COSE_KEYS_CACHE_CONTROL),
                    ],
                    body,
                )
            }
        }),
    ))
}

#[cfg(test)]
#[path = "cose_keys_tests.rs"]
mod tests;
