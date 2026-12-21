use std::cell::Cell;

use super::WALKED;
use crate::{Limits, Selection, Shape, Value, read_answer, write_answer};

/// `model Cat { id Int; kids Cat[]; pals Cat[] }`, answered as a list of cats.
fn cats() -> Shape {
    Shape::from_canonical(
        r#"{"key":"GET /cats","kind":"unary","request":null,"response":["list",["model",0]],"selectable":true,"structs":[[[["id","Int"]],[["kids",["many",0]],["pals",["many",0]]]]]}"#,
    )
    .expect("a shape")
}

fn tree(depth: u32) -> Selection {
    let below = |on: bool| (on && depth > 0).then(|| tree(depth - 1));
    Selection {
        fields: vec![false],
        include: vec![below(true), below(true)],
    }
}

fn nodes(depth: u32) -> usize {
    (1usize << (depth + 1)) - 1
}

/// Three kids for the first relation at each level: many lists of more than one row.
fn row(sel: &Selection) -> Value {
    let mut included = sel.include.iter().flatten();
    let kids = included
        .next()
        .map(|sub| Value::List((0..3).map(|_| row(sub)).collect()));
    let rest = included.map(|_| Value::List(vec![]));
    Value::Struct(kids.into_iter().chain(rest).collect())
}

fn walked() -> usize {
    WALKED.with(Cell::get)
}

#[test]
fn each_node_of_a_selection_is_walked_once_however_many_lists_ask() {
    let (s, depth) = (cats(), 5);
    let sel = tree(depth);
    let rows = Value::List((0..20).map(|_| row(&sel)).collect());
    WALKED.with(|w| w.set(0));
    let bytes = write_answer(&s, Some(&sel), &rows, &Limits::default()).expect("write");
    let wrote = walked();
    WALKED.with(|w| w.set(0));
    let read = read_answer(&s, &bytes, &Limits::default()).expect("read");
    assert_eq!(read.1, rows);
    // 20 rows and 3 kids each, in lists that all ask: a walk for each list would be thousands.
    assert!(
        wrote <= nodes(depth),
        "the writer walked {wrote} nodes of {}",
        nodes(depth)
    );
    assert!(
        walked() <= nodes(depth),
        "the reader walked {} nodes of {}",
        walked(),
        nodes(depth)
    );
    assert!(walked() > 0 && wrote > 0, "the walk is counted");
}
