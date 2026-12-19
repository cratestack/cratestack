//! The fields of a struct in wire order, cut down to a selection.

use crate::shape::{Node, Shape};
use crate::value::Selection;

pub(crate) struct Member<'s, 'x> {
    pub name: &'s str,
    pub node: &'s Node,
    pub sel: Option<&'x Selection>,
}

/// The members of a struct, a model row, or a relation to one.
///
/// Without a selection, or for a plain struct, these are the fields, and the
/// selection (if any) goes on into each of them: it belongs to the model
/// further down, as in `Page` or `ModelEvent`. For a model row with a
/// selection they are the selected fields, then the included relations, each
/// with its own selection. A selection that does not fit the struct selects
/// nothing from the missing part instead of failing.
pub(crate) fn members<'s, 'x>(
    shape: &'s Shape,
    node: &Node,
    sel: Option<&'x Selection>,
) -> Vec<Member<'s, 'x>> {
    let index = match node {
        Node::Struct(i) | Node::Model(i) | Node::One(i) | Node::Many(i) => *i,
        _ => return Vec::new(),
    };
    let Some(def) = shape.def(index) else {
        return Vec::new();
    };
    let model = !matches!(node, Node::Struct(_));
    let Some(sel) = sel.filter(|_| model) else {
        return def
            .fields
            .iter()
            .map(|(name, node)| Member { name, node, sel })
            .collect();
    };
    let chosen = |at: usize| sel.fields.get(at).copied().unwrap_or(false);
    let fields = def.fields.iter().enumerate().filter(|(at, _)| chosen(*at));
    let relations = def
        .relations
        .iter()
        .enumerate()
        .filter_map(|(at, (name, node))| {
            let inner = sel.include.get(at)?.as_ref()?;
            Some(Member {
                name,
                node,
                sel: Some(inner),
            })
        });
    fields
        .map(|(_, (name, node))| Member {
            name,
            node,
            sel: None,
        })
        .chain(relations)
        .collect()
}

/// The struct a relation leads to, through its `apart` if it has one.
pub(crate) fn relation_target(node: &Node) -> Option<usize> {
    match node {
        Node::One(i) | Node::Many(i) => Some(*i),
        Node::Apart(inner) => relation_target(inner),
        _ => None,
    }
}
