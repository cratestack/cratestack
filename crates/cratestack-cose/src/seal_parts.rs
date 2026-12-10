//! Sealing an already-encoded payload without copying it.
//!
//! The message is `head ‖ payload ‖ tail`: `head` is the tag, array head,
//! protected header, empty unprotected map and the payload's `bstr` head;
//! `tail` is the signature's `bstr`. Both are small and built here; the
//! payload stays where the caller has it, a `Bytes` handle that is only
//! read, for the signature (in pieces, see `tbs.rs`). Joined, the three are
//! byte for byte what `seal` returns (cratestack#1076; ADR 0006 §1, which
//! the server layer cannot honour literally because §12 makes sealing the
//! outermost step).

use bytes::Bytes;
use cratestack_core::{Binding, CratestackError};

use crate::cbor::write::{self, EMPTY_MAP, Head, MAJOR_ARRAY, MAJOR_BSTR, MAJOR_TAG};
use crate::envelope::Inner;
use crate::seal_prepare::{prepare, sign};

/// A sealed message in three pieces, the payload being the middle one the
/// caller already holds: `head ‖ payload ‖ tail`.
#[derive(Clone, PartialEq, Eq)]
pub struct SealedParts {
    head: Bytes,
    tail: Bytes,
    payload_len: usize,
}

impl SealedParts {
    /// Everything before the payload.
    pub fn head(&self) -> &Bytes {
        &self.head
    }

    /// Everything after the payload: the signature.
    pub fn tail(&self) -> &Bytes {
        &self.tail
    }

    /// The whole message's length, payload included.
    pub fn len(&self) -> usize {
        self.head.len() + self.payload_len + self.tail.len()
    }

    /// Never: a message has a head.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The message in one buffer: this is the copy the parts avoid, for a
    /// caller that needs contiguous bytes. `payload` must be the one these
    /// parts were sealed over.
    pub fn to_bytes(&self, payload: &[u8]) -> Bytes {
        debug_assert_eq!(payload.len(), self.payload_len);
        let mut out = Vec::with_capacity(self.len());
        out.extend_from_slice(&self.head);
        out.extend_from_slice(payload);
        out.extend_from_slice(&self.tail);
        Bytes::from(out)
    }
}

impl std::fmt::Debug for SealedParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealedParts")
            .field("head_len", &self.head.len())
            .field("payload_len", &self.payload_len)
            .field("tail_len", &self.tail.len())
            .finish()
    }
}

pub(crate) async fn seal_parts(
    inner: &Inner,
    bind: &Binding<'_>,
    request: bool,
    payload: &[u8],
) -> Result<SealedParts, CratestackError> {
    let prepared = prepare(inner, bind, request)?;
    let signature = sign(inner, &prepared, payload).await?;

    let mut head = Vec::with_capacity(32 + prepared.protected.len());
    head.extend_from_slice(Head::new(MAJOR_TAG, inner.mode.tag()).as_slice());
    head.extend_from_slice(Head::new(MAJOR_ARRAY, 4).as_slice());
    write::bstr(&mut head, &prepared.protected);
    head.push(EMPTY_MAP);
    head.extend_from_slice(Head::new(MAJOR_BSTR, write::len_arg(payload.len())).as_slice());

    let mut tail = Vec::with_capacity(write::bstr_len(signature.len()));
    write::bstr(&mut tail, &signature);
    Ok(SealedParts {
        head: Bytes::from(head),
        tail: Bytes::from(tail),
        payload_len: payload.len(),
    })
}
