//! Framing a cbor-seq body for chain mode: where one item ends, and what
//! kind of item it is. Chunk boundaries of the inner body mean nothing (a
//! middlebox inside the layer may re-chunk), so items are found by parsing,
//! and an item's bytes are exactly the bytes the producer wrote: they are
//! what the chain hashes and what the client reads.

use bytes::{Bytes, BytesMut};
use cratestack_core::rpc::{RPC_STREAM_CHECKPOINT_TAG, RPC_STREAM_ERROR_TAG};
use minicbor::Decoder;
use minicbor::data::Type;

/// The most one item may hold: a longer one ends the stream with an error
/// rather than growing the buffer without bound.
pub(super) const MAX_ITEM_BYTES: usize = cratestack_core::MAX_RESPONSE_REBUFFER_BYTES;

/// What the front of the buffer holds.
pub(super) enum Frame {
    /// One whole data item, split off the buffer.
    Item(Bytes),
    /// A prefix of an item: read more.
    Incomplete,
    /// Not CBOR: the stream cannot be framed any further.
    Malformed,
}

/// Split the first whole item off `buffer`.
pub(super) fn next_item(buffer: &mut BytesMut) -> Frame {
    if buffer.is_empty() {
        return Frame::Incomplete;
    }
    let mut decoder = Decoder::new(buffer);
    match decoder.skip() {
        Ok(()) => {
            let end = decoder.position();
            Frame::Item(buffer.split_to(end).freeze())
        }
        Err(error) if error.is_end_of_input() => Frame::Incomplete,
        Err(_) => Frame::Malformed,
    }
}

/// How an item is told apart from the stream's own framing.
pub(super) enum Kind<'a> {
    /// An ordinary item.
    Data,
    /// `Tag(48900, body)`, the unsigned error sentinel, with its payload.
    ErrorSentinel(&'a [u8]),
    /// An item that leads with the checkpoint tag: a client would read it
    /// as a checkpoint, so the layer will not sign it as data.
    CheckpointLookalike,
}

pub(super) fn classify(item: &[u8]) -> Kind<'_> {
    let mut decoder = Decoder::new(item);
    if !matches!(decoder.datatype(), Ok(Type::Tag)) {
        return Kind::Data;
    }
    match decoder.tag().map(|tag| tag.as_u64()) {
        Ok(RPC_STREAM_ERROR_TAG) => Kind::ErrorSentinel(&item[decoder.position()..]),
        Ok(RPC_STREAM_CHECKPOINT_TAG) => Kind::CheckpointLookalike,
        _ => Kind::Data,
    }
}
