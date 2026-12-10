//! [`CompositeEnvelope`]: Sign1 devices and Mac0 services on one router
//! (cratestack#1078, ADR 0006 §3). Feature `cose`.
//!
//! A `CoseEnvelope` has one mode. The composite holds two, and sends each
//! request to exactly one of them by the leading CBOR tag of its body
//! (18 is COSE_Sign1, 17 is COSE_Mac0). It then seals the response in the
//! form the request came in, which it remembers in the [`SealContext`].
//!
//! # Security rules
//!
//! - **One request, one verifier.** The tag picks the inner envelope and
//!   nothing else does: not the `Content-Type` `cose-type` parameter, not
//!   `Accept`, not the key id. A Mac0 message never reaches the Sign1
//!   envelope's resolver, and a Sign1 message never reaches the Mac0 keys.
//! - **No fallback.** If the chosen envelope refuses, the request is
//!   refused; the other one is never tried. (Each inner envelope also
//!   refuses the other tag on its own, and a signature algorithm in a
//!   Mac0 message, or the reverse.)
//! - **Anything but tag 17 or 18 is the coarse `401`**, without a key
//!   lookup: no tag, a non-minimal tag encoding, an empty body.
//! - **The response form is the request's form.** A Mac0 request is never
//!   answered with a Sign1 message, which a Mac0 caller cannot be asked to
//!   verify with a public key it never had, or the reverse. A response to
//!   a request with no recorded form (an unsigned request answered under
//!   `Optional`) is sealed only if [`unsigned_reply`](CompositeEnvelope::unsigned_reply)
//!   chose a mode; otherwise it is a local `500`, not a guess.

use async_trait::async_trait;
use bytes::Bytes;
use cratestack_core::{Binding, CratestackError};
use cratestack_cose::{CoseAlg, CoseEnvelope, CoseMode, CoseRole};

use crate::envelope_layer::opened::{OpenedRequest, SealContext, Sealed};
use crate::envelope_layer::sealed_chunks::SealedChunks;
use crate::envelope_layer::server_envelope::ServerEnvelope;

/// The form a request arrived in, carried in the [`SealContext`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Form(CoseMode);

/// Two server-role `CoseEnvelope`s, one per message type.
pub struct CompositeEnvelope {
    sign1: CoseEnvelope,
    mac0: CoseEnvelope,
    unsigned_reply: Option<CoseMode>,
}

impl CompositeEnvelope {
    /// `sign1` must be a server-role envelope in [`CoseMode::Sign1`] and
    /// `mac0` one in [`CoseMode::Mac0`]; anything else is a
    /// `Validation` error, so a swapped pair fails at startup, not on the
    /// first request.
    pub fn new(sign1: CoseEnvelope, mac0: CoseEnvelope) -> Result<Self, CratestackError> {
        for (envelope, mode) in [(&sign1, CoseMode::Sign1), (&mac0, CoseMode::Mac0)] {
            if envelope.mode() != mode || envelope.role() != CoseRole::Server {
                return Err(CratestackError::Validation(format!(
                    "the composite envelope needs a server-role {mode:?} envelope in its {mode:?} slot"
                )));
            }
        }
        Ok(Self {
            sign1,
            mac0,
            unsigned_reply: None,
        })
    }

    /// Seal a response to an *unsigned* request (`Optional` with a
    /// `Cratestack-Nonce`) in `mode`. Without this such a response is
    /// refused with a local `500`: the composite has no request form to
    /// follow and does not pick one.
    pub fn unsigned_reply(self, mode: CoseMode) -> Self {
        Self {
            unsigned_reply: Some(mode),
            ..self
        }
    }

    fn inner(&self, mode: CoseMode) -> &CoseEnvelope {
        match mode {
            CoseMode::Sign1 => &self.sign1,
            CoseMode::Mac0 => &self.mac0,
        }
    }

    /// The mode a response is sealed in: the request's, or the configured
    /// one for an unsigned request. Never a default.
    fn reply_mode(&self, context: &SealContext) -> Result<CoseMode, CratestackError> {
        match context.get::<Form>() {
            Some(Form(mode)) => Ok(*mode),
            None if context.is_empty() => self.unsigned_reply.ok_or_else(|| {
                CratestackError::Internal(
                    "the composite envelope has no request form to seal this response in".into(),
                )
            }),
            None => Err(CratestackError::Internal(
                "the composite envelope was handed a foreign seal context".into(),
            )),
        }
    }
}

/// The message type named by the body's leading tag: one byte, `0xd1` (17)
/// or `0xd2` (18), exactly as the inner parsers require it. Nothing else
/// selects an envelope.
fn form_of(body: &[u8]) -> Result<CoseMode, CratestackError> {
    match body.first() {
        Some(0xd1) => Ok(CoseMode::Mac0),
        Some(0xd2) => Ok(CoseMode::Sign1),
        _ => Err(CratestackError::Unauthorized(String::new())),
    }
}

/// Remember the form, after checking the verified algorithm agrees with it
/// (the inner envelope already guarantees it; this keeps a future change
/// there from silently crossing the modes).
fn stamp(opened: OpenedRequest, mode: CoseMode) -> Result<OpenedRequest, CratestackError> {
    match CoseAlg::from_id(opened.signer().alg()) {
        Some(alg) if alg.mode() == mode => {
            Ok(opened.with_seal_context(SealContext::new(Form(mode))))
        }
        _ => Err(CratestackError::Internal(
            "the composite envelope's inner envelope verified under the wrong message type".into(),
        )),
    }
}

#[async_trait]
impl ServerEnvelope for CompositeEnvelope {
    /// The base type, which the layer recognises on any request; each
    /// response carries its own `cose-type`.
    fn media_type(&self) -> &'static str {
        "application/cose"
    }

    async fn open_request(
        &self,
        body: Bytes,
        bind: &Binding<'_>,
    ) -> Result<OpenedRequest, CratestackError> {
        let mode = form_of(&body)?;
        let opened = ServerEnvelope::open_request(self.inner(mode), body, bind).await?;
        stamp(opened, mode)
    }

    async fn open_request_any(
        &self,
        body: Bytes,
        binds: &[Binding<'_>],
    ) -> Result<(OpenedRequest, usize), CratestackError> {
        let mode = form_of(&body)?;
        let (opened, index) =
            ServerEnvelope::open_request_any(self.inner(mode), body, binds).await?;
        Ok((stamp(opened, mode)?, index))
    }

    async fn seal_response(
        &self,
        payload: &[u8],
        bind: &Binding<'_>,
        context: &SealContext,
    ) -> Result<Sealed, CratestackError> {
        let mode = self.reply_mode(context)?;
        ServerEnvelope::seal_response(self.inner(mode), payload, bind, context).await
    }

    async fn seal_response_shared(
        &self,
        payload: Bytes,
        bind: &Binding<'_>,
        context: &SealContext,
    ) -> Result<SealedChunks, CratestackError> {
        let mode = self.reply_mode(context)?;
        ServerEnvelope::seal_response_shared(self.inner(mode), payload, bind, context).await
    }
}
