//! The limits, at their last value and one above.

mod support;

use cratestack_codec_packed::{
    Labels, Limits, Node, Refused, Selection, Shape, Value, read_answer, read_request,
    write_answer, write_request,
};
use serde_json::json;
use support::build::{Bits, one_arg, shape, varint};

fn refused(r: Result<Value, Refused>) -> Refused {
    r.expect_err("the body must be refused")
}

/// `type Node { kids Node[] }`, `procedure f(n: Node): Boolean`: the root is
/// the first struct, and each `Node` one more.
fn node_shape() -> Shape {
    shape(
        "POST /$procs/f",
        "unary",
        json!(["struct", 0]),
        json!("Boolean"),
        false,
        json!([
            [[["n", ["struct", 1]]], []],
            [[["kids", ["list", ["struct", 1]]]], []]
        ]),
    )
}

/// The bytes of `levels` nodes inside each other: a bit byte for eight
/// marks, and a count of 1 after each mark.
fn nested(levels: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for i in 0..levels {
        if i % 8 == 0 {
            let mask = (0..8)
                .filter(|j| i + j + 1 < levels)
                .fold(0u8, |m, j| m | 1 << j);
            out.push(mask);
        }
        if i + 1 < levels {
            out.push(1);
        }
    }
    out
}

fn nested_value(levels: usize) -> Value {
    let mut v = Value::Struct(vec![Value::List(vec![])]);
    for _ in 1..levels {
        v = Value::Struct(vec![Value::List(vec![v])]);
    }
    Value::Struct(vec![v])
}

fn a_hundred_and_twenty_eight_structs_are_read_and_a_hundred_and_twenty_nine_are_not() {
    let s = node_shape();
    let l = Limits::default();
    // The root counts as the first struct: 127 nodes make 128.
    let body = nested(127);
    let v = read_request(&s, &body, &l).expect("128 structs");
    assert_eq!(v, nested_value(127));
    assert_eq!(
        write_request(&s, &v, &cratestack_codec_packed::Limits::default()).expect("write"),
        body
    );
    let e = refused(read_request(&s, &nested(128), &l));
    assert_eq!((e.status, e.code), (400, "invalid_argument"));
    assert!(e.reason.contains("deeper"), "{e}");
    assert!(
        write_request(
            &s,
            &nested_value(128),
            &cratestack_codec_packed::Limits::default()
        )
        .is_err(),
        "the writer refuses 129 structs too"
    );
}

fn a_limit_of_depth_is_the_limit_the_reader_is_given() {
    let s = node_shape();
    let l = Limits::default().with_depth(10);
    assert!(read_request(&s, &nested(9), &l).is_ok());
    assert_eq!(refused(read_request(&s, &nested(10), &l)).status, 400);
}

/// `model Cat { id Int @id; up Cat? }` as `model.Cat.get`: a model that can
/// include itself, so a selection can stand inside itself.
fn cat() -> Shape {
    let request = json!([
        [
            ["computedParams", ["opt", "String"]],
            ["fields", ["opt", ["list", "String"]]],
            ["id", "Int"],
            ["include", ["opt", ["list", "String"]]],
            ["include_fields", ["list", ["struct", 1]]]
        ],
        []
    ]);
    let pair = json!([[["fields", ["list", "String"]], ["relation", "String"]], []]);
    let row = json!([[["id", "Int"]], [["up", ["one", 2]]]]);
    shape(
        "model.Cat.get",
        "unary",
        json!(["struct", 0]),
        json!(["model", 2]),
        true,
        json!([request, pair, row]),
    )
}

fn chain(levels: usize) -> Selection {
    let mut sel = Selection {
        fields: vec![false],
        include: vec![None],
    };
    for _ in 1..levels {
        sel = Selection {
            fields: vec![false],
            include: vec![Some(sel)],
        };
    }
    sel
}

fn chain_value(levels: usize) -> Value {
    let mut v = Value::Struct(vec![]);
    for _ in 1..levels {
        v = Value::Struct(vec![v]);
    }
    v
}

