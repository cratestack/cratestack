//! A body that stands for much data costs no more memory than the budget
//! allows: it is counted before it is reserved. One test in its own binary,
//! so that nothing else moves the peak that is measured.

mod support;

use cratestack_codec_packed::{Limits, Shape, read_request};
use serde_json::json;
use support::build::{one_arg, varint};

/// The peak resident memory of this process, in bytes (Linux).
fn peak() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    Some(line.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024)
}

/// Bodies that would take gigabytes if each count were believed.
fn hostile(shape_kind: usize, limits: &Limits) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let big = varint((1 << 35) - 1);
    // A list that claims 2^35 - 1 items.
    out.push([vec![1], big.clone()].concat());
    // 300,000 rows of a struct whose eight optionals are all absent: a few bytes.
    for rows in [10_000u64, 100_000, 300_000, 1_000_000] {
        let mut b = vec![1];
        b.extend(varint(rows));
        b.extend([0xaa, 0xaa, 0xaa]);
        out.push(b);
    }
    // The same, with every byte a bit byte that says "present".
    let mut b = vec![1];
    b.extend(varint(limits.request_values));
    b.extend(vec![0xff; 4096]);
    out.push(b);
    // Rows that share one long text.
    let mut b = vec![1];
    b.extend(varint(5_000));
    b.push(3);
    b.extend(varint(60_000));
    b.extend(vec![b'a'; 60_000]);
    out.push(b);
    let _ = shape_kind;
    out
}

#[test]
fn hostile_bodies_cost_no_more_memory_than_the_budget_allows() {
    let Some(_) = peak() else {
        eprintln!("no /proc: the peak cannot be measured here");
        return;
    };
    let eight = json!([
        [
            ["a", ["opt", "Int"]],
            ["b", ["opt", "Int"]],
            ["c", ["opt", "Int"]],
            ["d", ["opt", "Int"]],
            ["e", ["opt", "Int"]],
            ["f", ["opt", "Int"]],
            ["g", ["opt", "Int"]],
            ["h", ["opt", "Int"]]
        ],
        []
    ]);
    let text = json!([[["t", "String"]], []]);
    let shapes: Vec<Shape> = vec![
        one_arg(json!(["list", ["struct", 1]]), vec![eight]),
        one_arg(json!(["list", ["struct", 1]]), vec![text]),
        one_arg(json!(["list", ["enum", ["one"]]]), vec![]),
        one_arg(json!(["list", "Decimal"]), vec![]),
    ];
    let limits = Limits {
        request_values: 100_000,
        ..Limits::default()
    };
    let before = peak().expect("measured");
    let (mut refused, mut accepted) = (0, 0);
    for shape in &shapes {
        for body in hostile(0, &limits) {
            match read_request(shape, &body, &limits) {
                Ok(_) => accepted += 1,
                Err(_) => refused += 1,
            }
        }
    }
    let grown = peak().expect("measured").saturating_sub(before);
    assert!(
        refused >= 16,
        "most are refused: {refused} refused, {accepted} accepted"
    );
    // 100,000 values of 32 bytes are 3 MB; the allowance is generous for the bodies themselves.
    assert!(grown < 64 << 20, "the peak grew by {grown} bytes");
}
