//! Values stand by position, like the bytes: no name travels.

/// A `Decimal`: the digits as one integer and the number of digits after the
/// point. `24.90` is `digits: 2490, scale: 2`. `1.0` and `1.00` are two
/// values, because the bytes differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    pub digits: i128,
    pub scale: u8,
}

/// Which fields and which relations of a model an answer holds.
///
/// It is positional, like [`Value`]: `fields` has one entry for each field of
/// the model's struct, in the shape's order, and `include` one for each of its
/// relations, in the shape's order. The wire has no names, so a selection by
/// name would need a lookup the codec never makes. A selection that selects
/// nothing is allowed; one that selects every field and no relation is not
/// (it is written as whole rows, `None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub fields: Vec<bool>,
    pub include: Vec<Option<Selection>>,
}

/// One value of a body. Its variant must fit the node of the shape it is
/// read or written with.
#[derive(Debug, Clone)]
pub enum Value {
    /// An optional value that is absent, or a patch field that is cleared.
    Null,
    /// A patch field that is left alone.
    Untouched,
    Bool(bool),
    /// `Int` and `BigInt`.
    Int(i64),
    Float(f64),
    Decimal(Decimal),
    /// Seconds since 1970 and the nanoseconds that count forward from the
    /// second, also before 1970.
    DateTime {
        seconds: i64,
        nanos: u32,
    },
    Uuid([u8; 16]),
    /// `String` and `Cuid`.
    Text(String),
    /// `Bytes`, `Geography` and `Geometry`.
    Bytes(Vec<u8>),
    Vector(Vec<f32>),
    /// The checked CBOR of a `Json`, not a tree: a reader of a body has no
    /// use for one, and the bytes keep the one spelling.
    Json(Vec<u8>),
    /// A closed enum: its place in the list of the shape.
    Place(u16),
    /// An open enum: its number.
    Number(u16),
    List(Vec<Value>),
    /// The fields in order, then the included relations.
    Struct(Vec<Value>),
}

/// Two values are equal when they are the same bits: `0.0` is not `-0.0`, and
/// a NaN equals itself. This is the "same" of the columns in section 6, so a
/// test that compares two values asks what the format asks.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        use Value::*;
        match (self, other) {
            (Null, Null) | (Untouched, Untouched) => true,
            (Bool(a), Bool(b)) => a == b,
            (Int(a), Int(b)) => a == b,
            (Float(a), Float(b)) => a.to_bits() == b.to_bits(),
            (Decimal(a), Decimal(b)) => a == b,
            (
                DateTime {
                    seconds: s,
                    nanos: n,
                },
                DateTime {
                    seconds: t,
                    nanos: m,
                },
            ) => s == t && n == m,
            (Uuid(a), Uuid(b)) => a == b,
            (Text(a), Text(b)) => a == b,
            (Bytes(a), Bytes(b)) | (Json(a), Json(b)) => a == b,
            (Vector(a), Vector(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
            }
            (Place(a), Place(b)) | (Number(a), Number(b)) => a == b,
            (List(a), List(b)) | (Struct(a), Struct(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Value {}
