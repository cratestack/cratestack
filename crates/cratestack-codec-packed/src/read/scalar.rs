//! Section 6: every type, read.

use super::cursor::Reader;
use crate::cbor;
use crate::error::Refused;
use crate::limits::{MAX_DIGITS, MAX_SCALE};
use crate::shape::{Node, Scalar};
use crate::time;
use crate::value::{Decimal, Value};

/// The bits a closed enum of `k` values takes: the bits of `k - 1`, so 0 for
/// one value and 3 for eight. An enum without values takes one and refuses
/// every place.
pub(crate) fn width(k: usize) -> u32 {
    match k {
        0 => 1,
        _ => usize::BITS - (k - 1).leading_zeros(),
    }
}

pub(crate) fn unzigzag(v: u128) -> i128 {
    let half = (v >> 1) as i128;
    if v & 1 == 0 { half } else { -half - 1 }
}

pub(crate) fn is_cuid(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=32).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

const CANONICAL_NAN_F64: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xf8, 0x7f];
const CANONICAL_NAN_F32: [u8; 4] = [0, 0, 0xc0, 0x7f];

impl Reader<'_, '_> {
    fn text(&mut self, what: &str) -> Result<&str, Refused> {
        let n = self.count()?;
        std::str::from_utf8(self.take(n)?)
            .map_err(|_| Refused::invalid(format!("{what} is not UTF-8")))
    }

    /// One value of a node that is not a wrapper and not a struct.
    pub(super) fn scalar(&mut self, node: &Node) -> Result<Value, Refused> {
        match node {
            Node::Scalar(s) => self.plain(*s),
            Node::Int(bits) => {
                let v = self.integer()?;
                let half = 1i64 << (bits - 1);
                if !(-half..half).contains(&v) {
                    return Err(Refused::invalid(format!(
                        "an integer is outside {bits} bits"
                    )));
                }
                Ok(Value::Int(v))
            }
            Node::Vector(size) => {
                let n = usize::try_from(*size)
                    .unwrap_or(usize::MAX)
                    .saturating_mul(4);
                let raw = self.take(n)?;
                let mut out = Vec::with_capacity(raw.len() / 4);
                for c in raw.as_chunks::<4>().0 {
                    let v = f32::from_le_bytes(*c);
                    if v.is_nan() && *c != CANONICAL_NAN_F32 {
                        return Err(Refused::invalid("NaN has one form only"));
                    }
                    out.push(v);
                }
                Ok(Value::Vector(out))
            }
            Node::Open(_) => {
                let v = self.varint(3)?;
                match u16::try_from(v) {
                    Ok(n) if n <= 32767 => Ok(Value::Number(n)),
                    _ => Err(Refused::invalid("an enum number is above 32767")),
                }
            }
            Node::Enum(labels) => {
                let at = self.bits(width(labels.len()))? as usize;
                if at >= labels.len() {
                    return Err(Refused::invalid(format!(
                        "place {at} in an enum of {}",
                        labels.len()
                    )));
                }
                Ok(Value::Place(at as u16))
            }
            _ => Err(Refused::invalid(
                "a wrapper or a struct stands where a scalar should",
            )),
        }
    }

    fn integer(&mut self) -> Result<i64, Refused> {
        let raw = self.varint(10)?;
        let Ok(raw) = u64::try_from(raw) else {
            return Err(Refused::invalid("an integer is outside 64 bits"));
        };
        Ok(unzigzag(u128::from(raw)) as i64)
    }

    fn plain(&mut self, s: Scalar) -> Result<Value, Refused> {
        Ok(match s {
            Scalar::Boolean => Value::Bool(self.bit()?),
            Scalar::Int | Scalar::BigInt => Value::Int(self.integer()?),
            Scalar::Float => {
                let b = self.take(8)?;
                let v = f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
                if v.is_nan() && b != CANONICAL_NAN_F64 {
                    return Err(Refused::invalid("NaN has one form only"));
                }
                Value::Float(v)
            }
            Scalar::Decimal => self.decimal()?,
            Scalar::DateTime => self.date_time()?,
            Scalar::Uuid => {
                let mut id = [0u8; 16];
                id.copy_from_slice(self.take(16)?);
                Value::Uuid(id)
            }
            Scalar::String => Value::Text(self.text("text")?.to_owned()),
            Scalar::Cuid => {
                let t = self.text("text")?;
                if !is_cuid(t) {
                    return Err(Refused::invalid("not a cuid"));
                }
                Value::Text(t.to_owned())
            }
            Scalar::Bytes | Scalar::Geography | Scalar::Geometry => {
                let n = self.count()?;
                Value::Bytes(self.take(n)?.to_vec())
            }
            Scalar::Json => {
                let n = self.count()?;
                let b = self.take(n)?;
                cbor::check_json(b, self.limits.depth)?;
                Value::Json(b.to_vec())
            }
        })
    }

    fn decimal(&mut self) -> Result<Value, Refused> {
        let scale = self.take(1)?[0];
        let digits = unzigzag(self.varint(14)?);
        if scale > MAX_SCALE || digits.unsigned_abs() > MAX_DIGITS {
            return Err(Refused::invalid(
                "a Decimal has more than 96 bits, or more than 28 digits after the point",
            ));
        }
        Ok(Value::Decimal(Decimal { digits, scale }))
    }

    fn date_time(&mut self) -> Result<Value, Refused> {
        let mut raw = [0u8; 8];
        raw[..7].copy_from_slice(self.take(7)?);
        let micros = u64::from_le_bytes(raw);
        let (seconds, nanos) = if micros != time::ESCAPE {
            (
                (micros / 1_000_000) as i64,
                (micros % 1_000_000) as u32 * 1000,
            )
        } else {
            let mut s = [0u8; 8];
            s.copy_from_slice(self.take(8)?);
            let mut n = [0u8; 4];
            n.copy_from_slice(self.take(4)?);
            let (seconds, nanos) = (i64::from_le_bytes(s), u32::from_le_bytes(n));
            if nanos >= 1_000_000_000 || time::short_micros(seconds, nanos).is_some() {
                return Err(Refused::invalid("a time is in the long form without need"));
            }
            (seconds, nanos)
        };
        if !time::in_range(seconds, nanos) {
            return Err(Refused::invalid("a time is outside years -9999 to 9999"));
        }
        Ok(Value::DateTime { seconds, nanos })
    }
}
