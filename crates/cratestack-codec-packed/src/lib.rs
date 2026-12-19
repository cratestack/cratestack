//! The packed wire format: bodies that hold values and no names.
//!
//! The contract says which value comes where, so no name and no type mark
//! travels. A wire-shape digest says which contract a body was written for.
//! This crate is the codec: the canonical shape and its digest, a reader, a
//! writer, and batches. It reads no `.cstack` and no HTTP, and nothing uses it
//! yet.

mod apart;
mod batch;
mod cbor;
mod check;
mod digest;
mod error;
mod header;
mod limits;
mod members;
mod read;
mod served;
mod shape;
mod time;
mod value;
mod write;

/// The one media type for all products. It takes no parameter, because a
/// signed payload type allows none.
pub const MEDIA_TYPE: &str = "application/vnd.cratestack.packed";

pub use batch::{
    Call, Group, Outcome, Signature, read_batch, read_batch_answer, write_batch, write_batch_answer,
};
pub use digest::call_fingerprint;
pub use error::{Refused, ShapeError, WriteError};
pub use header::{batch_header_value, check_batch_header, header_value, select_shape};
pub use limits::Limits;
pub use read::{read_answer, read_block, read_request};
pub use served::Served;
pub use shape::{Kind, Labels, Node, Scalar, Shape, StructDef};
pub use value::{Decimal, Selection, Value};
pub use write::{write_answer, write_block, write_request};
