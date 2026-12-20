//! One rule for the numbers of the structs: the order in which a walk from the
//! request, then the response, meets them. Depth first; inside a struct the
//! fields in order, then the relations in order. A struct that the walk never
//! meets is gone.

use std::collections::HashMap;

use super::node::{Node, Parts, Struct};

fn walk(node: &Node, structs: &[Struct], new: &mut HashMap<usize, usize>, order: &mut Vec<usize>) {
    // A stack and not a recursion: a type may hold itself.
    let mut todo = vec![node];
    while let Some(n) = todo.pop() {
        match n {
            Node::Opt(i) | Node::List(i) | Node::Patch(i) | Node::Apart(i) => todo.push(i),
            Node::Struct(i) | Node::Model(i) | Node::One(i) | Node::Many(i) => {
                if new.contains_key(i) {
                    continue;
                }
                new.insert(*i, order.len());
                order.push(*i);
                let s = &structs[*i];
                todo.extend(s.fields.iter().chain(&s.relations).rev().map(|(_, n)| n));
            }
            _ => {}
        }
    }
}

pub(super) fn renumber(mut p: Parts) -> Parts {
    let (mut new, mut order) = (HashMap::new(), Vec::new());
    if let Some(r) = &p.request {
        walk(r, &p.structs, &mut new, &mut order);
    }
    walk(&p.response, &p.structs, &mut new, &mut order);
    let map = |i: usize| new.get(&i).copied().unwrap_or(0);
    let moved = |items: &[(String, Node)]| -> Vec<(String, Node)> {
        items
            .iter()
            .map(|(n, t)| (n.clone(), t.moved(&map)))
            .collect()
    };
    let structs: Vec<Struct> = order
        .iter()
        .map(|i| Struct {
            fields: moved(&p.structs[*i].fields),
            relations: moved(&p.structs[*i].relations),
        })
        .collect();
    p.request = p.request.map(|r| r.moved(&map));
    p.response = p.response.moved(&map);
    p.structs = structs;
    p
}
