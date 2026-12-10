//! What one top-level item of a streamed cbor-seq body is (ADR 0006 §6): a
//! data item, the unsigned error sentinel, or a chain checkpoint.
//!
//! The tag wrapper is the whole test. An item that is itself a COSE_Sign1
//! begins with tag 18, not 48901, so it is an item; only a leading
//! `Tag(48901)` is a checkpoint. Every framer (Rust here, the TypeScript and
//! Dart scanners the same way) classifies by that prefix and never verifies:
//! chain verification is `cratestack-cose`'s.

use super::{RPC_STREAM_CHECKPOINT_TAG, RPC_STREAM_ERROR_TAG};

/// The class of one framed cbor-seq item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamFrameKind {
    /// A data item for the codec.
    Item,
    /// `Tag(48900, RpcErrorBody)`, the unsigned error sentinel.
    Error,
    /// `Tag(48901, COSE_Sign1)`, a chain checkpoint.
    Checkpoint,
}

impl StreamFrameKind {
    /// Classify one complete item by its leading tag head. Both tags need
    /// the 3-byte head (`0xd9` and a big-endian `u16`), which is also the
    /// only length the shortest-head rule allows for them.
    pub fn of(frame: &[u8]) -> Self {
        match frame {
            [0xd9, high, low, ..] => match u16::from_be_bytes([*high, *low]) {
                tag if u64::from(tag) == RPC_STREAM_CHECKPOINT_TAG => Self::Checkpoint,
                tag if u64::from(tag) == RPC_STREAM_ERROR_TAG => Self::Error,
                _ => Self::Item,
            },
            _ => Self::Item,
        }
    }
}

/// The bytes of a checkpoint after its `Tag(48901)` head, which are the
/// COSE_Sign1; `None` for anything that is not a checkpoint.
pub fn checkpoint_body(frame: &[u8]) -> Option<&[u8]> {
    match StreamFrameKind::of(frame) {
        StreamFrameKind::Checkpoint => frame.get(3..),
        _ => None,
    }
}

#[cfg(test)]
#[path = "stream_frame_tests.rs"]
mod tests;
