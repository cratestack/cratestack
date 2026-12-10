//! A signed subscription read as a chain (ADR 0006 §6, cratestack#1020): the
//! open is sealed like any other (`sealed_open.rs`) and asks for
//! `application/vnd.cratestack.cose-seq+cbor-seq`; the frames that answer are
//! bare cbor-seq items and signed checkpoints, verified as they arrive by a
//! [`ChainVerifier`](cratestack_cose::ChainVerifier) and consumed per the
//! client's [`StreamConsumption`](crate::StreamConsumption).
//!
//! Only a Sign1 envelope can: a Mac0 holder could forge the chain, so a Mac0
//! client refuses locally with [`EnvelopeError::StreamsUnsupported`], before
//! anything is sent. A 2xx that is not a signed stream (the plain
//! `application/cbor-seq` a proxy stripped the signing from, or a stream that
//! carries `Cratestack-Frames: unsigned`) is [`EnvelopeError::Unsigned`],
//! never read as frames.

use cratestack_core::COSE_SEQ_MEDIA_TYPE;

use super::sealed_chain::names_chain;
use crate::client::core::CratestackClient;
use crate::codec::CBOR_SEQUENCE_CONTENT_TYPE;
use crate::codec::HttpClientCodec;
use crate::envelope_error::EnvelopeError;
use crate::error::ClientError;
use crate::streaming_chain::ChainStream;

impl<C> CratestackClient<C>
where
    C: HttpClientCodec,
{
    /// Whether this client can read a signed subscription as a chain: a
    /// Sign1 envelope and the CBOR codec (a chain covers cbor-seq items).
    pub(crate) fn can_chain_subscription(&self) -> bool {
        self.sealing.envelope.as_ref().is_some_and(|envelope| {
            envelope.mode() == cratestack_cose::CoseMode::Sign1
                && C::CONTENT_TYPE == "application/cbor"
        })
    }

    /// Seal the open of `target`, ask for a chain, and hand back the
    /// response with the verifier of its body.
    pub(crate) async fn open_chain_subscription(
        &self,
        target: &crate::subscription::SubscriptionTarget,
    ) -> Result<(crate::client::http::HttpResponse, ChainStream), ClientError> {
        let envelope = self
            .sealing
            .envelope
            .as_ref()
            .filter(|_| self.can_chain_subscription())
            .ok_or(EnvelopeError::StreamsUnsupported)?;
        let accept = format!("{COSE_SEQ_MEDIA_TYPE}, {}", envelope.media_type());
        let sent = self
            .send_open(target, CBOR_SEQUENCE_CONTENT_TYPE, &accept)
            .await?;
        let settled = self.settle_open(sent).await?;
        if !names_chain(&settled.headers) {
            return Err(EnvelopeError::Unsigned {
                status: settled.status.as_u16(),
            }
            .into());
        }
        let verifier =
            settled
                .pending
                .chain_verifier(settled.status.as_u16(), &settled.headers, None)?;
        let chain = ChainStream {
            verifier,
            consumption: self.sealing.consumption,
            tracker: None,
        };
        Ok((settled.response, chain))
    }
}
