//! The pin as the enrolment response carries it: a key's full RFC 9679
//! thumbprint as 43 characters of unpadded base64url.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use cratestack_core::CratestackError;

use crate::keys::CoseVerifyKey;

/// The pin string for `key`, for the enrolment response's server key list.
pub fn pin_of(key: &CoseVerifyKey) -> String {
    URL_SAFE_NO_PAD.encode(key.thumbprint())
}

/// Parse pin strings back to thumbprints, for
/// [`PinnedVerifierResolver`](super::PinnedVerifierResolver). Fails with
/// `CratestackError::Validation` on anything that is not a 32-byte
/// unpadded base64url value.
pub fn parse_pins<S: AsRef<str>>(pins: &[S]) -> Result<Vec<[u8; 32]>, CratestackError> {
    pins.iter()
        .map(|pin| {
            URL_SAFE_NO_PAD
                .decode(pin.as_ref())
                .ok()
                .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
                .ok_or_else(|| CratestackError::Validation("invalid key pin".to_owned()))
        })
        .collect()
}
