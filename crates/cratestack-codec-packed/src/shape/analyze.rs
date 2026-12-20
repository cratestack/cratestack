//! What the reader and writer find in a shape instead of being told: the row
//! a selection starts with, the list `include_fields`, and where something
//! that is never shared stands.

use super::{Kind, Node, StructDef};
use crate::error::ShapeError;

pub(super) struct Derived {
    pub pair: Option<(usize, usize)>,
    pub model_row: Option<usize>,
    pub apart_in: Vec<bool>,
    pub answer: Node,
    pub item: Node,
}

pub(super) fn run(
    key: &str,
    kind: Kind,
    selectable: bool,
    request: Option<&Node>,
    response: &Node,
    structs: &[StructDef],
) -> Result<Derived, ShapeError> {
    super::rules::check(key, request, response, structs)?;
    let model_row = find_row(response, structs);
    if selectable && model_row.is_none() {
        return Err(ShapeError::Form(
            "a selectable answer holds no model row".to_owned(),
        ));
    }
    Ok(Derived {
        pair: if key.starts_with("model.") {
            find_pair(request, structs)
        } else {
            None
        },
        model_row,
        apart_in: apart_closure(structs),
        answer: answer_node(kind, response),
        item: item_node(response),
    })
}

/// The `["model",i]` in the answer: the node itself, or inside `apart`,
/// `list`, `opt`, or a field of a struct such as `Page` or `ModelEvent`.
fn find_row(response: &Node, structs: &[StructDef]) -> Option<usize> {
    let mut seen = vec![false; structs.len()];
    let mut todo = vec![response];
    while let Some(n) = todo.pop() {
        match n {
            Node::Model(i) => return Some(*i),
            Node::Opt(i) | Node::List(i) | Node::Patch(i) | Node::Apart(i) => todo.push(i),
            Node::Struct(i) if !seen[*i] => {
                seen[*i] = true;
                todo.extend(structs[*i].fields.iter().rev().map(|(_, n)| n));
            }
            _ => {}
        }
    }
    None
}

/// The struct of the items of `include_fields` in the request, and where
/// `relation` stands in it. Its relations must come in ascending order.
fn find_pair(request: Option<&Node>, structs: &[StructDef]) -> Option<(usize, usize)> {
    let Some(Node::Struct(r)) = request else {
        return None;
    };
    let (_, list) = structs[*r]
        .fields
        .iter()
        .find(|(n, _)| n == "include_fields")?;
    let Node::List(inner) = list else { return None };
    let Node::Struct(p) = **inner else {
        return None;
    };
    let at = structs[p]
        .fields
        .iter()
        .position(|(n, _)| n == "relation")?;
    Some((p, at))
}

fn node_holds(n: &Node, apart_in: &[bool]) -> bool {
    match n {
        Node::Apart(_) => true,
        Node::Opt(i) | Node::List(i) | Node::Patch(i) => node_holds(i, apart_in),
        Node::Struct(i) | Node::Model(i) | Node::One(i) | Node::Many(i) => apart_in[*i],
        _ => false,
    }
}

/// For each struct: whether something `apart` stands anywhere in the fields
/// it writes, at any depth. A type that holds itself is looked at once, so
/// this is reachability; it is the answer for a run
/// without a selection.
fn apart_closure(structs: &[StructDef]) -> Vec<bool> {
    let mut holds = vec![false; structs.len()];
    loop {
        let mut changed = false;
        for (i, s) in structs.iter().enumerate() {
            if !holds[i] && s.fields.iter().any(|(_, n)| node_holds(n, &holds)) {
                holds[i] = true;
                changed = true;
            }
        }
        if !changed {
            return holds;
        }
    }
}

// The two nodes below are built once for a shape, and a read or a write only borrows
// them; the clones copy a node of a few words.

fn answer_node(kind: Kind, response: &Node) -> Node {
    match kind {
        // nosemgrep: rust-clone-without-reason -- once for the shape, not for each message
        Kind::Stream => Node::List(Box::new(response.clone())),
        // nosemgrep: rust-clone-without-reason -- once for the shape, not for each message
        _ => response.clone(),
    }
}

fn item_node(response: &Node) -> Node {
    match response {
        Node::Apart(inner) => match &**inner {
            // nosemgrep: rust-clone-without-reason -- once for the shape, not for each message
            Node::List(item) => Node::Apart(item.clone()),
            // nosemgrep: rust-clone-without-reason -- once for the shape, not for each message
            other => Node::Apart(Box::new(other.clone())),
        },
        // nosemgrep: rust-clone-without-reason -- once for the shape, not for each message
        Node::List(item) => (**item).clone(),
        // nosemgrep: rust-clone-without-reason -- once for the shape, not for each message
        other => other.clone(),
    }
}
