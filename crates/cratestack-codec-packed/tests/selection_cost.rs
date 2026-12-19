//! A selection is part of the message: its bits are paid for before they are
//! read, and what it implies is worked out once for each node of it.

mod support;

use std::time::{Duration, Instant};

use cratestack_codec_packed::{Limits, Selection, Shape, Value, read_answer, write_answer};
use serde_json::{Value as J, json};
use support::build::{Bits, shape};

/// `model Cat { id Int; kids Cat[]; pals Cat[] }`, `GET /cats`, answered as a list of cats.
fn cats() -> Shape {
    shape(
        "GET /cats",
        "unary",
        J::Null,
        json!(["list", ["model", 0]]),
        true,
        json!([[
            [["id", "Int"]],
            [["kids", ["many", 0]], ["pals", ["many", 0]]]
        ]]),
    )
}

/// Both relations included down to `depth`, no field selected.
fn tree(depth: u32) -> Selection {
    let below = |on: bool| (on && depth > 0).then(|| tree(depth - 1));
    Selection {
        fields: vec![false],
        include: vec![below(true), below(true)],
    }
}

fn tree_bits(b: &mut Bits, depth: u32) {
    b.push(false);
    for _ in 0..2 {
        b.push(depth > 0);
        if depth > 0 {
            tree_bits(b, depth - 1);
        }
    }
}

/// The selection `kids -> kids -> tree(depth)`, as the bits of a selection
/// that has no field and only one way down at the top.
fn deep(depth: u32) -> Selection {
    let kid = Selection {
        fields: vec![false],
        include: vec![Some(tree(depth)), None],
    };
    Selection {
        fields: vec![false],
        include: vec![Some(kid), None],
    }
}

fn empty(sel: &Selection) -> Value {
    Value::Struct(
        sel.include
            .iter()
            .flatten()
            .map(|_| Value::List(vec![]))
            .collect(),
    )
}

/// Rows of the tree level: every included relation present and empty.
fn leaf_row(sel: &Selection) -> Value {
    empty(sel)
}

#[test]
fn the_bits_of_a_selection_are_taken_from_the_budget_before_they_are_read() {
    let s = cats();
    let mut b = Bits::default();
    b.push(true); // a selection follows
    tree_bits(&mut b, 3); // 15 nodes of 3 values each
    b.push(false); // the list of cats is empty
    let few = Limits {
        answer_values: 10,
        ..Limits::default()
    };
    let e = read_answer(&s, &b.bytes, &few).expect_err("45 values do not fit in 10");
    assert_eq!(e.status, 413, "{e}");
    let enough = Limits {
        answer_values: 45,
        ..Limits::default()
    };
    assert!(read_answer(&s, &b.bytes, &enough).is_ok());
    let one_less = Limits {
        answer_values: 44,
        ..Limits::default()
    };
    assert_eq!(
        read_answer(&s, &b.bytes, &one_less)
            .expect_err("one short")
            .status,
        413
    );
}

#[test]
fn a_selection_is_worked_out_once_for_each_node_and_not_once_for_each_list() {
    let s = cats();
    let (depth, rows) = (12, 4000);
    let sel = deep(depth);
    let grand = tree(depth);
    let kid = |i: usize| {
        let items = if i == 0 { 3 } else { 2 };
        Value::Struct(vec![Value::List(
            (0..items).map(|_| leaf_row(&grand)).collect(),
        )])
    };
    let root = Value::Struct(vec![Value::List((0..rows).map(kid).collect())]);
    let answer = Value::List(vec![root.clone(), root]);
    let started = Instant::now();
    let bytes = write_answer(
        &s,
        Some(&sel),
        &answer,
        &cratestack_codec_packed::Limits::default(),
    )
    .expect("write");
    let wrote = started.elapsed();
    let started = Instant::now();
    let (sel2, read) = read_answer(&s, &bytes, &Limits::default()).expect("read");
    let did = started.elapsed();
    assert_eq!((sel2.as_ref(), &read), (Some(&sel), &answer));
    let limit = Duration::from_secs(3);
    assert!(
        wrote < limit,
        "writing took {wrote:?} for {} bytes",
        bytes.len()
    );
    assert!(
        did < limit,
        "reading took {did:?} for {} bytes",
        bytes.len()
    );
}

#[test]
fn the_writer_pays_for_a_selection_as_the_reader_does() {
    let s = cats();
    let sel = tree(3); // 15 nodes of 3 values each
    let empty_list = Value::List(vec![]);
    let with = |b: u64| Limits {
        answer_values: b,
        ..Limits::default()
    };
    let bytes = write_answer(&s, Some(&sel), &empty_list, &with(45)).expect("45 values");
    assert_eq!(
        read_answer(&s, &bytes, &with(45)).map(|r| r.1),
        Ok(empty_list.clone())
    );
    assert!(write_answer(&s, Some(&sel), &empty_list, &with(44)).is_err());
    assert!(read_answer(&s, &bytes, &with(44)).is_err());
}
