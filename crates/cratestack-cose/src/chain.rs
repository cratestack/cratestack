//! Chain mode (ADR 0006 §6): the server half. A signed stream's items stay
//! bare CBOR; the sealer keeps a running hash over them and emits a signed
//! checkpoint now and then, and a mandatory terminal one.
//!
//! ```text
//! h₀ = SHA-256(external_aad)       ; the response binding: this request, this status
//! hᵢ = SHA-256(hᵢ₋₁ ‖ itemᵢ_bytes) ; the item exactly as written
//! checkpoint = #6.48901(#6.18([protected, {}, payload, signature]))
//! payload    = bstr .cbor [seq, h_seq, ? resume / end]
//! resume     = bstr                 ; resumable streams, see `resume`
//! end        = true / RpcErrorBody  ; the terminal checkpoint only
//! ```
//!
//! - `seq` counts the items hashed so far, so checkpoints of one stream
//!   have strictly increasing `seq`, and the terminal one is the last.
//! - The checkpoint is signed under the same external AAD as the chain's
//!   seed, so a checkpoint of another request, or of another status, fails.
//! - Nothing is random: the payload is deterministic CBOR (definite
//!   lengths, shortest heads, `RpcErrorBody::to_deterministic_cbor`), the
//!   protected header is `kid` and `alg` only (the response's), and there is
//!   no nonce or counter to reuse: `seq` is a field of one owned sealer that
//!   [`finish`](StreamSealer::finish) consumes, so no two checkpoints of a
//!   stream share it.
//! - **Sign1 only.** A Mac0 envelope's holder could forge the chain, which is
//!   what a stream's signature is for; [`CoseEnvelope::chain_sealer`]
//!   refuses it.
//! - A checkpoint covers every item since the previous one: a tampered,
//!   dropped, reordered or injected item breaks `h` at the next checkpoint,
//!   and a body without its terminal checkpoint is `Incomplete` to the
//!   verifier (cratestack#1009).

#![cfg(not(target_arch = "wasm32"))]

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use cratestack_core::rpc::RPC_STREAM_CHECKPOINT_TAG;
use cratestack_core::{
    Binding, CratestackError, SealedItem, StreamCadence, StreamEnd, StreamSealer,
};
use sha2::{Digest, Sha256};

use crate::alg::CoseMode;
use crate::cbor::write::{self, EMPTY_MAP, MAJOR_ARRAY, MAJOR_TAG, MAJOR_UINT};
use crate::envelope::{CoseEnvelope, CoseRole, Inner};
use crate::error::misuse;
use crate::header;
use crate::seal_prepare::{Prepared, sign};

mod claims;
mod resume;
use resume::ResumeState;

/// `true`, the terminal checkpoint's `end` of a stream that finished.
const TRUE: u8 = 0xf5;

impl CoseEnvelope {
    /// A sealer for one signed stream answering the request `bind` names (a
    /// response binding). `Ok(None)` for a Mac0 envelope: it cannot sign a
    /// chain. A client-role envelope, a request binding or an empty audience
    /// is misuse (`CratestackError::Internal`).
    pub fn chain_sealer(
        &self,
        bind: &Binding<'_>,
        cadence: StreamCadence,
    ) -> Result<Option<ChainSealer>, CratestackError> {
        if self.inner.mode != CoseMode::Sign1 {
            return Ok(None);
        }
        if self.inner.role != CoseRole::Server || bind.response.is_none() {
            return Err(misuse(
                "a chain is sealed by a server, for a response binding",
            ));
        }
        let external_aad = crate::aad::external_aad(bind)?;
        let signer = self.inner.signer.as_ref();
        let alg = signer.alg();
        let hash = Sha256::digest(&external_aad).into();
        Ok(Some(ChainSealer {
            inner: self.inner.clone(),
            prepared: Prepared {
                alg,
                external_aad,
                protected: header::encode(alg, signer.kid(), None),
            },
            hash,
            seq: 0,
            pending_items: 0,
            pending_bytes: 0,
            cadence,
            resume: ResumeState::answering(bind),
        }))
    }
}