/// The same answer as bits: the mark, two bits for each level (`id` not
/// selected, `up` as asked), then one mark of presence for each level that
/// has a relation.
fn chain_bits(levels: usize) -> Vec<u8> {
    let mut b = Bits::default();
    b.push(true);
    for i in 0..levels {
        b.push(false);
        b.push(i + 1 < levels);
    }
    (1..levels).for_each(|_| b.push(true));
    b.bytes
}

fn a_hundred_and_twenty_eight_selections_are_read_and_a_hundred_and_twenty_nine_are_not() {
    let s = cat();
    let l = Limits::default();
    let body = chain_bits(128);
    assert_eq!(
        write_answer(
            &s,
            Some(&chain(128)),
            &chain_value(128),
            &cratestack_codec_packed::Limits::default()
        )
        .expect("write"),
        body
    );
    let (sel, v) = read_answer(&s, &body, &l).expect("128 selections");
    assert_eq!((sel, v), (Some(chain(128)), chain_value(128)));
    let e = refused(read_answer(&s, &chain_bits(129), &l).map(|r| r.1));
    assert_eq!(e.status, 400);
    assert!(e.reason.contains("selection"), "{e}");
    assert!(
        write_answer(
            &s,
            Some(&chain(129)),
            &chain_value(129),
            &cratestack_codec_packed::Limits::default()
        )
        .is_err()
    );
}

fn a_selection_of_everything_is_refused_and_not_written() {
    let s = cat();
    let all = Selection {
        fields: vec![true],
        include: vec![None],
    };
    assert!(
        write_answer(
            &s,
            Some(&all),
            &Value::Struct(vec![Value::Int(1)]),
            &cratestack_codec_packed::Limits::default()
        )
        .is_err()
    );
    let mut b = Bits::default();
    [true, true, false].into_iter().for_each(|x| b.push(x));
    assert_eq!(
        refused(read_answer(&s, &b.bytes, &Limits::default()).map(|r| r.1)).status,
        400
    );
}

fn ints(n: u64) -> Vec<u8> {
    let mut body = vec![1];
    body.extend(varint(n));
    body.extend(std::iter::repeat_n(0, n as usize));
    body
}

fn the_budget_is_spent_by_items_and_it_runs_out_after_its_last_value() {
    let s = one_arg(json!(["list", "Int"]), vec![]);
    let l = Limits::default();
    // One for the root struct, one for each item: 2^20 values in all.
    let last = (1u64 << 20) - 1;
    assert!(read_request(&s, &ints(last), &l).is_ok());
    let e = refused(read_request(&s, &ints(last + 1), &l));
    assert_eq!((e.status, e.code), (413, "invalid_argument"));
}

fn a_decimal_costs_its_two_and_the_list_item_around_it() {
    let s = one_arg(json!(["list", "Decimal"]), vec![]);
    let l = Limits::default();
    let decimals = |n: u64| {
        let mut body = vec![1];
        body.extend(varint(n));
        body.extend(std::iter::repeat_n(0, 2 * n as usize));
        body
    };
    // 1 + n + 2n = 2^20 at n = 349,525.
    assert!(read_request(&s, &decimals(349_525), &l).is_ok());
    assert_eq!(
        refused(read_request(&s, &decimals(349_526), &l)).status,
        413
    );
}

fn the_budget_of_an_answer_is_larger_than_the_one_of_a_request() {
    let s = shape(
        "POST /$procs/f",
        "sequence",
        json!(["struct", 0]),
        json!(["list", "Int"]),
        false,
        json!([[[], []]]),
    );
    let n = (1u64 << 22) - 1;
    let body = ints(n);
    assert!(read_answer(&s, &body, &Limits::default()).is_ok());
    let l = Limits::default().with_answer_values(1 << 20);
    assert_eq!(
        read_answer(&s, &body, &l).expect_err("too many").status,
        413
    );
}

fn json_body(cbor: &[u8]) -> Vec<u8> {
    let mut body = varint(cbor.len() as u64);
    body.extend_from_slice(cbor);
    body
}

