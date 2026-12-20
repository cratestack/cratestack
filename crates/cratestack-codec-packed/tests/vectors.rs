//! Every example of `vectors.json`: write the value, compare the bytes, read
//! them back, write again. The counts are asserted, so an entry that is
//! skipped turns the test red.

mod support;

use cratestack_codec_packed::{
    Call, Limits, Outcome, Served, Shape, Signature, Value, check_batch_header, header_value,
    read_answer, read_batch, read_batch_answer, read_block, read_request, select_shape,
    write_answer, write_batch, write_batch_answer, write_block, write_request,
};
use serde_json::Value as J;
use support::value::{answer_node, item_node, root_selection, to_value};
use support::{array, by_key, find, shapes, text, to_hex};

fn check_names(entry: &J, shapes: &[(String, Shape)]) {
    let header = entry.get("contract_header").and_then(J::as_str);
    let Some(op) = entry["op"].as_str() else {
        // A batch names the version of the batch, not an operation.
        if let Some(h) = header {
            check_batch_header(Some(h)).expect("the header of a batch");
        }
        return;
    };
    let s = find(shapes, op);
    if let Some(h) = header {
        assert_eq!(header_value(s.prefix()), h, "{}: header", entry["id"]);
        assert_eq!(
            select_shape(Some(h), &Served::new([s.clone()]).expect("a set"))
                .expect("selected")
                .key(),
            op
        );
    }
    if let Some(d) = entry.get("digest").and_then(J::as_str) {
        assert_eq!(to_hex(&s.digest()), d, "{}: digest", entry["id"]);
    }
}

fn request(entry: &J, shapes: &[(String, Shape)]) {
    let s = find(shapes, text(entry, "op"));
    let node = s.request().expect("a request");
    let value = to_value(s, node, &entry["value"], None);
    let bytes =
        write_request(s, &value, &cratestack_codec_packed::Limits::default()).expect("write");
    assert_eq!(to_hex(&bytes), text(entry, "hex"), "{}: bytes", entry["id"]);
    let read = read_request(s, &bytes, &Limits::default()).expect("read");
    assert_eq!(read, value, "{}: value", entry["id"]);
    assert_eq!(
        write_request(s, &read, &cratestack_codec_packed::Limits::default()).expect("write again"),
        bytes
    );
}

fn answer(entry: &J, shapes: &[(String, Shape)]) {
    let s = find(shapes, text(entry, "op"));
    let sel = if s.selectable() {
        root_selection(s, entry)
    } else {
        None
    };
    let value = to_value(s, &answer_node(s), &entry["value"], sel.as_ref());
    let bytes = write_answer(
        s,
        sel.as_ref(),
        &value,
        &cratestack_codec_packed::Limits::default(),
    )
    .expect("write");
    assert_eq!(to_hex(&bytes), text(entry, "hex"), "{}: bytes", entry["id"]);
    let (sel2, read) = read_answer(s, &bytes, &Limits::default()).expect("read");
    assert_eq!(
        (sel2.as_ref(), &read),
        (sel.as_ref(), &value),
        "{}: value",
        entry["id"]
    );
    assert_eq!(
        write_answer(
            s,
            sel2.as_ref(),
            &read,
            &cratestack_codec_packed::Limits::default()
        )
        .expect("write again"),
        bytes
    );
}

fn block(entry: &J, shapes: &[(String, Shape)]) {
    let s = find(shapes, text(entry, "op"));
    let sel = root_selection(s, entry);
    let item = item_node(s);
    let rows: Vec<Value> = entry["value"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| to_value(s, &item, r, sel.as_ref()))
        .collect();
    let bytes = write_block(
        s,
        sel.as_ref(),
        &rows,
        &cratestack_codec_packed::Limits::default(),
    )
    .expect("write");
    assert_eq!(to_hex(&bytes), text(entry, "hex"), "{}: bytes", entry["id"]);
    let (sel2, read) = read_block(s, &bytes, &Limits::default()).expect("read");
    assert_eq!((sel2.as_ref(), &read), (sel.as_ref(), &rows));
    assert_eq!(
        write_block(
            s,
            sel2.as_ref(),
            &read,
            &cratestack_codec_packed::Limits::default()
        )
        .expect("write again"),
        bytes
    );
}

/// `{"input": v, "key": k}` is a call with a key; anything else is the input.
fn call(s: &Shape, j: &J) -> Call {
    let keyed = j
        .as_object()
        .filter(|o| o.len() == 2 && o.get("key").is_some_and(J::is_string));
    match keyed {
        Some(o) => Call {
            input: to_value(s, s.request().expect("request"), &o["input"], None),
            key: o["key"].as_str().map(str::to_owned),
        },
        None => Call {
            input: to_value(s, s.request().expect("request"), j, None),
            key: None,
        },
    }
}

