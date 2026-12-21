//! Shapes and bodies made by hand, for the tests of the limits and the
//! random tests.
#![allow(dead_code)]

use cratestack_codec_packed::Shape;
use serde_json::{Value as J, json};

/// A shape from its parts. `serde_json` writes the keys in the order of their
/// bytes and without spaces, which is the canonical spelling.
pub fn shape(
    key: &str,
    kind: &str,
    request: J,
    response: J,
    selectable: bool,
    structs: J,
) -> Shape {
    let text = json!({
        "key": key, "kind": kind, "request": request, "response": response,
        "selectable": selectable, "structs": structs
    })
    .to_string();
    Shape::from_canonical(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// `procedure f(x: <node>): Boolean`.
pub fn one_arg(node: J, extra: Vec<J>) -> Shape {
    let mut structs = vec![json!([[["x", node]], []])];
    structs.extend(extra);
    shape(
        "POST /$procs/f",
        "unary",
        json!(["struct", 0]),
        json!("Boolean"),
        false,
        J::Array(structs),
    )
}

/// Bits, lowest first, in bit bytes that stand where they are needed.
#[derive(Default)]
pub struct Bits {
    pub bytes: Vec<u8>,
    used: u8,
}

impl Bits {
    pub fn push(&mut self, v: bool) {
        if self.bytes.is_empty() || self.used == 8 {
            self.bytes.push(0);
            self.used = 0;
        }
        let last = self.bytes.len() - 1;
        self.bytes[last] |= u8::from(v) << self.used;
        self.used += 1;
    }
}

pub fn varint(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while v > 127 {
        out.push((v & 127) as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
    out
}
