//! Fetch the server's published COSE keys and pin them (ADR 0006 §8,
//! cratestack#1012).
//!
//! At enrolment the server returns the thumbprints of the keys it signs
//! responses with (`EnrollResponse::server_key_thumbprints`, wire name
//! `serverKeys`). The client keeps those pins and fetches the key set from
//! [`COSE_KEYS_WELL_KNOWN_PATH`]. The key set is only a transport for the
//! key bytes: a key is trusted because its thumbprint was pinned, never
//! because it was served. The [`PinnedVerifierResolver`] returned here goes
//! into `CoseEnvelope::client(..)`, so a response signed by any other key,
//! published or not, fails verification as [`EnvelopeError::Unverified`].
//!
//! [`EnvelopeError::Unverified`]: crate::EnvelopeError::Unverified

use cratestack_cose::keyset::{
    COSE_KEY_SET_MEDIA_TYPE, COSE_KEYS_WELL_KNOWN_PATH, PinnedVerifierResolver, parse_pins,
};
use futures_util::StreamExt;
use http::header::{ACCEPT, CONTENT_TYPE};
use http::{HeaderValue, Method};
use url::Url;

use crate::error::ClientError;
use crate::transport::{HttpTransport, TransportRequest};

/// The most bytes of key set the client reads (a set holds at most 32 keys
/// of under 100 bytes each).
pub const MAX_KEY_SET_BYTES: usize = 16 * 1024;

/// Pin `keyset` (the bytes served at the well-known path) to `pins` (the
/// enrolment response's `server_key_thumbprints`).
///
/// Refused with [`ClientError::BadInput`] when `pins` is empty (the server
/// pinned nothing, so there is nothing to trust), and with
/// [`ClientError::Codec`] when a pin is malformed, the key set is not a
/// valid COSE_KeySet, or none of its keys is pinned.
pub fn pin_server_keys<S: AsRef<str>>(
    keyset: &[u8],
    pins: &[S],
) -> Result<PinnedVerifierResolver, ClientError> {
    if pins.is_empty() {
        return Err(no_pins());
    }
    let pins = parse_pins(pins)?;
    Ok(PinnedVerifierResolver::from_keyset(keyset, &pins)?)
}

/// Fetch the key set from `base_url` over `transport` and pin it to `pins`.
///
/// `base_url` is the service's origin (and mount prefix, if any). The
/// answer must be a `200` of `application/cose-key-set` of at most
/// [`MAX_KEY_SET_BYTES`]; anything else is [`ClientError::InvalidResponse`]
/// and nothing is pinned. Follows no redirect (the transport contract).
pub async fn fetch_pinned_server_keys<S: AsRef<str>>(
    transport: &dyn HttpTransport,
    base_url: &Url,
    pins: &[S],
) -> Result<PinnedVerifierResolver, ClientError> {
    // Refuse bad pins before any network use.
    if pins.is_empty() {
        return Err(no_pins());
    }
    parse_pins(pins)?;
    let mut base = base_url.clone();
    if !base.path().ends_with('/') {
        base.set_path(&format!("{}/", base.path()));
    }
    let url = base
        .join(COSE_KEYS_WELL_KNOWN_PATH.trim_start_matches('/'))
        .map_err(|error| ClientError::BadInput(format!("invalid base url: {error}")))?;
    let mut request = TransportRequest::new(Method::GET, url);
    request
        .headers
        .insert(ACCEPT, HeaderValue::from_static(COSE_KEY_SET_MEDIA_TYPE));
    let response = transport
        .send(request)
        .await
        .map_err(ClientError::HttpTransport)?;
    if !response.status.is_success() {
        return Err(ClientError::InvalidResponse(format!(
            "the key set request answered {}",
            response.status
        )));
    }
    let media_type = response
        .headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or("").trim());
    if media_type != Some(COSE_KEY_SET_MEDIA_TYPE) {
        return Err(ClientError::InvalidResponse(
            "the key set is not application/cose-key-set".to_owned(),
        ));
    }
    let mut body = response.body;
    let mut bytes = Vec::new();
    while let Some(chunk) = body.next().await {
        bytes.extend_from_slice(&chunk.map_err(ClientError::HttpTransport)?);
        if bytes.len() > MAX_KEY_SET_BYTES {
            return Err(ClientError::InvalidResponse(format!(
                "the key set exceeds {MAX_KEY_SET_BYTES} bytes"
            )));
        }
    }
    pin_server_keys(&bytes, pins)
}

fn no_pins() -> ClientError {
    ClientError::BadInput("the enrolment response pinned no server keys".to_owned())
}