fn batch_request(entry: &J, shapes: &[(String, Shape)]) {
    let table = by_key(shapes);
    let groups: Vec<(&Shape, Vec<Call>)> = array(entry, "value")
        .iter()
        .map(|g| {
            let (key, calls) = g
                .as_object()
                .and_then(|o| o.iter().next())
                .expect("a group");
            let s = table[key.as_str()];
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
    let view: Vec<(&Shape, &[Call])> = groups.iter().map(|(s, c)| (*s, c.as_slice())).collect();
    let bytes = write_batch(&view, &cratestack_codec_packed::Limits::default()).expect("write");
    assert_eq!(to_hex(&bytes), text(entry, "hex"), "{}: bytes", entry["id"]);
    let served: Vec<&Shape> = shapes.iter().map(|(_, s)| s).collect();
    let served = Served::new(served.iter().map(|s| (*s).clone())).expect("a set");
    let read = read_batch(
        &served,
        &bytes,
        Signature::Verified,
        &|_| false,
        &Limits::default(),
    )
    .expect("read");
    assert_eq!(read.len(), groups.len());
    let mut again: Vec<(&Shape, Vec<Call>)> = Vec::new();
    for (g, (s, calls)) in read.iter().zip(&groups) {
        assert_eq!(g.shape.map(Shape::prefix), Some(s.prefix()));
        let got: Vec<Call> = g
            .calls
            .iter()
            .cloned()
            .collect::<Result<_, _>>()
            .expect("calls");
        assert_eq!(&got, calls, "{}: calls", entry["id"]);
        again.push((g.shape.expect("a shape"), got));
    }
    let view: Vec<(&Shape, &[Call])> = again.iter().map(|(s, c)| (*s, c.as_slice())).collect();
    assert_eq!(
        write_batch(&view, &cratestack_codec_packed::Limits::default()).expect("write again"),
        bytes
    );
}

fn outcome(s: &Shape, j: &J) -> Outcome {
    if let Some(f) = j.get("failed") {
        return Outcome::failed(
            f["code"].as_str().expect("code"),
            f["message"].as_str().expect("message"),
        );
    }
    if let Some(sel) = j.get("selected") {
        let row = s.selection_root().expect("a selectable shape");
        let sel = support::value::selection(s, row, sel);
        let value = to_value(s, &answer_node(s), &j["value"], Some(&sel));
        return Outcome::Selected(sel, value);
    }
    Outcome::Ok(to_value(s, &answer_node(s), j, None))
}

fn batch_answer(entry: &J, shapes: &[(String, Shape)]) {
    let table = by_key(shapes);
    let asked: Vec<(Option<&Shape>, usize)> = array(entry, "asked")
        .iter()
        .map(|a| {
            (
                table.get(a[0].as_str().expect("op")).copied(),
                a[1].as_u64().expect("n") as usize,
            )
        })
        .collect();
    let groups: Vec<Vec<Outcome>> = array(entry, "value")
        .iter()
        .zip(&asked)
        .map(|(g, (s, _))| {
            g.as_array()
                .expect("answers")
                .iter()
                .map(|o| outcome(s.expect("a shape"), o))
                .collect()
        })
        .collect();
    let view: Vec<(Option<&Shape>, &[Outcome])> = asked
        .iter()
        .zip(&groups)
        .map(|((s, _), g)| (*s, g.as_slice()))
        .collect();
    let bytes =
        write_batch_answer(&view, &cratestack_codec_packed::Limits::default()).expect("write");
    assert_eq!(to_hex(&bytes), text(entry, "hex"), "{}: bytes", entry["id"]);
    let read = read_batch_answer(&asked, &bytes, &Limits::default()).expect("read");
    assert_eq!(read, groups, "{}: outcomes", entry["id"]);
}

#[test]
fn every_example_is_written_to_its_bytes_and_read_back() {
    let data = support::load();
    let (mut done, mut skipped) = (0, Vec::new());
    let mut sides = std::collections::BTreeMap::new();
    for entry in array(&data, "vectors") {
        let side = text(entry, "side");
        if side == "stream" {
            // Signed streams belong to the signature and the chain, not to this crate.
            skipped.push(text(entry, "id").to_owned());
            continue;
        }
        let shapes = shapes(entry);
        check_names(entry, &shapes);
        match side {
            "request" => request(entry, &shapes),
            "answer" => answer(entry, &shapes),
            "block" => block(entry, &shapes),
            "batch request" => batch_request(entry, &shapes),
            "batch answer" => batch_answer(entry, &shapes),
            other => panic!("a side nobody handles: {other}"),
        }
        *sides.entry(side.to_owned()).or_insert(0) += 1;
        done += 1;
    }
    assert_eq!(array(&data, "vectors").len(), 61);
    assert_eq!(skipped, ["V53"], "the one signed stream is skipped by name");
    assert_eq!(done, 60);
    assert_eq!(
        sides["request"]
            + sides["answer"]
            + sides["block"]
            + sides["batch request"]
            + sides["batch answer"],
        60
    );
}
