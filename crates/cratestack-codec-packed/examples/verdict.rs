//! The reader and the writer as a filter, for `tools/differential.py`.
//!
//! The first line of stdin is a JSON list of shapes, `{"canonical": text,
//! "open": [[numbers]]}`. Each line after it is one case, `{"side": ...,
//! "hex": ..., ...}`, and gets one line of stdout:
//!
//! - `ok`: the body was accepted and written again byte for byte,
//! - `unstable`: it was accepted, and the writer wrote other bytes,
//! - `refused STATUS`,
//! - `calls ok,426,422,...`: a batch whose frame was accepted, one outcome
//!   for each call.

use std::collections::BTreeSet;
use std::io::{BufRead, Write};

use cratestack_codec_packed::{
    Call, Limits, Outcome, Refused, Served, Shape, Signature, read_answer, read_batch,
    read_batch_answer, read_block, read_request, write_answer, write_batch, write_batch_answer,
    write_block, write_request,
};
use serde_json::Value as J;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0))
        .collect()
}

fn shape(x: &J) -> Shape {
    let canonical = x["canonical"].as_str().expect("canonical");
    let known: Vec<BTreeSet<u16>> = x["open"]
        .as_array()
        .expect("open")
        .iter()
        .map(|s| {
            s.as_array()
                .expect("set")
                .iter()
                .map(|n| n.as_u64().expect("n") as u16)
                .collect()
        })
        .collect();
    Shape::from_canonical(canonical)
        .and_then(|s| s.with_open_numbers(known))
        .expect("a shape")
}

fn verdict(rewritten: Result<Vec<u8>, String>, body: &[u8]) -> String {
    match rewritten {
        Ok(b) if b == body => "ok".to_owned(),
        _ => "unstable".to_owned(),
    }
}

fn refused(e: Refused) -> String {
    format!("refused {}", e.status)
}

fn single(shape: &Shape, side: &str, body: &[u8]) -> Result<String, String> {
    let limits = Limits::default();
    let again =
        |r: Result<Vec<u8>, cratestack_codec_packed::WriteError>| r.map_err(|e| format!("{e}"));
    Ok(match side {
        "request" => match read_request(shape, body, &limits) {
            Ok(v) => verdict(
                again(write_request(
                    shape,
                    &v,
                    &cratestack_codec_packed::Limits::default(),
                )),
                body,
            ),
            Err(e) => refused(e),
        },
        "answer" => match read_answer(shape, body, &limits) {
            Ok((sel, v)) => verdict(
                again(write_answer(
                    shape,
                    sel.as_ref(),
                    &v,
                    &cratestack_codec_packed::Limits::default(),
                )),
                body,
            ),
            Err(e) => refused(e),
        },
        "block" => match read_block(shape, body, &limits) {
            Ok((sel, rows)) => verdict(
                again(write_block(
                    shape,
                    sel.as_ref(),
                    &rows,
                    &cratestack_codec_packed::Limits::default(),
                )),
                body,
            ),
            Err(e) => refused(e),
        },
        other => return Err(format!("unknown side {other}")),
    })
}

fn batch(shapes: &[Shape], case: &J, body: &[u8]) -> String {
    let index = |k: &str| -> Vec<usize> {
        case[k]
            .as_array()
            .expect(k)
            .iter()
            .map(|i| i.as_u64().expect("i") as usize)
            .collect()
    };
    let served: Vec<&Shape> = index("served").iter().map(|i| &shapes[*i]).collect();
    let served = Served::new(served.iter().map(|s| (*s).clone())).expect("a set");
    let must: Vec<&str> = index("must_sign")
        .iter()
        .map(|i| shapes[*i].key())
        .collect();
    let signed = if case["signed"].as_bool().expect("signed") {
        Signature::Verified
    } else {
        Signature::Missing
    };
    let groups = match read_batch(
        &served,
        body,
        signed,
        &|s| must.contains(&s.key()),
        &Limits::default(),
    ) {
        Ok(g) => g,
        Err(e) => return refused(e),
    };
    let outcomes: Vec<String> = groups
        .iter()
        .flat_map(|g| &g.calls)
        .map(|c| {
            c.as_ref()
                .map_or_else(|e| format!("{}", e.status), |_| "ok".to_owned())
        })
        .collect();
    if outcomes.iter().any(|o| o != "ok") {
        return format!("calls {}", outcomes.join(","));
    }
    let owned: Vec<(&Shape, Vec<Call>)> = groups
        .iter()
        .filter_map(|g| {
            Some((
                g.shape?,
                g.calls.iter().filter_map(|c| c.clone().ok()).collect(),
            ))
        })
        .collect();
    let view: Vec<(&Shape, &[Call])> = owned.iter().map(|(s, c)| (*s, c.as_slice())).collect();
    verdict(
        write_batch(&view, &cratestack_codec_packed::Limits::default()).map_err(|e| format!("{e}")),
        body,
    )
}

fn batch_answer(shapes: &[Shape], case: &J, body: &[u8]) -> String {
    let asked: Vec<(Option<&Shape>, usize)> = case["asked"]
        .as_array()
        .expect("asked")
        .iter()
        .map(|a| {
            (
                a[0].as_u64().map(|i| &shapes[i as usize]),
                a[1].as_u64().expect("n") as usize,
            )
        })
        .collect();
    match read_batch_answer(&asked, body, &Limits::default()) {
        Ok(groups) => {
            let view: Vec<(Option<&Shape>, &[Outcome])> = asked
                .iter()
                .zip(&groups)
                .map(|((s, _), g)| (*s, g.as_slice()))
                .collect();
            verdict(
                write_batch_answer(&view, &cratestack_codec_packed::Limits::default())
                    .map_err(|e| format!("{e}")),
                body,
            )
        }
        Err(e) => refused(e),
    }
}

fn main() {
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let first = lines.next().expect("a list of shapes").expect("a line");
    let list: J = serde_json::from_str(&first).expect("JSON");
    let shapes: Vec<Shape> = list.as_array().expect("a list").iter().map(shape).collect();
    let mut out = std::io::stdout().lock();
    for line in lines {
        let line = line.expect("a line");
        let case: J = serde_json::from_str(&line).expect("a case");
        let body = hex(case["hex"].as_str().expect("hex"));
        let side = case["side"].as_str().expect("side");
        let answer = match side {
            "batch request" => batch(&shapes, &case, &body),
            "batch answer" => batch_answer(&shapes, &case, &body),
            _ => match single(
                &shapes[case["shape"].as_u64().expect("shape") as usize],
                side,
                &body,
            ) {
                Ok(verdict) => verdict,
                Err(why) => {
                    eprintln!("{why}");
                    std::process::exit(2);
                }
            },
        };
        writeln!(out, "{answer}").expect("stdout");
    }
}
