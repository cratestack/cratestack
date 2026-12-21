//! Whether something that is never shared stands anywhere in what a node
//! writes. A column that holds one has no bit for equal values, and neither
//! has any column around it, so the size of an answer cannot say whether two
//! values are equal.

use std::collections::HashMap;

use crate::members::members;
use crate::shape::{Node, Shape};
use crate::value::Selection;

#[cfg(test)]
thread_local! {
    /// How many nodes of a selection were walked: once for each of them, however
    /// many lists of rows ask. Counted in steps, so that a test does not depend on
    /// how fast the machine is or how the crate was built.
    static WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests;

/// What was worked out for the nodes of one selection. The key is where the
/// node of the shape and the node of the selection stand, which stay put
/// while one answer is read or written; clear it between two answers.
pub(crate) type Cache = HashMap<(usize, usize), bool>;

/// Whether something `apart` stands in what `node` writes, cut down to `sel`.
pub(crate) fn holds(
    shape: &Shape,
    node: &Node,
    sel: Option<&Selection>,
    cache: &mut Cache,
) -> bool {
    holds_in(shape, node, sel, &mut Vec::new(), cache)
}

/// `path` holds the structs that are being looked at, so a type that holds
/// itself is looked at once. Without a selection the answer is precomputed.
/// With one, the answer for a model row does not depend on what stands above
/// it, so it is kept: each node of a selection is walked once, however many
/// lists of rows come to ask.
fn holds_in(
    shape: &Shape,
    node: &Node,
    sel: Option<&Selection>,
    path: &mut Vec<usize>,
    cache: &mut Cache,
) -> bool {
    match node {
        Node::Apart(_) => true,
        Node::Opt(i) | Node::List(i) | Node::Patch(i) => holds_in(shape, i, sel, path, cache),
        Node::Struct(i) | Node::Model(i) | Node::One(i) | Node::Many(i) => {
            let Some(sel) = sel else {
                return shape.apart_in(*i);
            };
            if matches!(node, Node::Struct(_)) {
                if path.contains(i) {
                    return false;
                }
                path.push(*i);
                let found = members(shape, node, Some(sel))
                    .iter()
                    .any(|m| holds_in(shape, m.node, m.sel, path, cache));
                path.pop();
                return found;
            }
            let key = (
                std::ptr::from_ref(node) as usize,
                std::ptr::from_ref(sel) as usize,
            );
            if let Some(known) = cache.get(&key) {
                return *known;
            }
            #[cfg(test)]
            WALKED.with(|w| w.set(w.get() + 1));
            // A model row starts a selection of its own: nothing above it is on the path.
            let found = members(shape, node, Some(sel))
                .iter()
                .any(|m| holds_in(shape, m.node, m.sel, &mut Vec::new(), cache));
            cache.insert(key, found);
            found
        }
        _ => false,
    }
}
