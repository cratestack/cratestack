//! Canonical JSON to [`Shape`]. Anything that is not the one spelling that
//! `emit` writes is refused, so a digest names exactly one text.

use serde_json::Value as J;

use super::analyze;
use super::emit::{self, Parts};
use super::{Kind, Labels, Node, Scalar, Shape, StructDef};
use crate::digest;
use crate::error::ShapeError;

/// Wrappers inside each other. A real field has at most four (`opt`, `list`,
/// `patch`, `apart`); the limit keeps every walk of a node short.
const MAX_WRAP: usize = 16;

fn form<T>(what: &str) -> Result<T, ShapeError> {
    Err(ShapeError::Form(what.to_owned()))
}

struct Cx {
    structs: usize,
    open: usize,
}

pub(super) fn shape(text: &str) -> Result<Shape, ShapeError> {
    let root: J = serde_json::from_str(text).map_err(|e| ShapeError::Json(e.to_string()))?;
    let Some(obj) = root.as_object() else { return form("the shape is not an object") };
    const KEYS: [&str; 7] =
        ["key", "kind", "request", "response", "selectable", "structs", "unreviewed"];
    if obj.keys().any(|k| !KEYS.contains(&k.as_str())) {
        return form("an unknown key");
    }
    let get = |k: &str| obj.get(k).map_or_else(|| form(&format!("{k} is missing")), Ok);
    let key = get("key")?.as_str().map_or_else(|| form("key is no text"), Ok)?.to_owned();
    let kind = kind(get("kind")?)?;
    let Some(selectable) = get("selectable")?.as_bool() else { return form("selectable") };
    let Some(raw_structs) = get("structs")?.as_array() else { return form("structs") };
    let mut cx = Cx { structs: raw_structs.len(), open: 0 };
    let request = match get("request")? {
        J::Null => None,
        v => Some(node(&mut cx, v, 0)?),
    };
    let response = node(&mut cx, get("response")?, 0)?;
    let mut structs = Vec::with_capacity(raw_structs.len());
    for s in raw_structs {
        structs.push(struct_def(&mut cx, s)?);
    }
    let unreviewed = unreviewed(obj.get("unreviewed"))?;
    for n in request.iter().chain([&response]) {
        if relation_inside(n) {
            return form("a relation outside the relations of a struct");
        }
    }
    let derived = analyze::run(&key, selectable, request.as_ref(), &response, &structs)?;
    let parts = Parts {
        key: &key,
        kind,
        request: request.as_ref(),
        response: &response,
        selectable,
        structs: &structs,
        unreviewed: &unreviewed,
    };
    let canonical = emit::canonical(&parts);
    if canonical != text {
        return Err(ShapeError::NotCanonical);
    }
    let digest = digest::shape_digest(&canonical);
    Ok(Shape {
        key,
        kind,
        request,
        response,
        selectable,
        structs,
        unreviewed,
        canonical,
        digest,
        open_count: cx.open,
        known: None,
        pair: derived.pair,
        model_row: derived.model_row,
        apart_in: derived.apart_in,
    })
}

fn kind(v: &J) -> Result<Kind, ShapeError> {
    Ok(match v.as_str() {
        Some("unary") => Kind::Unary,
        Some("sequence") => Kind::Sequence,
        Some("stream") => Kind::Stream,
        Some("subscription") => Kind::Subscription,
        Some("subscription-unsigned") => Kind::SubscriptionUnsigned,
        _ => return form("an unknown kind"),
    })
}

fn unreviewed(v: Option<&J>) -> Result<Vec<String>, ShapeError> {
    let Some(v) = v else { return Ok(Vec::new()) };
    let Some(items) = v.as_array() else { return form("unreviewed") };
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for i in items {
        let Some(s) = i.as_str() else { return form("unreviewed holds no text") };
        if out.last().is_some_and(|l| l.as_bytes() >= s.as_bytes()) {
            return form("unreviewed is not sorted, or holds a text twice");
        }
        out.push(s.to_owned());
    }
    Ok(out)
}

fn struct_def(cx: &mut Cx, v: &J) -> Result<StructDef, ShapeError> {
    let Some([fields, relations]) = v.as_array().map(Vec::as_slice) else {
        return form("a struct is [fields, relations]");
    };
    let fields = named(cx, fields)?;
    let relations = named(cx, relations)?;
    if fields.iter().any(|(_, n)| relation_inside(n)) {
        return form("a relation among the fields");
    }
    let one_row = |n: &Node| match n {
        Node::One(_) | Node::Many(_) => true,
        Node::Apart(i) => matches!(**i, Node::One(_) | Node::Many(_)),
        _ => false,
    };
    if !relations.iter().all(|(_, n)| one_row(n)) {
        return form("a relation is `one` or `many`, in `apart` or not");
    }
    Ok(StructDef { fields, relations })
}

fn named(cx: &mut Cx, v: &J) -> Result<Vec<(String, Node)>, ShapeError> {
    let Some(items) = v.as_array() else { return form("fields are a list") };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some([name, n]) = item.as_array().map(Vec::as_slice) else {
            return form("a field is [name, node]");
        };
        let Some(name) = name.as_str() else { return form("a field name is text") };
        out.push((name.to_owned(), node(cx, n, 0)?));
    }
    Ok(out)
}

/// An optional, also in `apart`. Inside another optional, an absent value and
/// a present absent one would both read as null.
fn is_opt(n: &Node) -> bool {
    match n {
        Node::Opt(_) => true,
        Node::Apart(i) => is_opt(i),
        _ => false,
    }
}

fn relation_inside(n: &Node) -> bool {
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

fn node(cx: &mut Cx, v: &J, wrapped: usize) -> Result<Node, ShapeError> {
    if let Some(name) = v.as_str() {
        return scalar(name).map(Node::Scalar).map_or_else(|| form("an unknown scalar"), Ok);
    }
    let Some([head, arg]) = v.as_array().map(Vec::as_slice) else {
        return form("a node is a text or [head, argument]");
    };
    let Some(head) = head.as_str() else { return form("the head of a node is text") };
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
            if head == "opt" && is_opt(&inner) {
                return form("an optional of an optional has two spellings of null");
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
    let Some(items) = arg.as_array() else { return form("the values of an enum") };
    if items.len() > usize::from(u16::MAX) + 1 {
        return form("a closed enum holds at most 65,536 values");
    }
    if items.iter().all(J::is_string) {
        let names: Vec<String> =
            items.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect();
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
