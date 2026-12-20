//! The walk visits each struct once, so the work is the size of the shape and
//! not the number of paths through it (a walk that forgot where it had been took
//! 29 seconds for ten models that point at each other). Counted in steps, not
//! seconds.

use super::super::node::{Node, Parts, Struct};
use super::list_at;

fn parts(response: Node, structs: Vec<Struct>) -> Parts {
    Parts {
        key: "k".into(),
        kind: "unary".into(),
        request: None,
        response,
        selectable: false,
        structs,
        unreviewed: Vec::new(),
    }
}

fn plain(name: &str) -> Struct {
    Struct {
        fields: vec![(name.into(), Node::Scalar("String"))],
        relations: Vec::new(),
    }
}

/// `n` structs that each point at every other one, and no list anywhere.
fn tangle(n: usize) -> Parts {
    let structs = (0..n)
        .map(|i| Struct {
            fields: vec![("id".into(), Node::Scalar("Int"))],
            relations: (0..n)
                .filter(|j| *j != i)
                .map(|j| (format!("r{j}"), Node::One(j)))
                .collect(),
        })
        .collect();
    parts(Node::Model(0), structs)
}

#[test]
fn a_tangle_of_models_is_visited_once_each() {
    for n in [3, 6, 9, 11] {
        let (found, steps) = list_at(&tangle(n));
        assert_eq!(found, None);
        assert_eq!(steps, n, "{n} structs, each visited once");
    }
}

#[test]
fn a_chain_is_visited_once_each_and_the_list_at_its_end_is_found_with_its_path() {
    let n = 24;
    let mut structs: Vec<Struct> = (0..n)
        .map(|i| Struct {
            fields: Vec::new(),
            relations: vec![(format!("next{i}"), Node::One(i + 1))],
        })
        .collect();
    structs[n - 1] = Struct {
        fields: vec![("tail".into(), Node::List(Box::new(Node::Struct(0))))],
        relations: Vec::new(),
    };
    let (found, steps) = list_at(&parts(Node::Model(0), structs));
    assert_eq!(steps, n);
    let path: Vec<String> = (0..n - 1)
        .map(|i| format!("next{i}"))
        .chain(["tail".to_owned()])
        .collect();
    assert_eq!(found, Some(path.join(".")));
}

#[test]
fn what_counts_as_a_list() {
    // The answer is a list, of plain values too: the empty path.
    let top = parts(Node::List(Box::new(Node::Scalar("String"))), Vec::new());
    assert_eq!(list_at(&top).0, Some(String::new()));
    // A list of plain values inside an answer has no bits for equal values.
    let tags = Struct {
        fields: vec![("tags".into(), Node::List(Box::new(Node::Scalar("String"))))],
        relations: Vec::new(),
    };
    assert_eq!(list_at(&parts(Node::Struct(0), vec![tags])).0, None);
    // A list of structs behind an optional field, and a to-many relation.
    let holder = Struct {
        fields: vec![("inner".into(), Node::Opt(Box::new(Node::Struct(1))))],
        relations: Vec::new(),
    };
    let inner = Struct {
        fields: vec![(
            "bs".into(),
            Node::Opt(Box::new(Node::List(Box::new(Node::Struct(2))))),
        )],
        relations: Vec::new(),
    };
    let found = list_at(&parts(Node::Struct(0), vec![holder, inner, plain("label")]));
    assert_eq!(found.0, Some("inner.bs".to_owned()));
    let many = Struct {
        fields: Vec::new(),
        relations: vec![("comments".into(), Node::Many(1))],
    };
    assert_eq!(
        list_at(&parts(Node::Model(0), vec![many, plain("x")])).0,
        Some("comments".to_owned())
    );
}

/// `apart` (`@no_share`) says how a field stands, not whether it is a list: a
/// list behind it, and behind an optional, a patch, or all three, is found.
#[test]
fn a_list_behind_apart_and_the_other_wrappers_is_found() {
    for wrap in [
        (|n| Node::Apart(Box::new(n))) as fn(Node) -> Node,
        |n| Node::Opt(Box::new(n)),
        |n| Node::Patch(Box::new(n)),
        |n| Node::Apart(Box::new(Node::Opt(Box::new(n)))),
    ] {
        let field = Struct {
            fields: vec![("bs".into(), wrap(Node::List(Box::new(Node::Struct(1)))))],
            relations: Vec::new(),
        };
        let found = list_at(&parts(Node::Struct(0), vec![field, plain("x")]));
        assert_eq!(found.0, Some("bs".to_owned()));
    }
}
