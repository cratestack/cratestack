//! The nodes of a shape.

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
