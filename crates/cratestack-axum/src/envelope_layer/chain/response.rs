//! The response side of chain mode (ADR 0006 §6, cratestack#1008): a signed
//! request that asked for `application/vnd.cratestack.cose-seq+cbor-seq` and
//! whose handler answered a cbor-seq gets that stream chain-signed, not
//! buffered and not refused.

use axum::body::Body;
use axum::response::Response;
use cratestack_core::{
    COSE_SEQ_MEDIA_TYPE, CratestackError, PAYLOAD_TYPE_HEADER, ResponseBinding, ResumeCursors,
};
use http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use http::{HeaderValue, StatusCode};

use super::body::chain_body;
use super::resume::Feed;
use crate::envelope_layer::media;
use crate::envelope_layer::seal::Sealer;
use crate::transport::{CBOR_SEQUENCE_CONTENT_TYPE, SubscriptionStreamMarker};

/// What the chain-mode attempt made of a response.
pub(in crate::envelope_layer) enum Chained {
    /// The response, now a chain-signed stream (or a sealed `500`).
    Sent(Response),
    /// Not a stream to chain: the ordinary sealing rules apply to it.
    Passed(Response),
}

impl Sealer {
    /// Chain-sign `response` when it is a successful cbor-seq and the
    /// envelope can sign a chain. The chain's payload type is
    /// `application/cbor-seq`, the type of what it covers: the items. Status
    /// and headers other than the type are the handler's own.
    pub(in crate::envelope_layer) async fn chain(&self, response: Response) -> Chained {
        let streams = response.status().is_success()
            && media::response_media_type(response.headers()).is_some_and(|media_type| {
                media_type.eq_ignore_ascii_case(CBOR_SEQUENCE_CONTENT_TYPE)
            });
        if !streams {
            return Chained::Passed(response);
        }
        let params = self.inputs.params();
        let bind = self.inputs.response_binding(
            &params,
            ResponseBinding {
                request: self.request,
                status: response.status().as_u16(),
            },
            CBOR_SEQUENCE_CONTENT_TYPE,
        );
        let config = &self.inputs.config;
        let from = self.resume.as_ref().and_then(|resume| resume.from.as_ref());
        let sealer = match from {
            Some(from) => config
                .envelope
                .resumed_stream_sealer(&bind, config.stream_cadence, from),
            None => config
                .envelope
                .stream_sealer(&bind, config.stream_cadence, &self.context),
        };
        let sealer = match sealer {
            Ok(Some(sealer)) => sealer,
            // A resumed stream the envelope cannot continue is not an
            // unresumed one: answering it would restart the stream.
            Ok(None) if from.is_none() => return Chained::Passed(response),
            Ok(None) => {
                let error = CratestackError::Internal("cannot continue a resumed stream".into());
                return Chained::Sent(
                    self.seal_error(StatusCode::INTERNAL_SERVER_ERROR, error)
                        .await,
                );
            }
            Err(error) => {
                return Chained::Sent(
                    self.seal_error(StatusCode::INTERNAL_SERVER_ERROR, error)
                        .await,
                );
            }
        };
        let feed = Feed::new(
            self.resume.as_ref(),
            response.extensions().get::<ResumeCursors>().cloned(),
        );
        // A subscription's first frame is `ready`, which the client's open
        // waits for: it is checkpointed at once, not after the interval.
        let eager = response
            .extensions()
            .get::<SubscriptionStreamMarker>()
            .is_some();
        let (mut parts, body) = response.into_parts();
        parts.headers.remove(CONTENT_LENGTH);
        parts
            .headers
            .insert(CONTENT_TYPE, HeaderValue::from_static(COSE_SEQ_MEDIA_TYPE));
        parts.headers.insert(
            PAYLOAD_TYPE_HEADER,
            HeaderValue::from_static(CBOR_SEQUENCE_CONTENT_TYPE),
        );
        let body = chain_body(body, sealer, config.stream_cadence.interval, feed, eager);
        Chained::Sent(Response::from_parts(parts, Body::new(body)))
    }
}
