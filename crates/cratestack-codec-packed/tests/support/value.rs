//! A JSON value of an entry to a `Value`, by the shape.

use cratestack_codec_packed::{Decimal, Kind, Labels, Node, Scalar, Selection, Shape, Value};
use serde_json::Value as J;

use super::json;

/// The node of an answer read as one body: a `@stream` names its item, so the
/// whole answer is the list of them.
pub fn answer_node(shape: &Shape) -> Node {
    match shape.kind() {
        Kind::Stream => Node::List(Box::new(shape.response().clone())),
        _ => shape.response().clone(),
    }
}

/// What a block carries: one item.
pub fn item_node(shape: &Shape) -> Node {
    match shape.response() {
        Node::Apart(i) => match &**i {
            Node::List(item) => Node::Apart(item.clone()),
            other => Node::Apart(Box::new(other.clone())),
        },
        Node::List(item) => (**item).clone(),
        other => other.clone(),
    }
}

fn target(node: &Node) -> usize {
    match node {
        Node::One(i) | Node::Many(i) => *i,
        Node::Apart(i) => target(i),
        _ => panic!("not a relation"),
    }
}

/// `{"fields": [names], "include": {relation: selection}}` of the model that
/// is struct `row`, by position.
pub fn selection(shape: &Shape, row: usize, j: &J) -> Selection {
    let def = &shape.structs()[row];
    let names: Vec<&str> = j["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .map(|x| x.as_str().expect("name"))
        .collect();
    Selection {
        fields: def
            .fields
            .iter()
            .map(|(n, _)| names.contains(&n.as_str()))
            .collect(),
        include: def
            .relations
            .iter()
            .map(|(n, node)| {
                j["include"]
                    .get(n)
                    .map(|s| selection(shape, target(node), s))
            })
            .collect(),
    }
}

pub fn root_selection(shape: &Shape, entry: &J) -> Option<Selection> {
    let row = shape.selection_root().expect("a selectable shape");
    entry.get("selection").map(|s| selection(shape, row, s))
}

fn members<'a>(
    shape: &'a Shape,
    node: &Node,
    sel: Option<&'a Selection>,
) -> Vec<(&'a str, &'a Node, Option<&'a Selection>)> {
    let (Node::Struct(i) | Node::Model(i) | Node::One(i) | Node::Many(i)) = node else {
        panic!("not a struct")
    };
    let def = &shape.structs()[*i];
    match sel.filter(|_| !matches!(node, Node::Struct(_))) {
        None => def
            .fields
            .iter()
            .map(|(n, t)| (n.as_str(), t, sel))
            .collect(),
        Some(s) => {
            let fields = def
                .fields
                .iter()
                .enumerate()
                .filter(|(at, _)| s.fields[*at])
                .map(|(_, (n, t))| (n.as_str(), t, None));
            let relations = def.relations.iter().enumerate().filter_map(|(at, (n, t))| {
                s.include[at].as_ref().map(|sub| (n.as_str(), t, Some(sub)))
            });
            fields.chain(relations).collect()
        }
    }
}

pub fn to_value(shape: &Shape, node: &Node, j: &J, sel: Option<&Selection>) -> Value {
    match node {
        Node::Apart(i) => to_value(shape, i, j, sel),
        Node::Opt(i) => {
            if j.is_null() {
                Value::Null
            } else {
                to_value(shape, i, j, sel)
            }
        }
        Node::One(i) => {
            if j.is_null() {
                Value::Null
            } else {
                to_value(shape, &Node::Model(*i), j, sel)
            }
        }
        Node::Patch(i) => match &**i {
            _ if j.as_str() == Some("(untouched)") => Value::Untouched,
            Node::Opt(_) if j.is_null() => Value::Null,
            Node::Opt(x) => to_value(shape, x, j, sel),
            _ => to_value(shape, i, j, sel),
        },
        Node::List(i) => Value::List(
            j.as_array()
                .expect("a list")
                .iter()
                .map(|x| to_value(shape, i, x, sel))
                .collect(),
        ),
        Node::Many(i) => Value::List(
            j.as_array()
                .expect("a list")
                .iter()
                .map(|x| to_value(shape, &Node::Model(*i), x, sel))
                .collect(),
        ),
        Node::Struct(_) | Node::Model(_) => Value::Struct(
            members(shape, node, sel)
                .into_iter()
                .map(|(name, t, inner)| match j.get(name) {
                    Some(x) => to_value(shape, t, x, inner),
                    None => panic!("the value has no field {name}"),
                })
                .collect(),
        ),
        _ => scalar(node, j),
    }
}

fn scalar(node: &Node, j: &J) -> Value {
    match node {
        Node::Open(_) => Value::Number(j.as_u64().expect("a number") as u16),
        Node::Enum(Labels::Names(names)) => Value::Place(
            names
                .iter()
                .position(|n| Some(n.as_str()) == j.as_str())
                .map_or(u16::MAX, |p| p as u16),
        ),
        Node::Enum(Labels::Numbered(items)) => Value::Place(
            items
                .iter()
                .position(|(n, _)| Some(*n) == j.as_i64())
                .map_or(u16::MAX, |p| p as u16),
        ),
        Node::Vector(_) => Value::Vector(
            j.as_array()
                .expect("a list")
                .iter()
                .map(|x| x.as_f64().expect("a float") as f32)
                .collect(),
        ),
        Node::Int(_) => Value::Int(j.as_i64().expect("an integer")),
        Node::Scalar(s) => match s {
            Scalar::Boolean => Value::Bool(j.as_bool().expect("a Boolean")),
            Scalar::Int | Scalar::BigInt => Value::Int(j.as_i64().expect("an integer")),
            Scalar::Float => Value::Float(j.as_f64().expect("a float")),
            Scalar::Decimal => {
                let (digits, scale) = json::decimal(j.as_str().expect("a Decimal text"));
                Value::Decimal(Decimal { digits, scale })
            }
            Scalar::DateTime => {
                let (seconds, nanos) = json::date_time(j.as_str().expect("a DateTime text"));
                Value::DateTime { seconds, nanos }
            }
            Scalar::Uuid => Value::Uuid(json::uuid(j.as_str().expect("a Uuid text"))),
            Scalar::String | Scalar::Cuid => Value::Text(j.as_str().expect("a text").to_owned()),
            Scalar::Bytes | Scalar::Geography | Scalar::Geometry => {
                Value::Bytes(super::hex(j["bytes"].as_str().expect("bytes")))
            }
            Scalar::Json => Value::Json(json::cbor(j, false)),
        },
        other => panic!("not a scalar: {other:?}"),
    }
}
