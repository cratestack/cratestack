//! Every counterexample of `vectors.json`: refused, for its status. The
//! counts are asserted.

mod support;

use cratestack_codec_packed::{
    Limits, Refused, Served, Shape, Signature, check_batch_header, read_answer, read_batch,
    read_batch_answer, read_request, select,
};
use serde_json::Value as J;
use support::{array, body, by_key, shapes, text};

fn status_of(entry: &J) -> Result<(), Refused> {
    let shapes = shapes(entry);
    let table = by_key(&shapes);
    let bytes = body(entry);
    let header = entry["contract_header"].as_str();
    let mut limits = Limits::default();
    if let Some(l) = entry.get("limits") {
        let get = |k: &str, d: u64| l.get(k).and_then(J::as_u64).unwrap_or(d);
        limits = limits
            .with_request_values(get("request_values", limits.request_values()))
            .with_answer_values(get("answer_values", limits.answer_values()))
            .with_calls(get("calls", limits.calls()));
    }
    let served = || -> Served<'_> {
        let shapes: Vec<&Shape> = array(entry, "served")
            .iter()
            .map(|k| table[k.as_str().expect("a key")])
            .collect();
        Served::new(&shapes).expect("a set")
    };
    match text(entry, "side") {
        "request" => {
            let shape = select(header, &served())?;
            read_request(shape, &bytes, &limits).map(|_| ())
        }
        "answer" => read_answer(table[text(entry, "op")], &bytes, &limits).map(|_| ()),
        "batch request" => {
            check_batch_header(header)?;
            let must: Vec<&str> = array(entry, "must_sign")
                .iter()
                .filter_map(J::as_str)
                .collect();
            let signed = if entry["signed"].as_bool().expect("signed") {
                Signature::Verified
            } else {
                Signature::Missing
            };
            let groups = read_batch(
                &served(),
                &bytes,
                signed,
                &|s| must.contains(&s.key()),
                &limits,
            )?;
            match groups
                .iter()
                .flat_map(|g| &g.calls)
                .find_map(|c| c.as_ref().err())
            {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            }
        }
        "batch answer" => {
            let asked: Vec<(Option<&Shape>, usize)> = array(entry, "asked")
                .iter()
                .map(|a| {
                    (
                        table.get(a[0].as_str().expect("op")).copied(),
                        a[1].as_u64().expect("n") as usize,
                    )
                })
                .collect();
            read_batch_answer(&asked, &bytes, &limits).map(|_| ())
        }
        other => panic!("a side nobody handles: {other}"),
    }
}

fn every_counterexample_is_refused_with_its_status() {
    let data = support::load();
    let all = array(&data, "counterexamples");
    assert_eq!(all.len(), 66);
    let (mut done, mut skipped) = (0, Vec::new());
    for entry in all {
        if text(entry, "side") == "stream" {
            // A signed stream is judged by the chain, not by the reader.
            skipped.push(text(entry, "id").to_owned());
            continue;
        }
        let refused = match status_of(entry) {
            Ok(()) => panic!("{} was accepted: {}", entry["id"], text(entry, "title")),
            Err(e) => e,
        };
        assert_eq!(
            i64::from(refused.status),
            entry["status"].as_i64().expect("status"),
            "{}: {refused}",
            entry["id"]
        );
        assert_eq!(refused.code, text(entry, "code"), "{}: code", entry["id"]);
        done += 1;
    }
    assert_eq!(
        skipped,
        ["C60", "C61", "C62"],
        "the three signed streams are skipped by name"
    );
    assert_eq!(done, 63);
}

/// Each test runs in a child with a cap on memory (see `support::capped`).
mod run {
    #[test]
    fn every_counterexample_is_refused_with_its_status() {
        crate::support::capped::run(
            "run::every_counterexample_is_refused_with_its_status",
            super::every_counterexample_is_refused_with_its_status,
        );
    }
}
