//! Random shapes, and random values that fit them.
#![allow(dead_code)]

use cratestack_codec_packed::{Decimal, Labels, Node, Scalar, Shape, Value};
use serde_json::{Value as J, json};

use super::build::shape;
use super::json;
use super::rng::Rng;

const SCALARS: [&str; 13] = [
    "String",
    "Cuid",
    "Int",
    "BigInt",
    "Float",
    "Boolean",
    "DateTime",
    "Decimal",
    "Json",
    "Bytes",
    "Uuid",
    "Geography",
    "Geometry",
];

/// A shape of one to four structs. A struct refers to a later one, or to
/// itself inside a list or an optional, so every value is finite.
pub fn random_shape(rng: &mut Rng) -> Shape {
    shape_with(rng, json!("Boolean"))
}

/// The same kind of shape, answering with its root struct.
pub fn random_shape_answer(rng: &mut Rng) -> Shape {
    shape_with(rng, json!(["struct", 0]))
}

fn shape_with(rng: &mut Rng, response: J) -> Shape {
    let count = 1 + rng.below(4);
    let mut structs = Vec::new();
    for me in 0..count {
        let fields: Vec<J> = (0..rng.below(5))
            .map(|i| json!([format!("f{i}"), node(rng, me, count, 0, false)]))
            .collect();
        structs.push(json!([fields, []]));
    }
    shape(
        "POST /$procs/f",
        "unary",
        json!(["struct", 0]),
        response,
        false,
        J::Array(renumbered(structs)),
    )
}

/// Keeps the structs that the walk from the root meets, numbered in the
/// order it meets them: the one numbering that a canonical text may have.
fn renumbered(structs: Vec<J>) -> Vec<J> {
    fn heads(n: &J, out: &mut Vec<usize>) {
        if let Some([h, a]) = n.as_array().map(Vec::as_slice) {
            match (h.as_str(), a) {
                (Some("struct"), J::Number(i)) => out.push(i.as_u64().unwrap_or(0) as usize),
                (Some("opt" | "list" | "patch" | "apart"), inner) => heads(inner, out),
                _ => {}
            }
        }
    }
    let mut order = vec![0usize];
    // Depth first and by first meeting is the walk; a queue would number by breadth.
    fn visit(i: usize, structs: &[J], order: &mut Vec<usize>) {
        let mut found = Vec::new();
        for part in structs[i].as_array().into_iter().flatten() {
            for f in part.as_array().into_iter().flatten() {
                heads(&f[1], &mut found);
            }
        }
        for j in found {
            if !order.contains(&j) {
                order.push(j);
                visit(j, structs, order);
            }
        }
    }
    visit(0, &structs, &mut order);
    fn remap(n: &J, order: &[usize]) -> J {
        match n.as_array().map(Vec::as_slice) {
            Some([h, a]) if h == "struct" => json!([
                "struct",
                order
                    .iter()
                    .position(|x| Some(*x as u64) == a.as_u64())
                    .unwrap_or(0)
            ]),
            Some([h, inner]) if matches!(h.as_str(), Some("opt" | "list" | "patch" | "apart")) => {
                json!([h, remap(inner, order)])
            }
            _ => n.clone(),
        }
    }
    order
        .iter()
        .map(|i| {
            let parts: Vec<J> = structs[*i]
                .as_array()
                .into_iter()
                .flatten()
                .map(|part| {
                    J::Array(
                        part.as_array()
                            .into_iter()
                            .flatten()
                            .map(|f| json!([f[0], remap(&f[1], &order)]))
                            .collect(),
                    )
                })
                .collect();
            J::Array(parts)
        })
        .collect()
}

/// `in_opt`: an optional may not stand directly inside an optional.
fn node(rng: &mut Rng, me: usize, count: usize, depth: usize, in_opt: bool) -> J {
    match rng.below(if depth > 2 { 4 } else { 10 }) {
        0..=3 => leaf(rng),
        4 if !in_opt => json!(["opt", node(rng, me, count, depth + 1, true)]),
        4 => leaf(rng),
        5 => json!(["list", node(rng, me, count, depth + 1, false)]),
        6 if !in_opt => {
            let inner = node(rng, me, count, depth + 1, false);
            if inner[0] == "apart" {
                inner
            } else {
                json!(["apart", inner])
            }
        }
        6 => leaf(rng),
        7 if me + 1 < count => json!(["struct", me + 1 + rng.below(count - me - 1)]),
        7 => json!(["list", ["struct", me]]),
        8 if !in_opt => json!(["opt", ["struct", me]]),
        8 => leaf(rng),
        _ if in_opt => leaf(rng),
        _ => json!([
            "patch",
            if rng.chance(50) {
                json!(["opt", leaf(rng)])
            } else {
                leaf(rng)
            }
        ]),
    }
}

fn leaf(rng: &mut Rng) -> J {
    match rng.below(14) {
        0 => json!(["Int", 16]),
        1 => json!(["Int", 32]),
        2 => json!(["Vector", 1 + rng.below(3)]),
        3 => json!(["enum", ["a", "b", "c"]]),
        4 => json!(["enum", [[1, "A"], [2, "B"]]]),
        5 => json!(["enum", ["only"]]),
        6 => json!(["enum", "open"]),
        _ => json!(*rng.pick(&SCALARS)),
    }
}

fn float(rng: &mut Rng) -> f64 {
    match rng.below(8) {
        0 => 0.0,
        1 => -0.0,
        2 => f64::from_bits(rng.next() & 0x000f_ffff_ffff_ffff),
        3 => f64::INFINITY,
        4 => f64::from_bits(0x7ff8_0000_0000_0000),
        _ => (rng.next() as i64 as f64) / 1e6,
    }
}