fn json_stands_inside_128_arrays_and_an_empty_one_inside_that_is_allowed() {
    let s = one_arg(json!("Json"), vec![]);
    let l = Limits::default();
    let wrapped = |n: usize, inner: &[u8]| {
        let mut b = vec![0x81; n];
        b.extend_from_slice(inner);
        json_body(&b)
    };
    // 128 arrays, and an empty array as the one inside the last.
    assert!(read_request(&s, &wrapped(128, &[0x80]), &l).is_ok());
    assert_eq!(
        refused(read_request(&s, &wrapped(129, &[0x80]), &l)).status,
        400
    );
    // The 129th array holds something: that something is the one too many.
    assert_eq!(
        refused(read_request(&s, &wrapped(128, &[0x81, 0x01]), &l)).status,
        400
    );
    assert!(read_request(&s, &wrapped(127, &[0x81, 0x01]), &l).is_ok());
}

fn a_closed_enum_with_one_place_takes_no_bit_and_a_byte_after_it_is_refused() {
    let s = one_arg(json!(["enum", ["one"]]), vec![]);
    assert!(
        matches!(&s.structs()[0].fields[0].1, Node::Enum(l) if *l == Labels::Names(vec!["one".into()]))
    );
    let l = Limits::default();
    let v = read_request(&s, &[], &l).expect("an empty body");
    assert_eq!(v, Value::Struct(vec![Value::Place(0)]));
    assert_eq!(
        write_request(&s, &v, &cratestack_codec_packed::Limits::default()).expect("write"),
        Vec::<u8>::new()
    );
    assert_eq!(refused(read_request(&s, &[0], &l)).status, 400);
}

/// `type W { f0 Int? ... f7 Int? }`, `procedure f(x: W[]): Boolean`: every column of
/// every row absent, which costs seven bytes for any number of rows.
fn shared_nulls_of_many_rows_are_counted_for_every_row() {
    let eight: Vec<_> = (0..8)
        .map(|i| json!([format!("f{i}"), ["opt", "Int"]]))
        .collect();
    let s = one_arg(json!(["list", ["struct", 1]]), vec![json!([eight, []])]);
    let nulls = |rows: u64| [vec![0xab], varint(rows), vec![0xaa, 0x00]].concat();
    let l = Limits::default();
    let v = read_request(&s, &nulls(100), &l).expect("a hundred rows");
    assert_eq!(
        write_request(&s, &v, &cratestack_codec_packed::Limits::default()).expect("write"),
        nulls(100)
    );
    // Rows times fields (8) and the rows themselves: 9n + 1 values, and each column pays for its copies.
    for rows in [131_000, 1_000_000, 1 << 30] {
        let e = refused(read_request(&s, &nulls(rows), &l));
        assert_eq!((e.status, e.code), (413, "invalid_argument"), "{rows} rows");
    }
}

/// The status of a count must not depend on the width of `usize`: these gave
/// 400 for a count of 2^33 on a 32-bit target (checked there with node).
fn a_count_beyond_32_bits_is_a_413_or_a_422_whatever_the_width_of_usize() {
    let s = one_arg(json!(["list", "Int"]), vec![]);
    let l = Limits::default();
    let body = [vec![1], varint(1 << 33)].concat();
    assert_eq!(refused(read_request(&s, &body, &l)).status, 413);
    let mut b = vec![1];
    b.extend(s.prefix());
    b.extend(varint(1 << 33));
    b.extend([1, 0]);
    let e = cratestack_codec_packed::read_batch(
        &cratestack_codec_packed::Served::new([s.clone()]).expect("a set"),
        &b,
        cratestack_codec_packed::Signature::Verified,
        &|_| false,
        &l,
    )
    .expect_err("too many calls");
    assert_eq!(e.status, 422);
}

