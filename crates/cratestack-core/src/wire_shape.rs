//! The wire shape of one operation: what a reader of a packed body needs to
//! know, as one canonical text, and the digest of that text.
//!
//! A packed body holds only values, so each says which shape it was written
//! for. The shape answers one question: would these bytes be read the same
//! way? A permission, a limit or an index does not touch it, and an op's
//! contract digest ([`crate::client_contract`]) is another thing that stays as
//! it is. The text is one JSON object without spaces; the digest is
//! `SHA-256(WIRE_SHAPE_DOMAIN || text)`, and its first 8 bytes name the shape
//! on the wire.
//!
//! This module only writes the text. Reading it, and the bodies, are the work
//! of `cratestack-codec-packed`, which core never calls (the two meet in a
//! test).

mod answer;
mod attrs;
mod build;
mod framework;
mod node;
mod number;
mod procedure;
mod roots;
mod types;

use sha2::{Digest, Sha256};

use crate::client_contract::{ClientOp, OpTarget, client_ops};
use crate::schema::{Schema, TransportStyle};
pub use attrs::{AttributeEffect, attribute_effect};
use build::Builder;
use node::Parts;

/// The domain of the digest. `v1` is the version of the encoding: a change to a
/// rule of the shape is `v2`, and every digest moves with it.
pub const WIRE_SHAPE_DOMAIN: &[u8] = b"cratestack/wire-shape/v1\0";

/// The shape of one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WireShape {
    /// The operation key, as in the op contract.
    pub key: String,
    /// The canonical text.
    pub canonical: String,
    /// `SHA-256(WIRE_SHAPE_DOMAIN || canonical)`.
    pub digest: [u8; 32],
    /// Where the answer holds a list: `Some("")` when the answer is itself a
    /// list, `Some("a.b")` for a list of structs (or a to-many relation) at the
    /// field `b` of the field `a`, `None` for no list. A list of plain values
    /// inside an answer does not count. This is what `cratestack check` asks of
    /// a schema that switches packed on: one source of truth for where the lists
    /// of an answer are.
    pub answer_list: Option<String>,
}

/// Why a shape could not be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum WireShapeError {
    /// The key names no operation of the schema.
    #[error("no operation `{0}` in this schema")]
    UnknownOperation(String),
    /// A type that no declaration, enum or built-in type names.
    #[error("the type `{0}` is not declared")]
    UnknownType(String),
    /// A model without one `@id` field, so with a composite key (`@@id`) or none.
    #[error("the model `{model}` has no single `@id` field: composite keys are not covered yet")]
    NoSingleId { model: String },
}

pub(crate) fn unknown(name: &str) -> WireShapeError {
    WireShapeError::UnknownType(name.to_owned())
}

/// The shape of the operation `key`.
pub fn wire_shape(schema: &Schema, key: &str) -> Result<WireShape, WireShapeError> {
    let ops = client_ops(schema);
    let op = ops
        .iter()
        .find(|op| op.key == key)
        .ok_or_else(|| WireShapeError::UnknownOperation(key.to_owned()))?;
    shape_of(schema, op)
}

/// The shape of every operation of the schema, in the order of their keys, each
/// with its key: one that cannot be made says why, and the others are still given.
pub fn wire_shapes(schema: &Schema) -> Vec<(String, Result<WireShape, WireShapeError>)> {
    client_ops(schema)
        .iter()
        .map(|op| (op.key.clone(), shape_of(schema, op)))
        .collect()
}

fn shape_of(schema: &Schema, op: &ClientOp<'_>) -> Result<WireShape, WireShapeError> {
    let mut b = Builder::new(schema);
    let rpc = schema.transport == TransportStyle::Rpc;
    let roots = match op.target {
        OpTarget::Model(model, verb) => b.model(model, verb, rpc)?,
        OpTarget::Procedure(p) => b.procedure(p, false)?,
        OpTarget::SubscriptionProcedure(p) => b.procedure(p, true)?,
    };
    let mut unreviewed = std::mem::take(&mut b.unreviewed);
    unreviewed.sort();
    unreviewed.dedup();
    let parts = number::renumber(Parts {
        key: op.key.clone(),
        kind: roots.kind,
        request: roots.request,
        response: roots.response,
        selectable: roots.selectable,
        structs: std::mem::take(&mut b.structs),
        unreviewed,
    });
    let canonical = node::canonical(&parts);
    let (answer_list, _) = answer::list_at(&parts);
    let digest = Sha256::new()
        .chain_update(WIRE_SHAPE_DOMAIN)
        .chain_update(canonical.as_bytes())
        .finalize()
        .into();
    Ok(WireShape {
        key: parts.key,
        canonical,
        digest,
        answer_list,
    })
}
