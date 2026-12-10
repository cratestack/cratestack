//! [`ServerEnvelope`] for `cratestack_cose::CoseEnvelope`, the default
//! (maintainer decision D7): the typed `open_request` / `seal_response`, so
//! no `CratestackContext` is needed. Feature `cose`.

use async_trait::async_trait;
use bytes::Bytes;
use cratestack_core::{
    Binding, CratestackError, ResumePoint, StreamCadence, StreamSealer, VerifiedSigner,
};
use cratestack_cose::{CoseEnvelope, Opened};

use crate::envelope_layer::opened::{OpenedRequest, SealContext, Sealed};
use crate::envelope_layer::sealed_chunks::SealedChunks;
use crate::envelope_layer::server_envelope::ServerEnvelope;

#[async_trait]
impl ServerEnvelope for CoseEnvelope {
    /// `application/cose; cose-type="cose-sign1"` or `"cose-mac0"`, by mode.
    fn media_type(&self) -> &'static str {
        self.mode().media_type()
    }

    /// The signer is the key that verified: its full RFC 9679 thumbprint
    /// (not the 8-byte `kid`, which can collide), a copy of its `kid` (so
    /// the signer does not keep the body alive) and its algorithm. The same
    /// fields the `CratestackEnvelope::open` path records. One framing, so
    /// no seal context.
    async fn open_request(
        &self,
        body: Bytes,
        bind: &Binding<'_>,
    ) -> Result<OpenedRequest, CratestackError> {
        let opened = CoseEnvelope::open_request(self, body, bind).await?;
        Ok(into_request(opened))
    }

    /// Parse and key resolution happen once; only the signature check runs
    /// per candidate binding.
    async fn open_request_any(
        &self,
        body: Bytes,
        binds: &[Binding<'_>],
    ) -> Result<(OpenedRequest, usize), CratestackError> {
        let (opened, index) = CoseEnvelope::open_request_any(self, body, binds).await?;
        Ok((into_request(opened), index))
    }

    /// One copy of the payload into the message (D1), sent as this
    /// envelope's mode's media type.
    async fn seal_response(
        &self,
        payload: &[u8],
        bind: &Binding<'_>,
        _context: &SealContext,
    ) -> Result<Sealed, CratestackError> {
        let body = CoseEnvelope::seal_response(self, payload, bind).await?;
        Ok(Sealed::new(body, self.mode().media_type()))
    }

    /// Zero copy: the COSE head and tail are built around the handler's own
    /// payload `Bytes`, which is sent as the middle chunk.
    async fn seal_response_shared(
        &self,
        payload: Bytes,
        bind: &Binding<'_>,
        _context: &SealContext,
    ) -> Result<SealedChunks, CratestackError> {
        let parts = CoseEnvelope::seal_response_parts(self, &payload, bind).await?;
        Ok(SealedChunks::new(
            parts.head().clone(),
            payload,
            parts.tail().clone(),
            self.mode().media_type(),
        ))
    }

    /// Chain mode (ADR 0006 §6): `Some` for a Sign1 envelope, `None` for
    /// Mac0, whose holder could forge the chain.
    fn stream_sealer(
        &self,
        bind: &Binding<'_>,
        cadence: StreamCadence,
        _context: &SealContext,
    ) -> Result<Option<Box<dyn StreamSealer>>, CratestackError> {
        Ok(self
            .chain_sealer(bind, cadence)?
            .map(|sealer| Box::new(sealer) as Box<dyn StreamSealer>))
    }

    fn resumed_stream_sealer(
        &self,
        bind: &Binding<'_>,
        cadence: StreamCadence,
        from: &ResumePoint,
    ) -> Result<Option<Box<dyn StreamSealer>>, CratestackError> {
        Ok(self
            .resumed_chain_sealer(bind, cadence, from)?
            .map(|sealer| Box::new(sealer) as Box<dyn StreamSealer>))
    }

    /// Checked with the server's own key only (`own_verify_key`).
    async fn open_resume(
        &self,
        bind: &Binding<'_>,
        checkpoint: &[u8],
    ) -> Result<Option<ResumePoint>, CratestackError> {
        CoseEnvelope::open_resume(self, bind, checkpoint).await
    }
}

fn into_request(opened: Opened) -> OpenedRequest {
    let signer = VerifiedSigner::new(
        Bytes::copy_from_slice(&opened.kid),
        opened.thumbprint,
        opened.alg.id(),
    );
    OpenedRequest::new(opened.payload, signer)
}
