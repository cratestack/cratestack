//! Section 6: whether something that is never shared stands anywhere in what
//! a node writes. A column that holds one has no bit for equal values, and
//! neither has any column around it, so the size of an answer cannot say
//! whether two values are equal.

use crate::members::members;
use crate::shape::{Node, Shape};
use crate::value::Selection;

/// Whether something `apart` stands in what `node` writes, cut down to `sel`.
pub(crate) fn holds(shape: &Shape, node: &Node, sel: Option<&Selection>) -> bool {
    holds_in(shape, node, sel, &mut Vec::new())
}

/// `path` holds the structs that are being looked at, so a type that holds
/// itself is looked at once. Without a selection the answer is precomputed.
fn holds_in(shape: &Shape, node: &Node, sel: Option<&Selection>, path: &mut Vec<usize>) -> bool {
    match node {
        Node::Apart(_) => true,
        Node::Opt(i) | Node::List(i) | Node::Patch(i) => holds_in(shape, i, sel, path),
        Node::Struct(i) | Node::Model(i) | Node::One(i) | Node::Many(i) => {
            let Some(sel) = sel else {
                return shape.apart_in(*i);
            };
            let plain = matches!(node, Node::Struct(_));
            if plain && path.contains(i) {
                return false;
            }
            let row = members(shape, node, Some(sel));
            if !plain {
                // A model row starts a selection of its own: nothing above it is on the path.
                return row
                    .iter()
                    .any(|m| holds_in(shape, m.node, m.sel, &mut Vec::new()));
            }
            path.push(*i);
            let found = row.iter().any(|m| holds_in(shape, m.node, m.sel, path));
            path.pop();
            found
        }
        _ => false,
    }
}
