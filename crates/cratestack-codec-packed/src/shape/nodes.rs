//! The nodes of the canonical text, from JSON.

use serde_json::Value as J;

use super::{Labels, Node, Scalar};
use crate::error::ShapeError;

/// Wrappers inside each other. A real field has at most four (`opt`, `list`,
/// `patch`, `apart`); the limit keeps every walk of a node short.
const MAX_WRAP: usize = 16;

pub(super) fn form<T>(what: &str) -> Result<T, ShapeError> {
    Err(ShapeError::Form(what.to_owned()))
}

pub(super) struct Cx {
    pub(super) structs: usize,
    pub(super) open: usize,
}

/// Without the `apart` around it: with only `apart` between two wrappers, they
/// stand directly in each other.
fn bare(n: &Node) -> &Node {
    match n {
        Node::Apart(i) => bare(i),
        other => other,
    }
}

pub(super) fn relation_inside(n: &Node) -> bool {
    match n {
        Node::One(_) | Node::Many(_) => true,
        Node::Opt(i) | Node::List(i) | Node::Patch(i) | Node::Apart(i) => relation_inside(i),
        _ => false,
    }
}

fn scalar(name: &str) -> Option<Scalar> {
    Some(match name {
        "String" => Scalar::String,
        "Cuid" => Scalar::Cuid,
        "Int" => Scalar::Int,
        "BigInt" => Scalar::BigInt,
        "Float" => Scalar::Float,
        "Boolean" => Scalar::Boolean,
        "DateTime" => Scalar::DateTime,
        "Decimal" => Scalar::Decimal,
        "Json" => Scalar::Json,
        "Bytes" => Scalar::Bytes,
        "Uuid" => Scalar::Uuid,
        "Geography" => Scalar::Geography,
        "Geometry" => Scalar::Geometry,
        _ => return None,
    })
}

pub(super) fn node(cx: &mut Cx, v: &J, wrapped: usize) -> Result<Node, ShapeError> {
    if let Some(name) = v.as_str() {
        return scalar(name)
            .map(Node::Scalar)
            .map_or_else(|| form("an unknown scalar"), Ok);
    }
    let Some([head, arg]) = v.as_array().map(Vec::as_slice) else {
        return form("a node is a text or [head, argument]");
    };
    let Some(head) = head.as_str() else {
        return form("the head of a node is text");
    };
    let structs = cx.structs;
    let index = || match arg.as_u64().and_then(|i| usize::try_from(i).ok()) {
        Some(i) if i < structs => Ok(i),
        _ => form("a struct number that is not there"),
    };
    Ok(match head {
        "Int" => match arg.as_u64() {
            Some(16) => Node::Int(16),
            Some(32) => Node::Int(32),
            _ => return form("Int has 16 or 32 bits"),
        },
        "Vector" => match arg.as_u64().and_then(|n| u32::try_from(n).ok()) {
            Some(n) => Node::Vector(n),
            None => return form("the size of a Vector"),
        },
        "enum" => enum_node(cx, arg)?,
        "struct" => Node::Struct(index()?),
        "model" => Node::Model(index()?),
        "one" => Node::One(index()?),
        "many" => Node::Many(index()?),
        "opt" | "list" | "patch" | "apart" => {
            if wrapped >= MAX_WRAP {
                return form("too many wrappers inside each other");
            }
            let inner = Box::new(node(cx, arg, wrapped + 1)?);
            if head == "apart" && matches!(*inner, Node::Apart(_)) {
                return form("apart directly inside apart");
            }
            match (head, bare(&inner)) {
                ("opt", Node::Opt(_)) => return form("opt directly inside opt"),
                ("patch", Node::Patch(_)) => return form("patch directly inside patch"),
                _ => {}
            }
            // The `apart` stands around the `opt`, so that the rule about a present
            // `Json?` that holds null sees the `Json`.
            if head == "opt"
                && matches!(&*inner, Node::Apart(i) if matches!(**i, Node::Scalar(Scalar::Json)))
            {
                return form("a Json that may be null is never apart inside its opt");
            }
            match head {
                "opt" => Node::Opt(inner),
                "list" => Node::List(inner),
                "patch" => Node::Patch(inner),
                _ => Node::Apart(inner),
            }
        }
        _ => return form("an unknown head of a node"),
    })
}

fn enum_node(cx: &mut Cx, arg: &J) -> Result<Node, ShapeError> {
    if arg.as_str() == Some("open") {
        cx.open += 1;
        return Ok(Node::Open(cx.open - 1));
    }
    let Some(items) = arg.as_array() else {
        return form("the values of an enum");
    };
    if items.len() > usize::from(u16::MAX) + 1 {
        return form("a closed enum holds at most 65,536 values");
    }
    if items.iter().all(J::is_string) {
        let names: Vec<String> = items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_owned))
            .collect();
        if names.windows(2).any(|w| w[0].as_bytes() >= w[1].as_bytes()) {
            return form("the names of an enum are not sorted, or one comes twice");
        }
        return Ok(Node::Enum(Labels::Names(names)));
    }
    let mut numbered: Vec<(i64, String)> = Vec::with_capacity(items.len());
    for i in items {
        let Some([n, name]) = i.as_array().map(Vec::as_slice) else {
            return form("a numbered value is [number, name]");
        };
        let (Some(n), Some(name)) = (n.as_i64(), name.as_str()) else {
            return form("a numbered value is [number, name]");
        };
        if numbered.last().is_some_and(|l| l.0 >= n) {
            return form("the numbers of an enum are not sorted, or one comes twice");
        }
        numbered.push((n, name.to_owned()));
    }
    Ok(Node::Enum(Labels::Numbered(numbered)))
}
