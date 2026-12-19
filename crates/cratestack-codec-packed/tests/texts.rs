//! The refused shape texts, the values that no writer sends, and two rules
//! that have no vector: the limit of 65,536 enum values and what the set of
//! served shapes does (the latter is in `src/served/tests.rs`, because no real
//! text has the prefix of another).

mod support;

use cratestack_codec_packed::{
    Call, Shape, Value, write_answer, write_batch, write_block, write_request,
};
use serde_json::{Value as J, json};
use support::value::{answer_node, item_node, root_selection, to_value};
use support::{array, find, shapes, text};

#[test]
fn the_refused_texts_are_refused() {
    let data = support::load();
    let all = array(&data, "refused_shapes");
    assert_eq!(all.len(), 23);
    for entry in all {
        let refused = Shape::from_canonical(text(entry, "canonical"));
        assert!(
            refused.is_err(),
            "{} was accepted: {}",
            entry["id"],
            text(entry, "title")
        );
    }
}

fn call(s: &Shape, j: &J) -> Call {
    let keyed = j
        .as_object()
        .filter(|o| o.len() == 2 && o.get("key").is_some_and(J::is_string));
    let request = s.request().expect("a request");
    match keyed {
        Some(o) => Call {
            input: to_value(s, request, &o["input"], None),
            key: o["key"].as_str().map(str::to_owned),
        },
        None => Call {
            input: to_value(s, request, j, None),
            key: None,
        },
    }
}

#[test]
fn the_twelve_values_that_no_writer_sends_are_refused() {
    let data = support::load();
    let all = array(&data, "unwritable");
    assert_eq!(all.len(), 12);
    for entry in all {
        let shapes = shapes(entry);
        let value = &entry["value"];
        let written = match text(entry, "side") {
            "request" => {
                let s = find(&shapes, text(entry, "op"));
                write_request(
                    s,
                    &to_value(s, s.request().expect("request"), value, None),
                    &cratestack_codec_packed::Limits::default(),
                )
            }
            "answer" => {
                let s = find(&shapes, text(entry, "op"));
                let sel = root_selection(s, entry);
                write_answer(
                    s,
                    sel.as_ref(),
                    &to_value(s, &answer_node(s), value, sel.as_ref()),
                    &cratestack_codec_packed::Limits::default(),
                )
            }
            "block" => {
                let s = find(&shapes, text(entry, "op"));
                let rows: Vec<Value> = value
                    .as_array()
                    .expect("rows")
                    .iter()
                    .map(|r| to_value(s, &item_node(s), r, None))
                    .collect();
                write_block(s, None, &rows, &cratestack_codec_packed::Limits::default())
            }
            "batch request" => {
                let groups: Vec<(&Shape, Vec<Call>)> = array(entry, "value")
                    .iter()
                    .map(|g| {
                        let (key, calls) = g
                            .as_object()
                            .and_then(|o| o.iter().next())
                            .expect("a group");
                        let s = find(&shapes, key);
                        (
                            s,
                            calls
                                .as_array()
                                .expect("calls")
                                .iter()
                                .map(|c| call(s, c))
                                .collect(),
                        )
                    })
                    .collect();
                let view: Vec<(&Shape, &[Call])> =
                    groups.iter().map(|(s, c)| (*s, c.as_slice())).collect();
                write_batch(&view, &cratestack_codec_packed::Limits::default())
            }
            other => panic!("a side nobody handles: {other}"),
        };
        assert!(
            written.is_err(),
            "{} was written: {}",
            entry["id"],
            text(entry, "title")
        );
    }
}

fn enum_shape(values: usize) -> Result<Shape, cratestack_codec_packed::ShapeError> {
    let names: Vec<String> = (0..values).map(|i| format!("v{i:06}")).collect();
    let text = json!({
        "key": "POST /$procs/f", "kind": "unary", "request": ["struct", 0], "response": "Boolean",
        "selectable": false, "structs": [[[["x", ["enum", names]]], []]]
    })
    .to_string();
    Shape::from_canonical(&text)
}

