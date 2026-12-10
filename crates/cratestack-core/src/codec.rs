//! Pluggable codec + envelope traits used by the transport layer.
//!
//! The two are deliberately separate seams (ADR 0001, ADR 0006 §1): a
//! [`CratestackCodec`] turns typed values into payload bytes and needs no
//! key, no request context and no `async`; a [`CratestackEnvelope`] wraps
//! those bytes and needs all three. Processing order is
//! `HTTP body → envelope.open → codec.decode` inbound and
//! `codec.encode → envelope.seal → HTTP body` outbound.

mod binding;
mod bound_headers;
mod contract_selector;
mod envelope;
mod no_envelope;
mod path_params;
mod payload_type;
mod request_nonce;
mod response_binding;
mod resume;
mod stream;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::error::CratestackError;

/// The one message every failed envelope verification carries (ADR 0006
/// §10): the peer must never learn which check failed. A malformed body, an
/// unknown `kid`, a disallowed algorithm, a bad signature, a stale `iat` and
/// a replayed `cti` all produce `CratestackError::Unauthorized` with this
/// text, byte for byte.
///
/// Moved here from `cratestack-cose` (which re-exports it) so the axum
/// envelope layer can answer with it without depending on a COSE crate.
pub const UNAUTHENTICATED: &str = "request could not be authenticated";

pub use binding::Binding;
pub use bound_headers::BoundHeaders;
pub use contract_selector::{
    CONTRACT_HEADER, CONTRACT_HEADER_VALUE_LEN, CONTRACT_SELECTOR_LEN, CONTRACT_UNSUPPORTED_CODE,
    CONTRACT_UNSUPPORTED_REST_CODE, ContractSelector,
};
pub use envelope::{BodyShape, CratestackEnvelope};
pub use no_envelope::NoEnvelope;
pub use path_params::PathParams;
pub use payload_type::{
    DEFAULT_PAYLOAD_MEDIA_TYPE, MAX_PAYLOAD_ACCEPT_ENTRIES, MAX_PAYLOAD_TYPE_LEN,
    PAYLOAD_ACCEPT_HEADER, PAYLOAD_TYPE_HEADER, PAYLOAD_TYPE_NOT_ACCEPTABLE_CODE,
    PAYLOAD_TYPE_NOT_ACCEPTABLE_REST_CODE, PAYLOAD_TYPE_UNSUPPORTED_CODE,
    PAYLOAD_TYPE_UNSUPPORTED_REST_CODE, is_sealable_payload_type, parse_payload_accept,
    parse_payload_type, payload_accept_header_value,
};
pub use request_nonce::{
    NONCE_HEADER, NONCE_HEADER_VALUE_LEN, REQUEST_NONCE_LEN, RequestNonce, request_digest,
    request_digest_unsigned,
};
pub use response_binding::{RequestDigest, RequestKind, ResponseBinding};
pub use resume::{ResumeCursors, ResumeFrom, ResumePoint};
pub use stream::{
    COSE_SEQ_MEDIA_TYPE, OpenedFrame, SealedItem, StreamCadence, StreamEnd, StreamOpener,
    StreamSealer,
};

pub trait CratestackCodec: Clone + Send + Sync + 'static {
    const CONTENT_TYPE: &'static str;

    fn encode<T: Serialize + ?Sized>(&self, value: &T) -> Result<Vec<u8>, CratestackError>;

    /// Append the encoding of `value` to `out`, leaving what `out` already
    /// holds untouched. On success `out[old_len..]` is byte for byte what
    /// [`encode`](Self::encode) returns.
    ///
    /// This is the hook that lets a signing envelope encode **straight into
    /// its output buffer** (ADR 0006 §1, "the sealer encodes straight into
    /// the COSE buffer"; maintainer decision on cratestack#1005) instead of
    /// encoding into a `Vec` of its own and copying it in. See
    /// [`CratestackEnvelope::seal_value`].
    ///
    /// Provided, so adding it broke no codec: the default encodes and then
    /// copies once, which is correct but is exactly the copy the hook exists
    /// to avoid. A codec whose serializer can write into a `Vec` should
    /// override it (`CborCodec` and `JsonCodec` do). On error an override
    /// should leave `out` at its old length; the default always does.
    fn encode_into<T: Serialize + ?Sized>(
        &self,
        value: &T,
        out: &mut Vec<u8>,
    ) -> Result<(), CratestackError> {
        out.extend_from_slice(&self.encode(value)?);
        Ok(())
    }

    fn decode<T: for<'de> Deserialize<'de>>(&self, bytes: &[u8]) -> Result<T, CratestackError>;
}
