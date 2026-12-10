//! Chain mode, the server half (ADR 0006 §6, cratestack#1008): a signed
//! request that asks for `application/vnd.cratestack.cose-seq+cbor-seq` gets
//! a `@stream` answer as bare items with signed checkpoints and a mandatory
//! terminal one.
//!
//! - `frames`: finding items in the handler's cbor-seq body.
//! - `body`: the response body that drives the envelope's `StreamSealer`.
//! - `response`: when a response is chained, and how it is relabelled.

mod body;
mod frames;
mod response;

pub(in crate::envelope_layer) use response::Chained;
