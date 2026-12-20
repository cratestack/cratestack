//! Canonical JSON to [`Shape`]. Anything that is not the one spelling that
//! `emit` writes is refused, so a digest names exactly one text.

use serde_json::Value as J;

use super::analyze;
use super::emit::{self, Parts};
use super::nodes::{Cx, form, node, relation_inside};
use super::{Kind, Node, Shape, StructDef};
use crate::digest;
use crate::error::ShapeError;

pub(super) fn shape(text: &str) -> Result<Shape, ShapeError> {
    let root: J = serde_json::from_str(text).map_err(|e| ShapeError::Json(format!("{e}")))?;
    let Some(obj) = root.as_object() else {
        return form("the shape is not an object");
    };
    const KEYS: [&str; 7] = [
        "key",
        "kind",
        "request",
        "response",
        "selectable",
        "structs",
        "unreviewed",
    ];
    if obj.keys().any(|k| !KEYS.contains(&k.as_str())) {
        return form("an unknown key");
    }
    let get = |k: &str| {
        obj.get(k)
            .map_or_else(|| form(&format!("{k} is missing")), Ok)
    };
    let key = get("key")?
        .as_str()
        .map_or_else(|| form("key is no text"), Ok)?
        .to_owned();
    let kind = kind(get("kind")?)?;
    let Some(selectable) = get("selectable")?.as_bool() else {
        return form("selectable");
    };
    let Some(raw_structs) = get("structs")?.as_array() else {
        return form("structs");
    };
    let mut cx = Cx {
        structs: raw_structs.len(),
        open: 0,
    };
    let request = match get("request")? {
        J::Null => None,
        v => Some(node(&mut cx, v, 0)?),
    };
    if matches!(request, Some(Node::Apart(_))) {
        // A request is neither a field nor an answer.
        return form("an apart stands only outermost, around a whole field or the whole answer");
    }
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
    let derived = analyze::run(
        &key,
        kind,
        selectable,
        request.as_ref(),
        &response,
        &structs,
    )?;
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
        answer: derived.answer,
        item: derived.item,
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
    let Some(items) = v.as_array() else {
        return form("unreviewed");
    };
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for i in items {
        let Some(s) = i.as_str() else {
            return form("unreviewed holds no text");
        };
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
    let Some(items) = v.as_array() else {
        return form("fields are a list");
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some([name, n]) = item.as_array().map(Vec::as_slice) else {
            return form("a field is [name, node]");
        };
        let Some(name) = name.as_str() else {
            return form("a field name is text");
        };
        out.push((name.to_owned(), node(cx, n, 0)?));
    }
    Ok(out)
}
