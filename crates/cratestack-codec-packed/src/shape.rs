//! The wire shape of one operation, as the canonical text of section 3 holds it.
//!
//! This crate starts from that text and never from `.cstack`: the parser
//! refuses an attribute it does not know, so the shape must be readable
//! without it. Every entry of the test vectors carries its canonical text for
//! the same reason.

mod analyze;
mod emit;
mod parse;

use std::collections::BTreeSet;

use crate::digest;
use crate::error::ShapeError;

/// What kind of answer an operation gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Unary,
    Sequence,
    Stream,
    Subscription,
    SubscriptionUnsigned,
}

impl Kind {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Kind::Unary => "unary",
            Kind::Sequence => "sequence",
            Kind::Stream => "stream",
            Kind::Subscription => "subscription",
            Kind::SubscriptionUnsigned => "subscription-unsigned",
        }
    }
}

/// A scalar by its schema name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scalar {
    String,
    Cuid,
    Int,
    BigInt,
    Float,
    Boolean,
    DateTime,
    Decimal,
    Json,
    Bytes,
    Uuid,
    Geography,
    Geometry,
}

/// The values of a closed enum. Only their number matters to a body; the
/// names and numbers stay so that the text can be written again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Labels {
    /// Names, in the order of their UTF-8 bytes.
    Names(Vec<String>),
    /// Number and name, in the order of the numbers.
    Numbered(Vec<(i64, String)>),
}

impl Labels {
    pub fn len(&self) -> usize {
        match self {
            Labels::Names(v) => v.len(),
            Labels::Numbered(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A node of a shape. `Struct`, `Model`, `One` and `Many` hold the number of
/// a struct of [`Shape::structs`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Scalar(Scalar),
    /// `Int` with `@db.SmallInt` (16) or `@db.Integer` (32).
    Int(u8),
    Vector(u32),
    Enum(Labels),
    /// An open enum. The number says which one it is among the open enums of
    /// the shape, in the order they stand in the canonical text.
    Open(usize),
    Opt(Box<Node>),
    List(Box<Node>),
    Patch(Box<Node>),
    Apart(Box<Node>),
    Struct(usize),
    Model(usize),
    One(usize),
    Many(usize),
}

/// One struct of a shape: its fields, then its relations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDef {
    pub fields: Vec<(String, Node)>,
    pub relations: Vec<(String, Node)>,
}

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
            return Err(ShapeError::OpenSets { expected: self.open_count, got: known.len() });
        }
        self.known = Some(known);
        Ok(self)
    }

    /// The canonical text: the bytes that are hashed.
    pub fn canonical(&self) -> String {
        self.canonical.clone()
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

    /// Attributes that no list of section 3 names, as text, sorted. A shape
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

    pub(crate) fn def(&self, i: usize) -> Option<&StructDef> {
        self.structs.get(i)
    }

    pub(crate) fn known_numbers(&self, open: usize) -> Option<&BTreeSet<u16>> {
        self.known.as_ref().and_then(|k| k.get(open))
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
