//! Chain mode (ADR 0006 §6): the verifying half, the client's. It mirrors
//! [`ChainSealer`](crate::ChainSealer) and never trusts a frame it has not
//! hashed itself:
//!
//! - every data item is hashed exactly as received (`hᵢ = SHA-256(hᵢ₋₁ ‖
//!   itemᵢ)`, seeded with `h₀ = SHA-256(external_aad)`);
//! - a checkpoint is a `Tag(48901)` over a COSE_Sign1, opened under the
//!   response binding of the request, so a checkpoint spliced in from
//!   another response, another status or another key fails;
//! - its `seq` must equal the items counted so far and its hash the running
//!   one, so a tampered, dropped, reordered or injected item fails at the
//!   next checkpoint; `seq` of the non-terminal checkpoints strictly
//!   increases;
//! - the terminal checkpoint (the one carrying `end`) is mandatory: a body
//!   that stops without it is [`ChainError::Incomplete`], never a short
//!   success, and nothing may follow it;
//! - the unsigned `Tag(48900)` error sentinel is refused: a signed stream
//!   reports its failure in the terminal checkpoint, so a sentinel is a
//!   forgery.
//!
//! It frames nothing: the caller splits the body into items (a cbor-seq
//! scanner) and hands each one to [`ChainVerifier::frame`]. Only Sign1 can
//! verify a chain: a Mac0 holder could forge it
//! ([`CoseEnvelope::chain_verifier`] is `Ok(None)`).

use bytes::Bytes;
use cratestack_core::rpc::{StreamFrameKind, checkpoint_body};
use cratestack_core::{Binding, CratestackError};
use sha2::{Digest, Sha256};

use crate::alg::CoseMode;
use crate::cbor::read::Reader;
use crate::cbor::write::{MAJOR_ARRAY, MAJOR_BSTR, MAJOR_MAP};
use crate::envelope::{CoseEnvelope, CoseRole};
use crate::error::misuse;

pub use crate::chain_types::{ChainEnd, ChainError, ChainFrame, Checkpoint, ResumeCheckpoint};

/// Verifies one chain stream, incrementally. See the module doc.
#[derive(Debug)]
pub struct ChainVerifier {
    envelope: CoseEnvelope,
    bind: Binding<'static>,
    pub(crate) hash: [u8; 32],
    pub(crate) items: u64,
    pub(crate) last: u64,
    ended: bool,
    /// The latest verified checkpoint that carried a `resume` token.
    pub(crate) resumable: Option<ResumeCheckpoint>,
}

impl CoseEnvelope {
    /// A verifier for one signed stream answering the request `bind` names
    /// (a response binding, with the payload type of the items).
    /// `Ok(None)` for a Mac0 envelope. A server-role envelope or a request
    /// binding is misuse (`CratestackError::Internal`).
    pub fn chain_verifier(
        &self,
        bind: Binding<'static>,
    ) -> Result<Option<ChainVerifier>, CratestackError> {
        if self.mode() != CoseMode::Sign1 {
            return Ok(None);
        }
        if self.role() != CoseRole::Client || bind.response.is_none() {
            return Err(misuse(
                "a chain is verified by a client, for a response binding",
            ));
        }
        let hash = Sha256::digest(crate::aad::external_aad(&bind)?).into();
        Ok(Some(ChainVerifier {
            envelope: self.clone(),
            bind,
            hash,
            items: 0,
            last: 0,
            ended: false,
            resumable: None,
        }))
    }
}

impl ChainVerifier {
    /// Feed one framed top-level item, exactly as received.
    pub async fn frame(&mut self, frame: &[u8]) -> Result<ChainFrame, ChainError> {
        if self.ended {
            return Err(ChainError::Trailing);
        }
        match StreamFrameKind::of(frame) {
            StreamFrameKind::Error => Err(ChainError::UnsignedError),
            StreamFrameKind::Item => {
                self.hash = Sha256::new()
                    .chain_update(self.hash)
                    .chain_update(frame)
                    .finalize()
                    .into();
                self.items += 1;
                Ok(ChainFrame::Item)
            }
            StreamFrameKind::Checkpoint => self.checkpoint(frame).await.map(ChainFrame::Checkpoint),
        }
    }

    async fn checkpoint(&mut self, frame: &[u8]) -> Result<Checkpoint, ChainError> {
        let signed = checkpoint_body(frame).ok_or(ChainError::Malformed)?;
        let opened = self
            .envelope
            .open_response(Bytes::copy_from_slice(signed), &self.bind)
            .await
            .map_err(|error| match error {
                CratestackError::Unauthorized(_) => ChainError::BadSignature,
                other => ChainError::Backend(other.to_string()),
            })?;
        let (seq, hash, end, resumable) = parse(&opened.payload)?;
        if seq != self.items || hash != self.hash {
            return Err(ChainError::Mismatch);
        }
        match end {
            None if seq <= self.last => Err(ChainError::Sequence),
            None => {
                self.last = seq;
                if resumable {
                    self.resumable = Some(ResumeCheckpoint {
                        frame: Bytes::copy_from_slice(frame),
                        seq,
                        hash,
                    });
                }
                Ok(Checkpoint::Covers(seq))
            }
            Some(end) => {
                self.ended = true;
                Ok(Checkpoint::Terminal { covered: seq, end })
            }
        }
    }

    /// The body ended. `Incomplete` unless the terminal checkpoint verified.
    pub fn finish(self) -> Result<(), ChainError> {
        match self.ended {
            true => Ok(()),
            false => Err(ChainError::Incomplete),
        }
    }

    /// Items hashed so far, authenticated or not.
    pub fn items(&self) -> u64 {
        self.items
    }

    /// The latest verified checkpoint a server will take back in
    /// `Cratestack-Resume` (cratestack#1019), `None` until one verified.
    pub fn resume_checkpoint(&self) -> Option<&ResumeCheckpoint> {
        self.resumable.as_ref()
    }
}

/// `[seq, h_seq, ? end]`, the signed payload of a checkpoint. A third element
/// that is a byte string is a `resume` token (cratestack#1019): the server's
/// to read back, opaque to the client, so the checkpoint is an ordinary one.
fn parse(payload: &[u8]) -> Result<(u64, [u8; 32], Option<ChainEnd>, bool), ChainError> {
    let malformed = |_| ChainError::Malformed;
    let mut reader = Reader::new(payload);
    let len = reader.expect(MAJOR_ARRAY).map_err(malformed)?;
    let seq = reader.uint().map_err(malformed)?;
    let hash: [u8; 32] = reader
        .bstr()
        .map_err(malformed)?
        .try_into()
        .map_err(|_| ChainError::Malformed)?;
    // A `resume` token must be exactly one byte string: nothing may follow it.
    if len == 3
        && reader
            .rest()
            .first()
            .is_some_and(|head| head >> 5 == MAJOR_BSTR)
    {
        reader.bstr().map_err(malformed)?;
        return match reader.rest() {
            [] => Ok((seq, hash, None, true)),
            _ => Err(ChainError::Malformed),
        };
    }
    let end = match (len, reader.rest()) {
        (2, []) => None,
        (3, [0xf5]) => Some(ChainEnd::Complete),
        (3, [head, ..]) if head >> 5 == MAJOR_MAP => {
            Some(ChainEnd::Failed(Bytes::copy_from_slice(reader.rest())))
        }
        _ => return Err(ChainError::Malformed),
    };
    Ok((seq, hash, end, false))
}
