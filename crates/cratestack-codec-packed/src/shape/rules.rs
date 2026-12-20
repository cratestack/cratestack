//! What a canonical text must obey besides its spelling, so that one shape has
//! one text and one digest.

use super::{Node, StructDef};
use crate::error::ShapeError;

fn bad<T>(why: &str) -> Result<T, ShapeError> {
    Err(ShapeError::Form(why.to_owned()))
}

/// Names in ascending order of their UTF-8 bytes, none twice.
fn ascending(items: &[(String, Node)]) -> bool {
    items
        .windows(2)
        .all(|w| w[0].0.as_bytes() < w[1].0.as_bytes())
}

pub(super) fn check(
    key: &str,
    request: Option<&Node>,
    response: &Node,
    structs: &[StructDef],
) -> Result<(), ShapeError> {
    // Only the arguments of a procedure keep their own order.
    let own_order =
        request.is_some() && (key.contains("/$procs/") || key.starts_with("procedure."));
    for (i, s) in structs.iter().enumerate() {
        let mut names: Vec<&str> = s
            .fields
            .iter()
            .chain(&s.relations)
            .map(|(n, _)| n.as_str())
            .collect();
        names.sort_unstable();
        if names.windows(2).any(|w| w[0] == w[1]) {
            return bad("two fields of a struct have one name");
        }
        if !ascending(&s.relations) || (!(i == 0 && own_order) && !ascending(&s.fields)) {
            return bad("the fields of a struct are not in ascending order");
        }
    }
    if met(request, response, structs) {
        return Ok(());
    }
    bad("the structs are not numbered in the order of the walk, or one is never met")
}

/// The walk from the request, then the response, depth first, fields and then
/// relations, numbers a struct when it first meets it. The numbers of the text
/// must be those, and every struct must be met. Done with a stack, so that a
/// long chain of structs costs no recursion.
fn met(request: Option<&Node>, response: &Node, structs: &[StructDef]) -> bool {
    let mut next = 0usize;
    let mut seen = vec![false; structs.len()];
    let mut todo: Vec<&Node> = vec![response];
    todo.extend(request);
    while let Some(n) = todo.pop() {
        match n {
            Node::Opt(i) | Node::List(i) | Node::Patch(i) | Node::Apart(i) => todo.push(i),
            Node::Struct(i) | Node::Model(i) | Node::One(i) | Node::Many(i) if !seen[*i] => {
                if *i != next {
                    return false;
                }
                seen[*i] = true;
                next += 1;
                let s = &structs[*i];
                todo.extend(s.fields.iter().chain(&s.relations).rev().map(|(_, n)| n));
            }
            _ => {}
        }
    }
    next == structs.len()
}
