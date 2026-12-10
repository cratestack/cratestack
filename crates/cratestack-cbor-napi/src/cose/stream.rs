//! Verifying a signed stream (chain mode, ADR 0006 §6) chunk by chunk. The
//! JS side frames the body into top-level cbor-seq items (its boundary
//! scanner) and hands each one over; every hash, checkpoint signature and
//! binding check is `cratestack-cose`'s `ChainVerifier`.

use cratestack_cose::{ChainEnd, ChainFrame, ChainVerifier, Checkpoint};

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
    /// forge it), and the answer must name `application/cbor-seq`.
    pub(crate) fn open_stream(
        &self,
        binding: &BindingSpec,
        sealed_request: &[u8],
        status: u16,
        response_payload_type: Option<&str>,
    ) -> Result<Opener, Fail> {
        let call = binding.to_call(&self.audience)?;
        if response_payload_type != Some(CBOR_SEQ) {
            return Err(Fail::rejected());
        }
        let bind = call.chain_response(sealed_request, status).into_owned();
        let verifier = self
            .inner
            .chain_verifier(bind)?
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

    /// Items hashed so far, authenticated or not.
    pub(crate) fn items(&self) -> u64 {
        self.verifier.as_ref().map_or(0, ChainVerifier::items)
    }
}

fn spent() -> Fail {
    Fail::misuse("the stream was refused or has ended")
}
