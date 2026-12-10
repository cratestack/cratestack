//! Verifying a signed stream (chain mode, ADR 0006 §6) chunk by chunk. The
//! JS side frames the body into top-level cbor-seq items (its boundary
//! scanner) and hands each one over; every hash, checkpoint signature and
//! binding check is `cratestack-cose`'s `ChainVerifier`.

use bytes::Bytes;
use cratestack_cose::{ChainEnd, ChainFrame, ChainVerifier, Checkpoint, ResumeCheckpoint};

use super::drive::ready;
use super::envelope::Envelope;
use super::fail::Fail;
use super::spec::BindingSpec;

/// The type every chain covers; the answer's `Cratestack-Payload-Type` must
/// name it exactly.
const CBOR_SEQ: &str = "application/cbor-seq";

/// What one framed item was.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// A data item, hashed but not yet covered by a verified checkpoint.
    Item,
    /// A checkpoint verified: the first `covered` items are authentic.
    Covers(u64),
    /// The terminal checkpoint verified over `covered` items; `failed` is the
    /// signed error body (CBOR map) when the producer failed.
    End {
        covered: u64,
        failed: Option<Vec<u8>>,
    },
}

/// One signed stream, being verified.
pub(crate) struct Opener {
    verifier: Option<ChainVerifier>,
}

impl Envelope {
    /// A verifier for the stream answering `sealed_request` with `status`.
    /// Only a COSE_Sign1 envelope can verify a chain (a Mac0 holder could
    /// forge it), and the answer must name `application/cbor-seq`. `from` is
    /// the checkpoint the request resumed (`Cratestack-Resume`, cratestack#1019):
    /// the chain then continues there instead of starting at its first item.
    pub(crate) fn open_stream(
        &self,
        binding: &BindingSpec,
        sealed_request: &[u8],
        status: u16,
        response_payload_type: Option<&str>,
        from: Option<&ResumeCheckpoint>,
    ) -> Result<Opener, Fail> {
        let call = binding.to_call(&self.audience)?;
        if response_payload_type != Some(CBOR_SEQ) {
            return Err(Fail::rejected());
        }
        let bind = call.chain_response(sealed_request, status).into_owned();
        let verifier = match from {
            None => self.inner.chain_verifier(bind)?,
            Some(from) => self.inner.resumed_chain_verifier(bind, from)?,
        }
        .ok_or_else(|| Fail::misuse("a Mac0 envelope cannot verify a signed stream"))?;
        Ok(Opener {
            verifier: Some(verifier),
        })
    }
}

impl Opener {
    /// Feed one framed item, exactly as received. A refusal ends the stream:
    /// every later call is misuse.
    pub(crate) fn frame(&mut self, item: &[u8]) -> Result<Event, Fail> {
        let verifier = self.verifier.as_mut().ok_or_else(spent)?;
        match ready(verifier.frame(item)).ok_or_else(|| Fail::misuse("the verifier stalled"))? {
            Ok(ChainFrame::Item) => Ok(Event::Item),
            Ok(ChainFrame::Checkpoint(Checkpoint::Covers(covered))) => Ok(Event::Covers(covered)),
            Ok(ChainFrame::Checkpoint(Checkpoint::Terminal { covered, end })) => Ok(Event::End {
                covered,
                failed: match end {
                    ChainEnd::Complete => None,
                    ChainEnd::Failed(body) => Some(body.to_vec()),
                },
            }),
            Err(error) => {
                self.verifier = None;
                Err(match error {
                    cratestack_cose::ChainError::Backend(message) => Fail::misuse(message),
                    _ => Fail::rejected(),
                })
            }
        }
    }

    /// The body ended: `rejected` unless the terminal checkpoint verified.
    pub(crate) fn finish(&mut self) -> Result<(), Fail> {
        match self.verifier.take().ok_or_else(spent)?.finish() {
            Ok(()) => Ok(()),
            Err(_) => Err(Fail::rejected()),
        }
    }

    /// The latest checkpoint that verified and carried a resume token: what a
    /// later request may resume from. Set only by a verified checkpoint.
    pub(crate) fn resume_checkpoint(&self) -> Option<ResumeCheckpoint> {
        self.verifier.as_ref()?.resume_checkpoint().cloned()
    }

    /// Items hashed so far, authenticated or not.
    pub(crate) fn items(&self) -> u64 {
        self.verifier.as_ref().map_or(0, ChainVerifier::items)
    }
}

fn spent() -> Fail {
    Fail::misuse("the stream was refused or has ended")
}

/// A checkpoint a caller kept, as the verifier takes it back. Its `frame` is
/// not read here: the server refuses a checkpoint it did not sign for the call
/// (and the chain refuses a `seq` or `hash` that is not the checkpoint's).
pub(crate) fn checkpoint(frame: &[u8], seq: f64, hash: &[u8]) -> Result<ResumeCheckpoint, Fail> {
    let hash: [u8; 32] = hash
        .try_into()
        .map_err(|_| Fail::misuse("a resume checkpoint's `hash` must be 32 bytes"))?;
    // A JS number: whole, and no more than 2^53 - 1 (the largest it holds exactly).
    if !(seq.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(&seq)) {
        return Err(Fail::misuse(
            "a resume checkpoint's `seq` must be a non-negative integer",
        ));
    }
    let seq = seq as u64;
    if frame.is_empty() {
        return Err(Fail::misuse(
            "a resume checkpoint's `frame` must not be empty",
        ));
    }
    Ok(ResumeCheckpoint {
        frame: Bytes::copy_from_slice(frame),
        seq,
        hash,
    })
}
