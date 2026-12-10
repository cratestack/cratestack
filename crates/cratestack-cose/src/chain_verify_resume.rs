//! The resuming half of the chain verifier (ADR 0006 §6, cratestack#1019).

use cratestack_core::{Binding, CratestackError};

use crate::chain_types::ResumeCheckpoint;
use crate::chain_verify::ChainVerifier;
use crate::envelope::CoseEnvelope;

impl CoseEnvelope {
    /// [`chain_verifier`](Self::chain_verifier) for the answer to a request
    /// that sent `from` in `Cratestack-Resume` (cratestack#1019): the chain
    /// continues the one `from` was verified in, so the hash and the count
    /// start there, and `bind` names the *resumed* request.
    pub fn resumed_chain_verifier(
        &self,
        bind: Binding<'static>,
        from: &ResumeCheckpoint,
    ) -> Result<Option<ChainVerifier>, CratestackError> {
        let Some(mut verifier) = self.chain_verifier(bind)? else {
            return Ok(None);
        };
        verifier.hash = from.hash;
        verifier.items = from.seq;
        verifier.last = from.seq;
        verifier.resumable = Some(from.clone());
        Ok(Some(verifier))
    }
}
