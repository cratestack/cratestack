//! Freshness and replay for an opened request (steps 5 and 6 of `open.rs`).

use cratestack_core::CratestackError;

use crate::envelope::Inner;
use crate::error::{Reject, backend, misuse};
use crate::replay;

/// Step 5 and 6: freshness and replay. `window` mode (a window store is
/// configured): the `cti` must be a minimal big-endian counter of 1 to 4
/// bytes and is recorded in the window; `iat` is not checked against the
/// clock. `nonce` mode: `iat` within the skew, then `(kid, cti)` recorded.
/// A store failure is a `500`, never an accept (fail closed).
pub(crate) async fn check_replay(
    inner: &Inner,
    kid: &[u8],
    iat: u64,
    cti: &[u8],
) -> Result<(), CratestackError> {
    if let Some(window) = &inner.window_store {
        let counter = replay::window_counter(cti).ok_or_else(|| Reject.into_error())?;
        let verdict = window
            .accept(kid, counter)
            .await
            .map_err(|error| backend("replay window store", error))?;
        return if verdict.is_accepted() {
            Ok(())
        } else {
            Err(Reject.into_error())
        };
    }
    let store = inner
        .nonce_store
        .as_ref()
        .ok_or_else(|| misuse("opening a request needs a nonce store or a replay window store"))?;
    if !replay::is_fresh((inner.clock)(), iat, inner.skew_secs) {
        return Err(Reject.into_error());
    }
    let expires_at =
        replay::nonce_expiry(iat, inner.skew_secs).ok_or_else(|| Reject.into_error())?;
    let first = store
        .record_if_unseen(&replay::nonce_key(kid, cti), expires_at)
        .await
        .map_err(|error| backend("nonce store", error))?;
    if first {
        Ok(())
    } else {
        Err(Reject.into_error())
    }
}
