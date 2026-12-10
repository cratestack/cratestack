//! [`RpcErrorBody`] as deterministic CBOR, for a chain checkpoint's `end`
//! (ADR 0006 §6): what a verifier hashes and signs must not depend on a
//! codec's choices. Definite lengths only, the shortest integer heads, text
//! keys, and every map in RFC 8949 §4.2.1 order (shorter encoded key first,
//! then bytewise), `details` and the extra members included. A non-integral
//! number is a 64-bit float. The same body always produces the same bytes.

use minicbor::Encoder;
use serde_json::Value;

use super::RpcErrorBody;
use crate::error::visible_extra_members;

impl RpcErrorBody {
    /// This body as one deterministic CBOR map, shaped like its serde form
    /// (`code`, `message`, `details` if any, then the visible extra members).
    pub fn to_deterministic_cbor(&self) -> Vec<u8> {
        let mut members: Vec<(&str, &Value)> = Vec::new();
        let code = Value::String(self.code.clone());
        let message = Value::String(self.message.clone());
        members.push(("code", &code));
        members.push(("message", &message));
        if let Some(details) = &self.details {
            members.push(("details", details));
        }
        members
            .extend(visible_extra_members(&self.extra).map(|(name, value)| (name.as_str(), value)));
        let mut out = Vec::new();
        write_map(&mut out, members);
        out
    }
}

fn write_map(out: &mut Vec<u8>, mut members: Vec<(&str, &Value)>) {
    // Encoded key order: the head length grows with the text length, so
    // "shorter encoded first, then bytewise" is "shorter text first, then
    // bytewise" for text keys.
    members.sort_by(|(left, _), (right, _)| {
        left.len()
            .cmp(&right.len())
            .then_with(|| left.as_bytes().cmp(right.as_bytes()))
    });
    members.dedup_by(|later, earlier| later.0 == earlier.0);
    let mut encoder = Encoder::new(&mut *out);
    encoder
        .map(members.len() as u64)
        .expect("a Vec write cannot fail");
    for (name, value) in members {
        let mut encoder = Encoder::new(&mut *out);
        encoder.str(name).expect("a Vec write cannot fail");
        write_value(out, value);
    }
}

fn write_value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Object(map) => write_map(out, map.iter().map(|(k, v)| (k.as_str(), v)).collect()),
        Value::Array(items) => {
            Encoder::new(&mut *out)
                .array(items.len() as u64)
                .expect("a Vec write cannot fail");
            for item in items {
                write_value(out, item);
            }
        }
        scalar => {
            let mut encoder = Encoder::new(&mut *out);
            match scalar {
                Value::Null => encoder.null().map(|_| ()),
                Value::Bool(flag) => encoder.bool(*flag).map(|_| ()),
                Value::String(text) => encoder.str(text).map(|_| ()),
                Value::Number(number) => match (number.as_u64(), number.as_i64()) {
                    (Some(unsigned), _) => encoder.u64(unsigned).map(|_| ()),
                    (None, Some(signed)) => encoder.i64(signed).map(|_| ()),
                    _ => encoder.f64(number.as_f64().unwrap_or(f64::NAN)).map(|_| ()),
                },
                Value::Object(_) | Value::Array(_) => unreachable!("handled above"),
            }
            .expect("a Vec write cannot fail");
        }
    }
}

#[cfg(test)]
#[path = "error_body_cbor_tests.rs"]
mod tests;
