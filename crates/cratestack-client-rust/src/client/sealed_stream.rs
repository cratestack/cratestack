//! A signed subscription open (ADR 0006, cratestack#1378): the open is
//! sealed like any call, and the stream that answers carries plain frames,
//! labelled `Cratestack-Frames: unsigned`.
//!
//! Only a subscription the schema marks `@frames(unsigned)` is opened this
//! way. The request is `POST` with the input as its CBOR body on RPC (a
//! `GET` cannot carry a body through `fetch`, cratestack#1407) and `GET`
//! with the canonical query on REST. `Accept` names the stream type and
//! `application/cose`: a stream if the server accepts the open, a sealed
//! refusal if it does not.
//!
//! **The unsigned frames are hints.** A response is accepted as the stream
//! only when it is a 2xx that carries the marker exactly once, with the
//! value `unsigned`, in the stream type that was asked for
//! ([`check_unsigned_stream`]); a plain `200` a proxy forged, or one that
//! lost the marker on the way, is refused with
//! [`EnvelopeError::UnsignedFramesRefused`]. Every refusal the server
//! sends is sealed, and is opened here. Every open seals anew, with a fresh
//! nonce, so a resubscribe is never a replay.

use cratestack_core::FRAMES_HEADER;
use reqwest::header::{CONTENT_TYPE, HeaderMap};

use crate::client::core::CratestackClient;
use crate::codec::HttpClientCodec;
use crate::envelope_error::EnvelopeError;
use crate::error::ClientError;
use crate::subscription::SubscriptionTarget;

/// The value the marker must have.
const UNSIGNED: &str = "unsigned";

/// Whether a 2xx answer that is not a COSE message is the stream this open
/// asked for: `Cratestack-Frames` appears exactly once with the value
/// `unsigned`, and the `Content-Type` is `stream_type` (parameters and case
/// aside). Anything else is [`EnvelopeError::UnsignedFramesRefused`]: an
/// unmarked body is never read as frames.
pub(crate) fn check_unsigned_stream(
    headers: &HeaderMap,
    stream_type: &str,
) -> Result<(), EnvelopeError> {
    let mut markers = headers.get_all(FRAMES_HEADER).iter();
    let marked = matches!(
        (markers.next(), markers.next()),
        (Some(value), None) if value.as_bytes() == UNSIGNED.as_bytes()
    );
    let mut types = headers.get_all(CONTENT_TYPE).iter();
    let typed = matches!(
        (types.next(), types.next()),
        (Some(value), None) if value.to_str().is_ok_and(|value| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case(stream_type)
        })
    );
    match marked && typed {
        true => Ok(()),
        false => Err(EnvelopeError::UnsignedFramesRefused),
    }
}

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// Seal the open of `target` and send it; the response is the unsigned
    /// stream, `stream_type`, once it has passed [`check_unsigned_stream`].
    /// The caller has checked that `target` is marked.
    pub(crate) async fn open_sealed_stream(
        &self,
        target: &SubscriptionTarget,
        stream_type: &'static str,
    ) -> Result<crate::client::http::HttpResponse, ClientError> {
        let envelope = self
            .sealing
            .envelope
            .as_ref()
            .ok_or(EnvelopeError::StreamsUnsupported)?;
        let accept = format!("{stream_type}, {}", envelope.media_type());
        let sent = self.send_open(target, stream_type, &accept).await?;
        let settled = self.settle_open(sent).await?;
        check_unsigned_stream(&settled.headers, stream_type)?;
        Ok(settled.response)
    }
}

#[cfg(test)]
mod tests;