/// Seals one stream in chain mode. See the module doc.
pub struct ChainSealer {
    inner: Arc<Inner>,
    prepared: Prepared,
    hash: [u8; 32],
    /// Items hashed so far.
    seq: u64,
    /// Items and bytes hashed since the last checkpoint.
    pending_items: u32,
    pending_bytes: usize,
    cadence: StreamCadence,
    /// What a resumable stream's checkpoints carry (`resume`).
    resume: ResumeState,
}

impl ChainSealer {
    /// `#6.48901(COSE_Sign1)` over `[seq, h_seq, ? end]`, `end` being its
    /// own already-encoded CBOR. A non-terminal checkpoint of a resumable
    /// stream carries `resume` in its place, once the producer gave a cursor.
    async fn checkpoint(&mut self, end: Option<&[u8]>) -> Result<Bytes, CratestackError> {
        let resume = end.is_none().then(|| self.resume.element()).flatten();
        let mut payload = Vec::with_capacity(48 + end.map_or(0, <[u8]>::len));
        let third = end.is_some() || resume.is_some();
        write::head(&mut payload, MAJOR_ARRAY, 2 + u64::from(third));
        write::head(&mut payload, MAJOR_UINT, self.seq);
        write::bstr(&mut payload, &self.hash);
        if let Some(end) = end {
            payload.extend_from_slice(end);
        } else if let Some(resume) = &resume {
            write::bstr(&mut payload, resume);
        }
        let signature = sign(&self.inner, &self.prepared, &payload).await?;
        let protected = &self.prepared.protected;
        let mut out = Vec::with_capacity(32 + protected.len() + payload.len() + signature.len());
        write::head(&mut out, MAJOR_TAG, RPC_STREAM_CHECKPOINT_TAG);
        write::head(&mut out, MAJOR_TAG, self.inner.mode.tag());
        write::head(&mut out, MAJOR_ARRAY, 4);
        write::bstr(&mut out, protected);
        out.push(EMPTY_MAP);
        write::bstr(&mut out, &payload);
        write::bstr(&mut out, &signature);
        self.pending_items = 0;
        self.pending_bytes = 0;
        Ok(Bytes::from(out))
    }
}

#[async_trait]
impl StreamSealer for ChainSealer {
    fn note_resume(&mut self, opaque: Bytes) {
        self.resume.note(opaque);
    }

    async fn seal_item(&mut self, item: Bytes) -> Result<SealedItem, CratestackError> {
        let mut hasher = Sha256::new();
        hasher.update(self.hash);
        hasher.update(&item);
        self.hash = hasher.finalize().into();
        self.seq = self
            .seq
            .checked_add(1)
            .ok_or_else(|| misuse("a stream's item count overflowed"))?;
        self.pending_items = self.pending_items.saturating_add(1);
        self.pending_bytes = self.pending_bytes.saturating_add(item.len());
        let due = self.pending_items >= self.cadence.items.max(1)
            || self.pending_bytes >= self.cadence.bytes;
        let checkpoint = if due {
            Some(self.checkpoint(None).await?)
        } else {
            None
        };
        Ok(SealedItem { item, checkpoint })
    }

    async fn checkpoint_now(&mut self) -> Result<Option<Bytes>, CratestackError> {
        if self.pending_items == 0 {
            return Ok(None);
        }
        self.checkpoint(None).await.map(Some)
    }

    async fn finish(mut self: Box<Self>, end: StreamEnd) -> Result<Bytes, CratestackError> {
        match end {
            StreamEnd::Complete => self.checkpoint(Some(&[TRUE])).await,
            StreamEnd::Failed(body) => self.checkpoint(Some(&body.to_deterministic_cbor())).await,
        }
    }
}

impl std::fmt::Debug for ChainSealer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChainSealer")
            .field("seq", &self.seq)
            .field("pending_items", &self.pending_items)
            .finish_non_exhaustive()
    }
}