fn text(rng: &mut Rng) -> String {
    let alphabet = [
        'a', 'b', 'z', 'é', 'ß', '漢', '😀', ' ', '"', '\\', '\n', '0',
    ];
    (0..rng.below(6)).map(|_| *rng.pick(&alphabet)).collect()
}

fn cbor_json(rng: &mut Rng, depth: usize) -> J {
    match rng.below(if depth > 3 { 5 } else { 8 }) {
        0 => json!(true),
        1 => json!(rng.next() as i64),
        2 => json!(rng.below(30)),
        3 => json!(text(rng)),
        4 => json!(0.5),
        5 => J::Array(
            (0..rng.below(3))
                .map(|_| cbor_json(rng, depth + 1))
                .collect(),
        ),
        6 => J::Object(
            (0..rng.below(3))
                .map(|i| (format!("k{}{}", i, text(rng)), cbor_json(rng, depth + 1)))
                .collect(),
        ),
        _ => J::Null,
    }
}

/// A value of a node. `top` is the root, whose `Json` may not be null when it
/// stands under an optional: the generator never makes a top-level null.
pub fn value(rng: &mut Rng, shape: &Shape, node: &Node, depth: usize) -> Value {
    match node {
        Node::Opt(i) => {
            if depth > 6 || rng.chance(40) {
                Value::Null
            } else {
                value(rng, shape, i, depth + 1)
            }
        }
        Node::Apart(i) => value(rng, shape, i, depth),
        Node::Patch(i) => match &**i {
            _ if rng.chance(30) => Value::Untouched,
            Node::Opt(_) if rng.chance(30) => Value::Null,
            Node::Opt(x) => value(rng, shape, x, depth + 1),
            other => value(rng, shape, other, depth + 1),
        },
        Node::List(i) => list(rng, shape, i, depth),
        Node::Struct(s) => Value::Struct(
            shape.structs()[*s]
                .fields
                .iter()
                .map(|(_, n)| value(rng, shape, n, depth + 1))
                .collect(),
        ),
        Node::Int(bits) => Value::Int(rng.next() as i64 >> (64 - bits)),
        Node::Vector(n) => Value::Vector(
            (0..*n)
                .map(|_| f32::from_bits(rng.next() as u32 & 0x7f7f_ffff))
                .collect(),
        ),
        Node::Enum(l) => Value::Place(rng.below(match l {
            Labels::Names(v) => v.len(),
            Labels::Numbered(v) => v.len(),
        }) as u16),
        Node::Open(_) => Value::Number(rng.below(40) as u16),
        Node::Scalar(s) => scalar(rng, *s),
        _ => panic!("no such node in a random shape"),
    }
}

/// Items that share much: each is the first with some fields drawn again.
fn list(rng: &mut Rng, shape: &Shape, item: &Node, depth: usize) -> Value {
    let n = if depth > 5 {
        0
    } else {
        [0, 1, 2, 3, 5, 9][rng.below(6)]
    };
    let first = if n > 0 {
        Some(value(rng, shape, item, depth + 1))
    } else {
        None
    };
    let mut items = Vec::new();
    for i in 0..n {
        let next = match (&first, item) {
            (Some(f), _) if i == 0 => f.clone(),
            (Some(Value::Struct(base)), Node::Struct(s)) => Value::Struct(
                base.iter()
                    .zip(&shape.structs()[*s].fields)
                    .map(|(b, (_, t))| {
                        if rng.chance(25) {
                            value(rng, shape, t, depth + 1)
                        } else {
                            b.clone()
                        }
                    })
                    .collect(),
            ),
            (Some(f), _) if rng.chance(50) => f.clone(),
            _ => value(rng, shape, item, depth + 1),
        };
        items.push(next);
    }
    Value::List(items)
}

fn scalar(rng: &mut Rng, s: Scalar) -> Value {
    match s {
        Scalar::Boolean => Value::Bool(rng.chance(50)),
        Scalar::Int | Scalar::BigInt => {
            let any = rng.next() as i64;
            Value::Int(*rng.pick(&[0, 1, -1, 63, 64, i64::MAX, i64::MIN, any, 300]))
        }
        Scalar::Float => Value::Float(float(rng)),
        Scalar::Decimal => {
            let scale = rng.below(29) as u8;
            let digits = (rng.next() as i128 | (rng.next() as i128) << 64) >> (32 + rng.below(96));
            let digits = digits.clamp(-((1i128 << 96) - 1), (1i128 << 96) - 1);
            Value::Decimal(Decimal { digits, scale })
        }
        Scalar::DateTime => {
            let seconds = match rng.below(4) {
                0 => 253_402_300_799,
                1 => -377_705_116_800,
                2 => rng.below(2_000_000_000) as i64,
                _ => (rng.next() % 500_000_000_000) as i64 - 250_000_000_000,
            };
            let nanos = match rng.below(3) {
                0 => 0,
                1 => rng.below(1_000_000) as u32 * 1000,
                _ => rng.below(1_000_000_000) as u32,
            };
            Value::DateTime { seconds, nanos }
        }
        Scalar::Uuid => Value::Uuid(rng.bytes(16).try_into().expect("16 bytes")),
        Scalar::String => Value::Text(text(rng)),
        Scalar::Cuid => Value::Text(format!(
            "c{}",
            (0..1 + rng.below(8))
                .map(|_| *rng.pick(&['a', 'z', '0', '9']))
                .collect::<String>()
        )),
        Scalar::Bytes | Scalar::Geography | Scalar::Geometry => {
            let n = rng.below(5);
            Value::Bytes(rng.bytes(n))
        }
        Scalar::Json => {
            let mut j = cbor_json(rng, 0);
            while j.is_null() {
                j = cbor_json(rng, 0);
            }
            Value::Json(json::cbor(&j, false))
        }
    }
}
