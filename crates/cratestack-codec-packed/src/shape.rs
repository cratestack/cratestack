//! The wire shape of one operation, as its canonical text holds it.
//!
//! This crate starts from that text and never from `.cstack`: the parser
//! refuses an attribute it does not know, so the shape must be readable
//! without it. Every entry of the test vectors carries its canonical text for
//! the same reason.

mod analyze;
mod emit;
mod node;
mod nodes;
mod parse;
mod rules;

pub use node::{Kind, Labels, Node, Scalar, StructDef};

use std::collections::BTreeSet;

use crate::digest;
use crate::error::ShapeError;

/// The wire shape of one operation.
#[derive(Debug, Clone)]
pub struct Shape {
    key: String,
    kind: Kind,
    request: Option<Node>,
    response: Node,
    selectable: bool,
    structs: Vec<StructDef>,
    unreviewed: Vec<String>,
    canonical: String,
    digest: [u8; 32],
    open_count: usize,
    known: Option<Vec<BTreeSet<u16>>>,
    pair: Option<(usize, usize)>,
    model_row: Option<usize>,
    apart_in: Vec<bool>,
    answer: Node,
    item: Node,
}

impl Shape {
    /// Reads a canonical shape text. The text must be the one spelling that
    /// [`Shape::canonical`] writes, byte for byte: a digest of another
    /// spelling of the same shape would name a shape nobody else computes.
    pub fn from_canonical(text: &str) -> Result<Shape, ShapeError> {
        parse::shape(text)
    }

    /// Gives the numbers of each open enum that this server knows, one set for
    /// each `["enum","open"]`, in the order in which they stand in the
    /// canonical text. A shape without the sets refuses no number, as a client
    /// needs it. The digest does not change: it never sees these numbers.
    pub fn with_open_numbers(mut self, known: Vec<BTreeSet<u16>>) -> Result<Shape, ShapeError> {
        if known.len() != self.open_count {
            return Err(ShapeError::OpenSets {
                expected: self.open_count,
                got: known.len(),
            });
        }
        self.known = Some(known);
        Ok(self)
    }

    /// The canonical text: the bytes that are hashed.
    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    /// The whole digest, SHA-256 over the domain and the canonical text.
    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }

    /// The first 8 bytes of the digest: what names the shape on the wire.
    pub fn prefix(&self) -> [u8; 8] {
        digest::prefix_of(&self.digest)
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// `None` is the `null` of a request without a body at all.
    pub fn request(&self) -> Option<&Node> {
        self.request.as_ref()
    }

    pub fn response(&self) -> &Node {
        &self.response
    }

    /// Whether an answer can be cut down with `fields` and `include`, and so
    /// starts with a bit.
    pub fn selectable(&self) -> bool {
        self.selectable
    }

    /// Attributes that no list of the format names, as text, sorted. A shape
    /// that has some moves its digest until a person has looked at them.
    pub fn unreviewed(&self) -> &[String] {
        &self.unreviewed
    }

    pub fn structs(&self) -> &[StructDef] {
        &self.structs
    }

    /// The struct number of the model row that a selection starts with: the
    /// `["model",i]` of `response`, found in the node itself or inside
    /// `apart`, `list`, `Page` or `ModelEvent`.
    pub fn selection_root(&self) -> Option<usize> {
        self.model_row
    }

    /// Streams and subscriptions cannot run in a batch.
    pub fn is_streamed(&self) -> bool {
        !matches!(self.kind, Kind::Unary | Kind::Sequence)
    }

    /// A shape with another digest, for tests of what two shapes with one prefix do:
    /// no real text has one.
    #[cfg(test)]
    pub(crate) fn with_digest(mut self, digest: [u8; 32]) -> Shape {
        self.digest = digest;
        self
    }

    /// What an answer is, read as one body: the list of its items for a
    /// `@stream`, whose shape names the item. Made once, with the shape.
    pub(crate) fn answer_node(&self) -> &Node {
        &self.answer
    }

    /// What a stream carries: one item, never the list, also for a list
    /// operation that is no `@stream`. Made once, with the shape.
    pub(crate) fn item_node(&self) -> &Node {
        &self.item
    }

    pub(crate) fn def(&self, i: usize) -> Option<&StructDef> {
        self.structs.get(i)
    }

    pub(crate) fn known_numbers(&self, open: usize) -> Option<&BTreeSet<u16>> {
        self.known.as_ref().and_then(|k| k.get(open))
    }

    /// Whether two copies of one shape know the same numbers of their open enums.
    pub(crate) fn same_open_numbers(&self, other: &Shape) -> bool {
        // A shape without open enums knows nothing either way: no numbers given and an
        // empty list of sets are the same.
        self.open_count == 0 || self.known == other.known
    }

    pub(crate) fn has_known_numbers(&self) -> bool {
        self.known.is_some()
    }

    /// The list `include_fields` of an RPC get or list: its struct number and
    /// the place of `relation` in it.
    pub(crate) fn pair(&self) -> Option<(usize, usize)> {
        self.pair
    }

    pub(crate) fn apart_in(&self, i: usize) -> bool {
        self.apart_in.get(i).copied().unwrap_or(false)
    }
}
