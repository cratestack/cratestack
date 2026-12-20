//! Where the answer of a shape holds a list: what `cratestack check` asks of a
//! schema that switches packed on (`WireShape::answer_list`).

use super::node::{Node, Parts, Struct};

/// A node without the wrappers that only say how it stands (`opt`, `patch`, `apart`).
fn bare(node: &Node) -> &Node {
    match node {
        Node::Opt(n) | Node::Patch(n) | Node::Apart(n) => bare(n),
        other => other,
    }
}

/// Where the answer of the shape holds a list, for the packed answer that every
/// list asks for: `Some("")` when the answer is itself a list (of anything),
/// `Some("a.b")` when a list of structs, or a to-many relation, stands at the
/// field `b` of the field `a`, `None` when no list stands. A list of plain
/// values inside an answer has no bits for equal values and does not count.
/// Also the number of structs visited: each is visited once, whatever the
/// relations among them (a test holds that, not a clock).
pub(super) fn list_at(p: &Parts) -> (Option<String>, usize) {
    // A `@stream` sends its rows one after the other: its response is the row, and
    // the answer as a whole is a list.
    if p.kind == "stream" || matches!(bare(&p.response), Node::List(_)) {
        return (Some(String::new()), 0);
    }
    let mut walk = ListWalk {
        structs: &p.structs,
        seen: vec![false; p.structs.len()],
        steps: 0,
        path: Vec::new(),
    };
    let found = walk.node(&p.response);
    (found, walk.steps)
}

struct ListWalk<'a> {
    structs: &'a [Struct],
    seen: Vec<bool>,
    steps: usize,
    path: Vec<&'a str>,
}

impl<'a> ListWalk<'a> {
    fn node(&mut self, node: &'a Node) -> Option<String> {
        match bare(node) {
            Node::List(inner) => match bare(inner) {
                Node::Struct(_) | Node::Model(_) | Node::One(_) | Node::Many(_) => {
                    Some(self.path.join("."))
                }
                other => self.node(other),
            },
            Node::Many(_) => Some(self.path.join(".")),
            Node::Struct(i) | Node::Model(i) | Node::One(i) => self.visit(*i),
            _ => None,
        }
    }

    fn visit(&mut self, i: usize) -> Option<String> {
        if std::mem::replace(&mut self.seen[i], true) {
            return None;
        }
        self.steps += 1;
        let structs = self.structs;
        for (name, node) in structs[i].fields.iter().chain(&structs[i].relations) {
            self.path.push(name);
            let found = self.node(node);
            self.path.pop();
            if found.is_some() {
                return found;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
