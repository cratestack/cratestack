//! A signer that fails mid-stream (cratestack#1008): there is no honest
//! terminal checkpoint to write, so the body just ends, and nothing unsigned
//! follows what was signed.

use bytes::Bytes;
use cratestack_core::{
    Binding, CratestackError, SealedItem, StreamCadence, StreamEnd, StreamSealer,
};
use cratestack_cose::CoseEnvelope;

use super::chain_support::*;
use super::chain_verify::*;
use super::support::*;
use crate::envelope_layer::{
    EnvelopeLayer, EnvelopeMode, OpenedRequest, SealContext, Sealed, ServerEnvelope, async_trait,
};

/// Signs the first item and then fails: there is no honest terminal
/// checkpoint to write, so the body just ends.
struct FailsAfterOne(CoseEnvelope);

struct Failing(Box<dyn StreamSealer>, usize);

#[async_trait]
impl StreamSealer for Failing {
    async fn seal_item(&mut self, item: Bytes) -> Result<SealedItem, CratestackError> {
        self.1 += 1;
        if self.1 > 1 {
            return Err(CratestackError::Internal("the signer is down".to_owned()));
        }
        self.0.seal_item(item).await
    }
    async fn checkpoint_now(&mut self) -> Result<Option<Bytes>, CratestackError> {
        self.0.checkpoint_now().await
    }
    async fn finish(self: Box<Self>, end: StreamEnd) -> Result<Bytes, CratestackError> {
        self.0.finish(end).await
    }
}

#[async_trait]
impl ServerEnvelope for FailsAfterOne {
    fn media_type(&self) -> &'static str {
        self.0.media_type()
    }
    async fn open_request(
        &self,
        body: Bytes,
        bind: &Binding<'_>,
    ) -> Result<OpenedRequest, CratestackError> {
        ServerEnvelope::open_request(&self.0, body, bind).await
    }
    async fn seal_response(
        &self,
        payload: &[u8],
        bind: &Binding<'_>,
        context: &SealContext,
    ) -> Result<Sealed, CratestackError> {
        ServerEnvelope::seal_response(&self.0, payload, bind, context).await
    }
    fn stream_sealer(
        &self,
        bind: &Binding<'_>,
        cadence: StreamCadence,
        context: &SealContext,
    ) -> Result<Option<Box<dyn StreamSealer>>, CratestackError> {
        let inner = self
            .0
            .stream_sealer(bind, cadence, context)?
            .expect("Sign1");
        Ok(Some(Box::new(Failing(inner, 0))))
    }
}

#[tokio::test]
async fn when_signing_fails_the_stream_ends_with_no_terminal_checkpoint() {
    let surface = Surface::Rest;
    let layer = EnvelopeLayer::builder(FailsAfterOne(server_envelope()), AUDIENCE, CONTRACTS)
        .policy(EnvelopeMode::Required)
        .rest("", &super::fixtures::REST_ROUTES)
        .build()
        .expect("layer");
    let router = surface.router(layer, numbers(3));
    let (request, digest) = surface.request(COSE_SEQ).await;
    let answer = send(&router, request).await;
    assert_eq!(
        answer.body.as_ref(),
        &[1],
        "the one item sealed, and nothing unsigned after it"
    );
    let verdict = verify(
        &answer.body,
        &surface.call(),
        digest,
        answer.status,
        &client_envelope(),
    )
    .await;
    assert_eq!(verdict.unwrap_err(), Fail::Incomplete);
}
