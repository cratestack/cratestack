//! Section 6: every type, written. One spelling for each value.

use super::{Out, Writer};
use crate::cbor;
use crate::error::WriteError;
use crate::limits::{MAX_DEPTH, MAX_DIGITS, MAX_SCALE};
use crate::read::{is_cuid, width};
use crate::shape::{Node, Scalar};
use crate::time;
use crate::value::Value;

/// The most a length or a count can say: 5 bytes of LEB128.
const MAX_COUNT: u64 = (1 << 35) - 1;

fn zigzag(v: i128) -> u128 {
    if v >= 0 {
        (v as u128) << 1
    } else {
        (((-(v + 1)) as u128) << 1) | 1
    }
}

impl Writer<'_> {
    pub(crate) fn length(&self, out: &mut Out, n: usize) -> Result<(), WriteError> {
        if n as u64 > MAX_COUNT {
            return self.fail("a length does not fit in 5 bytes");
        }
        out.varint(n as u128);
        Ok(())
    }

    fn mismatch<T>(&self, node: &Node, v: &Value) -> Result<T, WriteError> {
        let kind = match v {
            Value::Null => "null",
            Value::Untouched => "untouched",
            Value::Bool(_) => "a Boolean",
            Value::Int(_) => "an integer",
            Value::Float(_) => "a Float",
            Value::Decimal(_) => "a Decimal",
            Value::DateTime { .. } => "a DateTime",
            Value::Uuid(_) => "a Uuid",
            Value::Text(_) => "a text",
            Value::Bytes(_) => "bytes",
            Value::Vector(_) => "a Vector",
            Value::Json(_) => "Json",
            Value::Place(_) => "a place of a closed enum",
            Value::Number(_) => "a number of an open enum",
            Value::List(_) => "a list",
            Value::Struct(_) => "a struct",
        };
        self.fail(format!("{kind} does not fit {}", describe(node)))
    }

    /// One value of a node that is no wrapper and no struct.
    pub(crate) fn put_scalar(
        &self,
        out: &mut Out,
        node: &Node,
        v: &Value,
    ) -> Result<(), WriteError> {
        match (node, v) {
            (Node::Scalar(Scalar::Boolean), Value::Bool(b)) => out.bit(*b),
            (Node::Scalar(Scalar::Int | Scalar::BigInt), Value::Int(i)) => {
                out.varint(zigzag(i128::from(*i)));
            }
            (Node::Int(bits), Value::Int(i)) => {
                let half = 1i64 << (bits - 1);
                if !(-half..half).contains(i) {
                    return self.fail(format!("an integer is outside {bits} bits"));
                }
                out.varint(zigzag(i128::from(*i)));
            }
            (Node::Scalar(Scalar::Float), Value::Float(f)) => {
                let f = if f.is_nan() {
                    f64::from_bits(0x7ff8_0000_0000_0000)
                } else {
                    *f
                };
                out.raw(&f.to_le_bytes());
            }
            (Node::Scalar(Scalar::Decimal), Value::Decimal(d)) => {
                if d.scale > MAX_SCALE || d.digits.unsigned_abs() > MAX_DIGITS {
                    return self.fail("a Decimal out of range");
                }
                out.raw(&[d.scale]);
                out.varint(zigzag(d.digits));
            }
            (Node::Scalar(Scalar::DateTime), Value::DateTime { seconds, nanos }) => {
                self.date_time(out, *seconds, *nanos)?;
            }
            (Node::Scalar(Scalar::Uuid), Value::Uuid(id)) => out.raw(id),
            (Node::Scalar(Scalar::String), Value::Text(t)) => self.text(out, t)?,
            (Node::Scalar(Scalar::Cuid), Value::Text(t)) => {
                if !is_cuid(t) {
                    return self.fail("not a cuid");
                }
                self.text(out, t)?;
            }
            (
                Node::Scalar(Scalar::Bytes | Scalar::Geography | Scalar::Geometry),
                Value::Bytes(b),
            ) => {
                self.length(out, b.len())?;
                out.raw(b);
            }
            (Node::Scalar(Scalar::Json), Value::Json(b)) => {
                if let Err(e) = cbor::check_json(b, MAX_DEPTH) {
                    return self.fail(e.reason);
                }
                self.length(out, b.len())?;
                out.raw(b);
            }
            (Node::Vector(size), Value::Vector(items)) => {
                if items.len() != *size as usize {
                    return self.fail("a Vector of another size");
                }
                for x in items {
                    out.raw(
                        &if x.is_nan() {
                            f32::from_bits(0x7fc0_0000)
                        } else {
                            *x
                        }
                        .to_le_bytes(),
                    );
                }
            }
            (Node::Open(_), Value::Number(n)) => {
                if *n > 32767 {
                    return self.fail("an enum number is above 32767");
                }
                out.varint(u128::from(*n));
            }
            (Node::Enum(labels), Value::Place(p)) => {
                if usize::from(*p) >= labels.len() {
                    return self.fail(format!("place {p} in an enum of {}", labels.len()));
                }
                out.bits(u32::from(*p), width(labels.len()));
            }
            _ => return self.mismatch(node, v),
        }
        Ok(())
    }

    fn text(&self, out: &mut Out, t: &str) -> Result<(), WriteError> {
        self.length(out, t.len())?;
        out.raw(t.as_bytes());
        Ok(())
    }

    fn date_time(&self, out: &mut Out, seconds: i64, nanos: u32) -> Result<(), WriteError> {
        if !time::in_range(seconds, nanos) {
            return self.fail("a DateTime outside years -9999 to 9999");
        }
        match time::short_micros(seconds, nanos) {
            Some(micros) => out.raw(&micros.to_le_bytes()[..7]),
            None => {
                out.raw(&[0xff; 7]);
                out.raw(&seconds.to_le_bytes());
                out.raw(&nanos.to_le_bytes());
            }
        }
        Ok(())
    }
}

fn describe(node: &Node) -> &'static str {
    match node {
        Node::Scalar(_) | Node::Int(_) | Node::Vector(_) => "this type",
        Node::Enum(_) => "a closed enum",
        Node::Open(_) => "an open enum",
        _ => "this node",
    }
}
