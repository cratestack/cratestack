//! The cursor reader a generated `@stream(resumable)` handler hands the
//! envelope layer (cratestack#1019, ADR 0006 §6).

use bytes::Bytes;
use cratestack_core::ResumeCursors;
use serde::de::DeserializeOwned;

/// A [`ResumeCursors`] that decodes each sealed item (CBOR, as the stream
/// carries it) back to `T` and asks `cursor_of` for its cursor. An item that
/// does not decode to `T` (a compact-wire rewrite, say) has no cursor, so a
/// checkpoint after it is not resumable: refusing a resume is safe, minting
/// a wrong cursor is not.
pub fn resume_cursors_for<T>(cursor_of: fn(&T) -> Option<Vec<u8>>) -> ResumeCursors
where
    T: DeserializeOwned + 'static,
{
    ResumeCursors::new(move |item| {
        let item: T = minicbor_serde::from_slice(item).ok()?;
        cursor_of(&item).map(Bytes::from)
    })
}

#[cfg(test)]
#[path = "resume_cursors_tests.rs"]
mod tests;