#[test]
fn a_closed_enum_has_at_most_65536_values() {
    let s = enum_shape(65_536).expect("65,536 values");
    // The last place is 65,535: 16 bits.
    let v = Value::Struct(vec![Value::Place(65_535)]);
    let bytes =
        write_request(&s, &v, &cratestack_codec_packed::Limits::default()).expect("the last place");
    assert_eq!(bytes, vec![0xff, 0xff]);
    assert_eq!(
        cratestack_codec_packed::read_request(&s, &bytes, &Default::default()),
        Ok(v)
    );
    assert!(
        enum_shape(65_537).is_err(),
        "65,537 values do not fit 16 bits"
    );
}

#[test]
fn write_batch_refuses_what_write_request_refuses_for_an_open_enum() {
    let known: std::collections::BTreeSet<u16> = [1, 2].into_iter().collect();
    let s = support::build::one_arg(json!(["enum", "open"]), vec![])
        .with_open_numbers(vec![known])
        .expect("one set");
    let call = |n: u16| Call {
        input: Value::Struct(vec![Value::Number(n)]),
        key: None,
    };
    let limits = cratestack_codec_packed::Limits::default();
    assert!(write_request(&s, &call(3).input, &limits).is_err());
    let good = [call(1), call(2)];
    assert!(write_batch(&[(&s, &good[..])], &limits).is_ok());
    // The unknown number is the second call of the group, and the check looks at each call.
    let bad = [call(1), call(3)];
    let e = write_batch(&[(&s, &bad[..])], &limits).expect_err("3 is unknown");
    assert!(e.reason.contains("no number"), "{e}");
}

#[test]
fn an_apart_stands_only_outermost_around_a_whole_field() {
    let text = |node: J| {
        json!({
            "key": "POST /$procs/f", "kind": "unary", "request": ["struct", 0], "response": "Boolean",
            "selectable": false, "structs": [[[["x", node]], []]]
        })
        .to_string()
    };
    let parses = |node: J| Shape::from_canonical(&text(node)).is_ok();
    // Around the whole field: the bytes and the digest say that nothing in it is shared.
    assert!(parses(json!(["apart", "String"])));
    assert!(parses(json!(["apart", ["opt", "Int"]])));
    assert!(parses(json!(["apart", ["list", "String"]])));
    assert!(parses(json!(["apart", ["opt", "Json"]])));
    // Below another wrapper it gives the same bytes and another digest.
    assert!(
        !parses(json!(["opt", ["apart", "Int"]])),
        "opt around apart"
    );
    assert!(
        !parses(json!(["list", ["apart", "String"]])),
        "list around apart"
    );
    assert!(
        !parses(json!(["apart", ["opt", ["apart", "Int"]]])),
        "apart around opt around apart"
    );
    assert!(
        !parses(json!(["apart", ["apart", "String"]])),
        "apart around apart"
    );
    assert!(
        !parses(json!(["patch", ["apart", "Int"]])),
        "patch around apart"
    );
    assert!(
        !parses(json!(["opt", ["apart", "Json"]])),
        "a Json that may be null is never apart inside"
    );
}

#[test]
fn an_apart_around_a_whole_request_is_refused() {
    let text = |request: J, response: J| {
        json!({
            "key": "POST /$procs/f", "kind": "unary", "request": request, "response": response,
            "selectable": false, "structs": [[[["x", "Int"]], []]]
        })
        .to_string()
    };
    // A request is neither a field nor an answer.
    assert!(
        Shape::from_canonical(&text(json!(["apart", ["struct", 0]]), json!("Boolean"))).is_err()
    );
    assert!(Shape::from_canonical(&text(json!(["struct", 0]), json!("Boolean"))).is_ok());
    // The whole answer may be apart.
    assert!(
        Shape::from_canonical(&text(
            json!(["struct", 0]),
            json!(["apart", ["list", ["struct", 0]]])
        ))
        .is_ok()
    );
}