fn the_writer_refuses_what_the_reader_would_refuse() {
    let s = one_arg(json!(["list", "Int"]), vec![]);
    let items = |n: usize| Value::Struct(vec![Value::List(vec![Value::Int(0); n])]);
    assert!(
        write_request(
            &s,
            &items((1 << 20) - 1),
            &cratestack_codec_packed::Limits::default()
        )
        .is_ok()
    );
    let e = write_request(
        &s,
        &items(1 << 20),
        &cratestack_codec_packed::Limits::default(),
    )
    .expect_err("one value too many for a request");
    assert!(e.reason.contains("limit"), "{e}");
    let block = shape(
        "POST /$procs/f",
        "sequence",
        json!(["struct", 0]),
        json!(["list", "Int"]),
        false,
        json!([[[], []]]),
    );
    let rows = vec![Value::Int(0); (1 << 20) + 1];
    assert!(
        cratestack_codec_packed::write_block(
            &block,
            None,
            &rows,
            &cratestack_codec_packed::Limits::default()
        )
        .is_err()
    );
}

fn a_writer_takes_the_limits_of_its_reader() {
    let s = one_arg(json!(["list", "Int"]), vec![]);
    let long = Value::Struct(vec![Value::List(vec![Value::Int(0); (1 << 20) + 5])]);
    let big = Limits::default().with_request_values(1 << 21);
    let bytes = write_request(&s, &long, &big).expect("a server that allows 2^21 values");
    assert_eq!(read_request(&s, &bytes, &big), Ok(long.clone()));
    assert!(
        write_request(&s, &long, &Limits::default()).is_err(),
        "the default limits refuse it"
    );
    let small = Limits::default().with_depth(3);
    let deep = Value::Struct(vec![Value::List(vec![Value::Int(0); 3])]);
    assert!(write_request(&s, &deep, &small).is_ok());
}

#[test]
fn a_depth_above_128_is_cut_to_128_so_that_no_body_can_overflow_the_stack() {
    let l = Limits::default().with_depth(1_000_000);
    assert_eq!(l.depth(), 128);
    assert_eq!(Limits::default().with_depth(10).depth(), 10);
    let s = node_shape();
    // 337 KB of nodes inside each other: refused at the 129th, and not read to the end.
    let e = refused(read_request(&s, &nested(300_000), &l));
    assert_eq!((e.status, e.code), (400, "invalid_argument"));
    assert!(read_request(&s, &nested(127), &l).is_ok());
    assert_eq!(refused(read_request(&s, &nested(128), &l)).status, 400);
}

/// Each test runs in a child with a cap on memory (see `support::capped`).
mod run {
    #[test]
    fn a_depth_above_128_is_cut_to_128_so_that_no_body_can_overflow_the_stack() {
        crate::support::capped::run(
            "run::a_depth_above_128_is_cut_to_128_so_that_no_body_can_overflow_the_stack",
            super::a_depth_above_128_is_cut_to_128_so_that_no_body_can_overflow_the_stack,
        );
    }

    #[test]
    fn a_hundred_and_twenty_eight_structs_are_read_and_a_hundred_and_twenty_nine_are_not() {
        crate::support::capped::run("run::a_hundred_and_twenty_eight_structs_are_read_and_a_hundred_and_twenty_nine_are_not", super::a_hundred_and_twenty_eight_structs_are_read_and_a_hundred_and_twenty_nine_are_not);
    }

    #[test]
    fn a_limit_of_depth_is_the_limit_the_reader_is_given() {
        crate::support::capped::run(
            "run::a_limit_of_depth_is_the_limit_the_reader_is_given",
            super::a_limit_of_depth_is_the_limit_the_reader_is_given,
        );
    }

    #[test]
    fn a_hundred_and_twenty_eight_selections_are_read_and_a_hundred_and_twenty_nine_are_not() {
        crate::support::capped::run("run::a_hundred_and_twenty_eight_selections_are_read_and_a_hundred_and_twenty_nine_are_not", super::a_hundred_and_twenty_eight_selections_are_read_and_a_hundred_and_twenty_nine_are_not);
    }

