//! The outcomes of [`ChainVerifier`](crate::ChainVerifier) (ADR 0006 §6).

use bytes::Bytes;

/// Why a chain stream is not accepted.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ChainError {
    /// The body ended without a verified terminal checkpoint: a stream cut
    /// short, maybe by a middlebox that closed cleanly.
    #[error("signed stream incomplete: no terminal checkpoint")]
    Incomplete,
    /// A checkpoint's item count or hash is not what was received: an item
    /// was tampered with, dropped, reordered or injected.
    #[error("signed stream chain mismatch")]
    Mismatch,
    /// A non-terminal checkpoint did not advance `seq`.
    #[error("signed stream checkpoint sequence did not advance")]
    Sequence,
    /// A checkpoint failed to verify under the response binding.
    #[error("signed stream checkpoint failed verification")]
    BadSignature,
    /// A checkpoint verified but its payload is not `[seq, hash, ? end]`.
    #[error("signed stream checkpoint is malformed")]
    Malformed,
    /// An unsigned `Tag(48900)` error item inside a signed stream.
    #[error("unsigned error item inside a signed stream")]
    UnsignedError,
    /// Bytes after the terminal checkpoint.
    #[error("data after the terminal checkpoint")]
    Trailing,
    /// The key resolver or signer backend failed, which says nothing about
    /// the stream.
    #[error("signed stream backend: {0}")]
    Backend(String),
}

/// How a verified terminal checkpoint says the stream ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainEnd {
    /// `end: true`.
    Complete,
    /// The producer failed; the signed `RpcErrorBody`, as its CBOR map.
    Failed(Bytes),
}

/// A checkpoint that verified: every item up to `covered` is authentic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checkpoint {
    /// A periodic checkpoint over the first `covered` items.
    Covers(u64),
    /// The terminal checkpoint, over the first `covered` items.
    Terminal { covered: u64, end: ChainEnd },
}

/// What [`ChainVerifier::frame`] made of one framed item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainFrame {
    /// A data item, hashed but not yet authenticated.
    Item,
    /// A checkpoint that verified.
    Checkpoint(Checkpoint),
}

/// A verified, non-terminal checkpoint that carries a `resume` token: what a
/// client keeps to continue a dropped `@stream(resumable)` (cratestack#1019).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeCheckpoint {
    /// The checkpoint as received (`#6.48901(COSE_Sign1)`), which is what
    /// `Cratestack-Resume` carries (base64url, no padding).
    pub frame: Bytes,
    /// Items the checkpoint covers.
    pub seq: u64,
    /// `h_seq`, the running hash the resumed chain continues from.
    pub hash: [u8; 32],
}
