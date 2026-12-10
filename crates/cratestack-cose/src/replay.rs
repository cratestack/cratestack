//! Freshness and replay for `nonce` mode (ADR 0006 §5, the P0 mode).
//!
//! A request carries `iat` (seconds) and a 16-byte random `cti`. The
//! opener accepts it only while `|now - iat| <= skew`, and records
//! `(kid, cti)` in core's [`NonceStore`](cratestack_core::NonceStore) so
//! that a second delivery inside that window is refused. P2's `window`
//! mode (device counters, no time limit) replaces this for device keys.

use cratestack_core::DateTime;
use cratestack_core::{CratestackError, REQUEST_NONCE_LEN, RequestNonce};

/// The default clock skew: 300 s either side of the verifier's clock.
pub const DEFAULT_SKEW_SECS: u64 = 300;

/// The length of the random `cti` the default source produces (§5).
pub const RANDOM_CTI_LEN: usize = 16;

/// Whether `iat` is within `skew` seconds of `now`, in either direction.
/// A future `iat` is as suspect as an old one: accepting it would stretch
/// the window a captured request stays replayable in.
pub(crate) fn is_fresh(now: i64, iat: u64, skew: u64) -> bool {
    (i128::from(now) - i128::from(iat)).unsigned_abs() <= u128::from(skew)
}

/// When the nonce store may forget `(kid, cti)`: `iat + 2·skew + 1`.
///
/// The request stops being fresh at `iat + skew` **on the verifier's
/// clock**, but the store expires entries on **another** clock: the
/// in-memory store compares against `DateTime::now()`, and `cratestack-auth`'s
/// Redis store turns the expiry into a TTL against the recording replica's
/// clock. If the clocks disagree, an entry can vanish while some replica
/// still accepts the request, which is a replay window. The second `skew` is the margin
/// for that disagreement: the deployment already assumes clocks agree
/// within `skew` (every sender's does), so its own replicas and store are
/// held to the same bound. The final second covers the boundary, where
/// `InMemoryNonceStore` drops an entry whose expiry is not strictly in the
/// future. The cost is a working set twice the skew window.
pub(crate) fn nonce_expiry(iat: u64, skew: u64) -> Option<DateTime> {
    let iat = i64::try_from(iat).ok()?;
    let skew = i64::try_from(skew).ok()?;
    let last = iat.checked_add(skew.checked_mul(2)?)?.checked_add(1)?;
    DateTime::from_unix(last, 0)
}

/// The counter a `window`-mode `cti` carries: 1 to 4 bytes, big-endian,
/// minimal (no leading zero byte unless the counter is `0` itself, so each
/// counter has one encoding and two encodings cannot dodge the window).
pub(crate) fn window_counter(cti: &[u8]) -> Option<u32> {
    if cti.is_empty() || cti.len() > 4 || (cti.len() > 1 && cti[0] == 0) {
        return None;
    }
    Some(
        cti.iter()
            .fold(0u32, |acc, byte| (acc << 8) | u32::from(*byte)),
    )
}

/// The key a `(kid, cti)` pair is recorded under. `NonceStore` takes a
/// string, and the store may be shared with other nonce users, so the key is
/// namespaced and hex-encoded; the fixed `kid` length keeps the split
/// between `kid` and `cti` unambiguous.
pub(crate) fn nonce_key(kid: &[u8], cti: &[u8]) -> String {
    let mut key = String::with_capacity(6 + 2 * (kid.len() + cti.len()));
    key.push_str("cose:");
    push_hex(&mut key, kid);
    key.push(':');
    push_hex(&mut key, cti);
    key
}

fn push_hex(out: &mut String, bytes: &[u8]) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
}

/// The default clock: Unix seconds from `DateTime`, which
/// also works on `wasm32-unknown-unknown`.
pub(crate) fn system_clock() -> i64 {
    DateTime::now().unix_seconds()
}

/// The default `cti` source: 16 bytes from the operating system's CSPRNG.
pub(crate) fn random_cti() -> Result<Vec<u8>, CratestackError> {
    let mut cti = vec![0; RANDOM_CTI_LEN];
    getrandom::fill(&mut cti)
        .map_err(|error| CratestackError::Internal(format!("cose cti source failed: {error}")))?;
    Ok(cti)
}

/// A fresh `Cratestack-Nonce`: 16 bytes from the operating system's CSPRNG.
/// Fails with `CratestackError::Internal` if it is unavailable.
///
/// The default nonce source of [`CoseEnvelope::request_nonce`](crate::CoseEnvelope::request_nonce),
/// for a client that sends an unsigned request it wants a verifiable
/// response to. Here and not on `RequestNonce` (which `cratestack-core`
/// defines) since the second #1006 review (decision B-1): drawing it needs
/// `getrandom`, and only this crate selects that crate's
/// `wasm32-unknown-unknown` backend. It replaces 0.13.0's
/// `RequestNonce::random()`.
pub fn random_request_nonce() -> Result<RequestNonce, CratestackError> {
    let mut bytes = [0; REQUEST_NONCE_LEN];
    getrandom::fill(&mut bytes).map_err(|error| {
        CratestackError::Internal(format!("cose request nonce source failed: {error}"))
    })?;
    Ok(RequestNonce::from_bytes(bytes))
}
