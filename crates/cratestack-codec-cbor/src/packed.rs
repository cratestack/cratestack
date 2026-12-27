//! Between packed bodies and the named CBOR the generated code reads.
//!
//! A packed body (`cratestack-codec-packed`) holds values by position. The
//! handlers of a server and the typed decoding of a client speak named CBOR,
//! the bytes [`CborCodec`](crate::CborCodec) writes. The four functions here
//! turn one into the other, guided by the [`Shape`] of the operation, so
//! neither side changes to speak packed:
//!
//! | | request | answer |
//! |---|---|---|
//! | client | [`pack_request`] | [`unpack_answer`] |
//! | server | [`unpack_request`] | [`pack_answer`] |
//!
//! Every type takes the named form its `Serialize` has: a `DateTime`, a
//! `BigInt` and a `Decimal` are texts, a `Uuid` is 16 bytes, an enum with
//! numbers is its number and one without is its name. On the way to packed
//! the reader is lenient where the generated `Deserialize` is (a `Uuid` as
//! text, an enum by name or number), so the hand-written `type`s of a server
//! work too.
//!
//! An answer that a selection cut down (`fields`, `include`) says so itself:
//! the fields the named rows hold are the selection, and every row must hold
//! the same ones.

mod from_named;
mod json;
mod plan;
mod rows;
mod scalar;
mod text;
mod to_named;

#[cfg(test)]
mod tests;

pub use cratestack_codec_packed::{
    Kind, Limits, MEDIA_TYPE, Refused, Served, Shape, ShapeError, header_value, select_shape,
};
use cratestack_core::CratestackError;

use from_named::Reader;

fn fail(why: impl std::fmt::Display) -> CratestackError {
    CratestackError::Codec(format!("packed body: {why}"))
}

/// The packed request for the named CBOR body `named`. An empty `named` is a
/// call without arguments.
pub fn pack_request(
    shape: &Shape,
    named: &[u8],
    limits: &Limits,
) -> Result<Vec<u8>, CratestackError> {
    let value = match shape.request() {
        None => cratestack_codec_packed::Value::Null,
        Some(node) => Reader::new(shape, limits).whole(node, named)?.0,
    };
    cratestack_codec_packed::write_request(shape, &value, limits).map_err(fail)
}

/// The named CBOR body of a packed request. The error is the refusal to
/// answer with: its status, its code and, for the log only, its reason.
pub fn unpack_request(shape: &Shape, packed: &[u8], limits: &Limits) -> Result<Vec<u8>, Refused> {
    let value = cratestack_codec_packed::read_request(shape, packed, limits)?;
    let Some(node) = shape.request() else {
        return Ok(Vec::new());
    };
    to_named::write(shape, node, None, &value)
        .map_err(|error| Refused::invalid(error.detail().unwrap_or("not writable as CBOR")))
}

/// The packed answer for the named CBOR body `named`.
pub fn pack_answer(
    shape: &Shape,
    named: &[u8],
    limits: &Limits,
) -> Result<Vec<u8>, CratestackError> {
    let (value, selection) = Reader::new(shape, limits).whole(shape.answer_node(), named)?;
    cratestack_codec_packed::write_answer(shape, selection.as_ref(), &value, limits).map_err(fail)
}

/// The named CBOR body of a packed answer.
pub fn unpack_answer(
    shape: &Shape,
    packed: &[u8],
    limits: &Limits,
) -> Result<Vec<u8>, CratestackError> {
    let (selection, value) =
        cratestack_codec_packed::read_answer(shape, packed, limits).map_err(fail)?;
    to_named::write(shape, shape.answer_node(), selection.as_ref(), &value)
}
