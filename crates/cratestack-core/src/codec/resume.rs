//! Resuming a signed stream (ADR 0006 §6, cratestack#1019).
//!
//! A checkpoint of a `@stream(resumable)` stream carries `resume`, an opaque
//! token the server signed with it. A client that lost the connection sends
//! the last checkpoint it verified back in `Cratestack-Resume`; the server
//! checks its own signature, learns the position (`seq`, `h_seq`) and the
//! cursor from it, and continues the same chain. No server-side session
//! state is kept.
//!
//! Three small types carry that across the layers:
//!
//! - [`ResumePoint`]: what a verified checkpoint says, from the envelope to
//!   the sealer of the resumed stream.
//! - [`ResumeFrom`]: what the handler of a resumed request is told (a
//!   request extension): the cursor to restart from.
//! - [`ResumeCursors`]: what a producer tells the layer (a response
//!   extension): how to read the cursor off an item it just produced.

use std::fmt;
use std::sync::Arc;

use bytes::Bytes;

/// A verified checkpoint's position, as an envelope reads it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumePoint {
    /// Items hashed up to and including the checkpoint.
    pub seq: u64,
    /// `h_seq`: the running hash the resumed chain continues from.
    pub hash: [u8; 32],
    /// The checkpoint's `resume` payload exactly as the layer put there
    /// (the envelope does not read it).
    pub opaque: Bytes,
}

/// A request extension on a resumed request: the cursor the checkpoint
/// carried. It is **trusted**: the server signed it into a checkpoint of
/// this very principal and request shape, so a handler may restart from it
/// without treating it as client input. A handler that ignores it restarts
/// from the beginning: the chain still verifies, the client sees repeats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeFrom {
    /// Items the client has already verified (the resumed stream's first
    /// item is number `seq + 1`).
    pub seq: u64,
    /// The cursor the producer gave for the item number `seq`.
    pub cursor: Bytes,
}

type CursorFn = dyn Fn(&[u8]) -> Option<Bytes> + Send + Sync;

/// A response extension of a `@stream(resumable)` handler: reads the cursor
/// off one encoded item (a keyset producer reads the sort key it ordered
/// by). The layer calls it for every item it seals, and the next checkpoint
/// carries the cursor of the last item it covers. Without it, or when it
/// returns `None`, a checkpoint carries no cursor and cannot be resumed
/// from.
#[derive(Clone)]
pub struct ResumeCursors(Arc<CursorFn>);

impl ResumeCursors {
    /// `cursor_of` gets an item's CBOR bytes exactly as the stream carries
    /// them.
    pub fn new(cursor_of: impl Fn(&[u8]) -> Option<Bytes> + Send + Sync + 'static) -> Self {
        Self(Arc::new(cursor_of))
    }

    /// The cursor of `item`, if the producer has one.
    pub fn cursor_of(&self, item: &[u8]) -> Option<Bytes> {
        (self.0)(item)
    }
}

impl fmt::Debug for ResumeCursors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ResumeCursors(..)")
    }
}