    #[test]
    fn a_selection_of_everything_is_refused_and_not_written() {
        crate::support::capped::run(
            "run::a_selection_of_everything_is_refused_and_not_written",
            super::a_selection_of_everything_is_refused_and_not_written,
        );
    }

    #[test]
    fn the_budget_is_spent_by_items_and_it_runs_out_after_its_last_value() {
        crate::support::capped::run(
            "run::the_budget_is_spent_by_items_and_it_runs_out_after_its_last_value",
            super::the_budget_is_spent_by_items_and_it_runs_out_after_its_last_value,
        );
    }

    #[test]
    fn a_decimal_costs_its_two_and_the_list_item_around_it() {
        crate::support::capped::run(
            "run::a_decimal_costs_its_two_and_the_list_item_around_it",
            super::a_decimal_costs_its_two_and_the_list_item_around_it,
        );
    }

    #[test]
    fn the_budget_of_an_answer_is_larger_than_the_one_of_a_request() {
        crate::support::capped::run(
            "run::the_budget_of_an_answer_is_larger_than_the_one_of_a_request",
            super::the_budget_of_an_answer_is_larger_than_the_one_of_a_request,
        );
    }

    #[test]
    fn json_stands_inside_128_arrays_and_an_empty_one_inside_that_is_allowed() {
        crate::support::capped::run(
            "run::json_stands_inside_128_arrays_and_an_empty_one_inside_that_is_allowed",
            super::json_stands_inside_128_arrays_and_an_empty_one_inside_that_is_allowed,
        );
    }

    #[test]
    fn a_closed_enum_with_one_place_takes_no_bit_and_a_byte_after_it_is_refused() {
        crate::support::capped::run(
            "run::a_closed_enum_with_one_place_takes_no_bit_and_a_byte_after_it_is_refused",
            super::a_closed_enum_with_one_place_takes_no_bit_and_a_byte_after_it_is_refused,
        );
    }

    #[test]
    fn shared_nulls_of_many_rows_are_counted_for_every_row() {
        crate::support::capped::run(
            "run::shared_nulls_of_many_rows_are_counted_for_every_row",
            super::shared_nulls_of_many_rows_are_counted_for_every_row,
        );
    }

    #[test]
    fn a_count_beyond_32_bits_is_a_413_or_a_422_whatever_the_width_of_usize() {
        crate::support::capped::run(
            "run::a_count_beyond_32_bits_is_a_413_or_a_422_whatever_the_width_of_usize",
            super::a_count_beyond_32_bits_is_a_413_or_a_422_whatever_the_width_of_usize,
        );
    }

    #[test]
    fn the_writer_refuses_what_the_reader_would_refuse() {
        crate::support::capped::run(
            "run::the_writer_refuses_what_the_reader_would_refuse",
            super::the_writer_refuses_what_the_reader_would_refuse,
        );
    }

    #[test]
    fn a_writer_takes_the_limits_of_its_reader() {
        crate::support::capped::run(
            "run::a_writer_takes_the_limits_of_its_reader",
            super::a_writer_takes_the_limits_of_its_reader,
        );
    }
}

#[test]
fn a_block_has_its_own_limit_and_not_the_one_of_requests() {
    let block = shape(
        "POST /$procs/f",
        "sequence",
        json!(["struct", 0]),
        json!(["list", "Int"]),
        false,
        json!([[[], []]]),
    );
    let rows = vec![Value::Int(0); 100];
    let few = Limits::default().with_block_values(99);
    assert_eq!(Limits::default().block_values(), 1 << 20);
    assert!(cratestack_codec_packed::write_block(&block, None, &rows, &few).is_err());
    let enough = Limits::default().with_block_values(100);
    let bytes = cratestack_codec_packed::write_block(&block, None, &rows, &enough).expect("100");
    assert!(cratestack_codec_packed::read_block(&block, &bytes, &few).is_err());
    // The limit for requests does not touch a block, and the limit for blocks not a request.
    let tight = Limits::default().with_request_values(1);
    assert!(cratestack_codec_packed::read_block(&block, &bytes, &tight).is_ok());
}
