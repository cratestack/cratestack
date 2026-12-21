//! What the tests of the vectors share: finding an entry, building its shapes,
//! and turning its JSON value into a `Value` by its shape.
#![allow(dead_code)]

pub mod build;
pub mod capped;
pub mod json;
pub mod random;
pub mod rng;
pub mod value;

use std::collections::{BTreeSet, HashMap};

use cratestack_codec_packed::Shape;
use serde_json::Value as J;

pub const VECTORS: &str = include_str!("../vectors/vectors.json");

pub fn load() -> J {
    serde_json::from_str(VECTORS).expect("vectors.json is JSON")
}

pub fn text<'a>(entry: &'a J, key: &str) -> &'a str {
    entry[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} of {} is no text", entry["id"]))
}

pub fn array<'a>(entry: &'a J, key: &str) -> &'a [J] {
    entry[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} of {} is no list", entry["id"]))
}

pub fn body(entry: &J) -> Vec<u8> {
    hex(text(entry, "hex"))
}

pub fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex"))
        .collect()
}

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// One shape of an entry, with the numbers of its open enums.
pub fn shape_of(x: &J) -> Shape {
    let shape = Shape::from_canonical(text(x, "canonical")).expect("a canonical shape");
    let known: Vec<BTreeSet<u16>> = array(x, "open")
        .iter()
        .map(|set| {
            set.as_array()
                .expect("a set")
                .iter()
                .map(|n| n.as_u64().expect("a number") as u16)
                .collect()
        })
        .collect();
    shape
        .with_open_numbers(known)
        .expect("one set for each open enum")
}

/// Every shape an entry needs, by its operation key, in the order given.
pub fn shapes(entry: &J) -> Vec<(String, Shape)> {
    array(entry, "shapes")
        .iter()
        .map(|x| (text(x, "key").to_owned(), shape_of(x)))
        .collect()
}

pub fn find<'a>(shapes: &'a [(String, Shape)], key: &str) -> &'a Shape {
    &shapes
        .iter()
        .find(|(k, _)| k == key)
        .unwrap_or_else(|| panic!("no shape {key}"))
        .1
}

pub fn by_key(shapes: &[(String, Shape)]) -> HashMap<&str, &Shape> {
    shapes.iter().map(|(k, s)| (k.as_str(), s)).collect()
}
