//! One value that is no wrapper and no struct, from its named CBOR.

use cratestack_codec_packed::{Labels, Node, Scalar, Value};
use cratestack_core::CratestackError;
use minicbor::Decoder;
use minicbor::data::Type;

use super::{fail, json, text};

pub(super) fn read(d: &mut Decoder<'_>, node: &Node, depth: u32) -> Result<Value, CratestackError> {
    Ok(match node {
        Node::Scalar(scalar) => return read_scalar(d, *scalar, depth),
        Node::Int(_) => Value::Int(d.i64().map_err(fail)?),
        Node::Vector(size) => Value::Vector(vector(d, *size)?),
        Node::Enum(labels) => Value::Place(place(d, labels)?),
        Node::Open(_) => Value::Number(d.u16().map_err(fail)?),
        _ => return Err(fail("a value is expected")),
    })
}

fn read_scalar(d: &mut Decoder<'_>, scalar: Scalar, depth: u32) -> Result<Value, CratestackError> {
    Ok(match scalar {
        Scalar::Boolean => Value::Bool(d.bool().map_err(fail)?),
        Scalar::Int => Value::Int(d.i64().map_err(fail)?),
        Scalar::BigInt => Value::Int(match d.datatype().map_err(fail)? {
            Type::String => {
                let text = d.str().map_err(fail)?;
                text.parse().map_err(|_| fail("not a 64-bit BigInt"))?
            }
            _ => d.i64().map_err(fail)?,
        }),
        Scalar::Float => Value::Float(float(d)?),
        Scalar::Decimal => Value::Decimal(text::decimal(d.str().map_err(fail)?)?),
        Scalar::DateTime => text::date_time(d.str().map_err(fail)?)?,
        Scalar::Uuid => Value::Uuid(match d.datatype().map_err(fail)? {
            Type::String => text::uuid(d.str().map_err(fail)?)?,
            _ => d
                .bytes()
                .map_err(fail)?
                .try_into()
                .map_err(|_| fail("a Uuid has 16 bytes"))?,
        }),
        // Bytes: the shape is older than the field's change to `Uuid`, and its
        // client reads a text.
        Scalar::String if d.datatype().map_err(fail)? == Type::Bytes => {
            let id = d.bytes().map_err(fail)?.try_into();
            Value::Text(text::uuid_text(
                id.map_err(|_| fail("bytes where a String is expected"))?,
            ))
        }
        Scalar::String | Scalar::Cuid => Value::Text(d.str().map_err(fail)?.to_owned()),
        Scalar::Bytes | Scalar::Geography | Scalar::Geometry => Value::Bytes(bytes(d)?),
        Scalar::Json => Value::Json(json::canonical(d, depth)?),
    })
}

fn float(d: &mut Decoder<'_>) -> Result<f64, CratestackError> {
    match d.datatype().map_err(fail)? {
        Type::F16 => d.f16().map(f64::from),
        Type::F32 => d.f32().map(f64::from),
        Type::F64 => d.f64(),
        // A whole number written as one.
        _ => d.i64().map(|n| n as f64),
    }
    .map_err(fail)
}

fn vector(d: &mut Decoder<'_>, size: u32) -> Result<Vec<f32>, CratestackError> {
    let len = d.array().map_err(fail)?;
    if len != Some(u64::from(size)) {
        return Err(fail("a Vector of another size"));
    }
    (0..size).map(|_| float(d).map(|f| f as f32)).collect()
}

/// A byte string, or the array of numbers a plain `Vec<u8>` serializes as.
fn bytes(d: &mut Decoder<'_>) -> Result<Vec<u8>, CratestackError> {
    if d.datatype().map_err(fail)? == Type::Bytes {
        return Ok(d.bytes().map_err(fail)?.to_vec());
    }
    let numbers = d.array_iter::<u8>().map_err(fail)?;
    numbers.collect::<Result<_, _>>().map_err(fail)
}

fn place(d: &mut Decoder<'_>, labels: &Labels) -> Result<u16, CratestackError> {
    let at = if d.datatype().map_err(fail)? == Type::String {
        let name = d.str().map_err(fail)?;
        match labels {
            Labels::Names(names) => names.binary_search_by(|n| n.as_str().cmp(name)).ok(),
            Labels::Numbered(pairs) => pairs.iter().position(|(_, n)| n == name),
        }
    } else {
        let number = d.i64().map_err(fail)?;
        match labels {
            Labels::Names(_) => None,
            Labels::Numbered(pairs) => pairs.binary_search_by_key(&number, |(n, _)| *n).ok(),
        }
    };
    at.and_then(|at| u16::try_from(at).ok())
        .ok_or_else(|| fail("a value the enum of this shape does not have"))
}
