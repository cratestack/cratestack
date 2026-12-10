//! Resuming a chain stream (ADR 0006 §6, cratestack#1019): a checkpoint of a
//! resumable stream carries `resume`, which the server accepts back
//! statelessly.
//!
//! ```text
//! resume = bstr .cbor [request_kind: uint, request_digest: bstr .size 32,
//!                      status: uint, opaque: bstr]
//! ```
//!
//! A checkpoint is signed under the AAD of the response it was part of, and
//! that AAD holds the digest of the request that stream answered. A resumed
//! request is a new request, with a new digest, so the server cannot rebuild
//! the old AAD from the new request alone. The first three elements are
//! those missing pieces: they sit inside the signed payload, so a wrong one
//! makes the signature fail, and every other element of the AAD (audience,
//! method, route, path parameters, query, contract, payload type, bound
//! headers) is **taken from the resumed request**, so a checkpoint resumes
//! only the same operation with the same parameters. `opaque` is the layer's
//! (the principal and the producer's cursor); this crate does not read it.
//!
//! - **Own key only.** The checkpoint is verified with the signer's own key
//!   ([`CoseSigner::own_verify_key`](crate::CoseSigner::own_verify_key)),
//!   never with the resolver of request keys: a client can sign with a key
//!   the resolver holds, and must not be able to mint a checkpoint.
//! - **Sign1 only**, like the chain itself.
//! - One uniform refusal (`Unauthorized`) for everything that is not a
//!   checkpoint this server signed for this request shape: a forgery, a
//!   checkpoint of another route, a terminal checkpoint, one without `resume`.
//!   The resumed chain **continues the hash**: `hₙ` is the checkpoint's
//!   `h_seq`, `seq` its `seq`, and its own checkpoints are signed under the
//!   resumed request's AAD.

use bytes::Bytes;
use cratestack_core::{
    Binding, CratestackError, RequestDigest, ResponseBinding, ResumePoint, StreamCadence,
};

use super::ChainSealer;
use super::claims::claims;
use crate::aad;
use crate::alg::CoseMode;
use crate::cbor::write::{self, MAJOR_ARRAY, MAJOR_UINT};
use crate::envelope::{CoseEnvelope, CoseRole};
use crate::error::{Reject, misuse};
use crate::tbs::Tbs;

/// What a stream's checkpoints say about the request they answer, and the
/// layer's latest `opaque`.
#[derive(Debug, Clone)]
pub(super) struct ResumeState {
    kind: u8,
    digest: [u8; 32],
    status: u16,
    opaque: Option<Bytes>,
}

impl ResumeState {
    pub(super) fn answering(bind: &Binding<'_>) -> Self {
        let response = bind.response;
        Self {
            kind: response.map_or(0, |r| r.request.kind.code()),
            digest: response.map_or([0; 32], |r| r.request.digest),
            status: response.map_or(0, |r| r.status),
            opaque: None,
        }
    }

    pub(super) fn note(&mut self, opaque: Bytes) {
        self.opaque = Some(opaque);
    }

    /// The `resume` bytes of the next checkpoint, if a cursor was given.
    pub(super) fn element(&self) -> Option<Vec<u8>> {
        let opaque = self.opaque.as_ref()?;
        let mut out = Vec::with_capacity(48 + opaque.len());
        write::head(&mut out, MAJOR_ARRAY, 4);
        write::head(&mut out, MAJOR_UINT, u64::from(self.kind));
        write::bstr(&mut out, &self.digest);
        write::head(&mut out, MAJOR_UINT, u64::from(self.status));
        write::bstr(&mut out, opaque);
        Some(out)
    }
}

impl CoseEnvelope {
    /// [`chain_sealer`](Self::chain_sealer) for a stream that continues the
    /// one `from` was verified from: the hash and the count start there.
    pub fn resumed_chain_sealer(
        &self,
        bind: &Binding<'_>,
        cadence: StreamCadence,
        from: &ResumePoint,
    ) -> Result<Option<ChainSealer>, CratestackError> {
        let Some(mut sealer) = self.chain_sealer(bind, cadence)? else {
            return Ok(None);
        };
        sealer.hash = from.hash;
        sealer.seq = from.seq;
        Ok(Some(sealer))
    }

    /// Verify `checkpoint` (the `#6.48901(..)` bytes of the
    /// `Cratestack-Resume` header, decoded) as a checkpoint this server
    /// signed for the operation `bind` (the resumed request's response
    /// binding) names, and read its position back. `Ok(None)`: this
    /// envelope cannot resume (Mac0, or a signer that does not know its
    /// verification key). `Unauthorized` for anything not accepted; see the
    /// module doc.
    pub async fn open_resume(
        &self,
        bind: &Binding<'_>,
        checkpoint: &[u8],
    ) -> Result<Option<ResumePoint>, CratestackError> {
        let inner = &self.inner;
        if inner.mode != CoseMode::Sign1 {
            return Ok(None);
        }
        if inner.role != CoseRole::Server || bind.response.is_none() {
            return Err(misuse(
                "a resume is read by a server, for a response binding",
            ));
        }
        let signer = inner.signer.as_ref();
        let Some(key) = signer
            .own_verify_key()
            .filter(|key| key.kid() == signer.kid() && key.supports(signer.alg()))
        else {
            return Ok(None);
        };
        let claimed = claims(inner.mode, checkpoint).map_err(Reject::into_error)?;
        let mut original = bind.clone();
        original.response = Some(ResponseBinding {
            request: RequestDigest {
                kind: claimed.kind,
                digest: claimed.digest,
            },
            status: claimed.status,
        });
        let external_aad = aad::external_aad(&original)?;
        let tbs = Tbs {
            mode: inner.mode,
            protected: claimed.protected,
            external_aad: &external_aad,
            payload: claimed.payload,
        };
        if claimed.alg != signer.alg() || !key.verify(claimed.alg, &tbs, claimed.signature) {
            return Err(Reject.into_error());
        }
        Ok(Some(ResumePoint {
            seq: claimed.seq,
            hash: claimed.hash,
            opaque: Bytes::copy_from_slice(claimed.opaque),
        }))
    }
}
