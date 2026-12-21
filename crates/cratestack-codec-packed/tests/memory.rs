//! A body that stands for much data costs no more memory than the budget
//! allows: it is counted before it is reserved. One test in its own binary,
//! so that nothing else moves the peak that is measured.

mod support;

use cratestack_codec_packed::{Limits, Shape, read_request};
use serde_json::json;
use support::build::{one_arg, varint};

/// Bodies that would take gigabytes if each count were believed.
fn hostile(limits: &Limits) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    // A list that claims 2^35 - 1 items.
    out.push([vec![1], varint((1 << 35) - 1)].concat());
    // Rows of a struct with eight optionals, every column shared and absent: a few
    // bytes for each claim (the bits of 9 values, then the count, then 17 bits).
    for rows in [
        10_000u64,
        100_000,
        300_000,
        1_000_000,
        limits.request_values(),
    ] {
        out.push([vec![0xab], varint(rows), vec![0xaa, 0x00]].concat());
    }
    // Bytes that are all bit bytes saying "present", after a huge count.
    out.push(
        [
            vec![0xff],
            varint(limits.request_values()),
            vec![0xff; 4096],
        ]
        .concat(),
    );
    // Rows that share one long text: the first bit byte holds the mark of the
    // list and the bit of the column, and the text stands once.
    for rows in [5_000u64, 20_000] {
        out.push([vec![3], varint(rows), varint(60_000), vec![b'a'; 60_000]].concat());
    }
    out
}

const CHILD: &str = "PACKED_MEMORY_CHILD";
/// The address space of the child, in KiB. The hostile bodies below would
/// take gigabytes if a count or a shared value were believed; a test binary
/// of this crate itself needs well under a tenth of this.
const CAP_KIB: u64 = 512 * 1024;

fn hostile_bodies_are_refused_inside_the_cap() {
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
    let limits = Limits::default().with_request_values(100_000);
    let mut refused = 0;
    for shape in &shapes {
        for body in hostile(&limits) {
            refused += usize::from(read_request(shape, &body, &limits).is_err());
        }
    }
    assert!(refused >= 12, "most are refused: {refused}");
}

/// The test runs itself again under `ulimit -v`: an allocation past the cap
/// fails at once, so a missing charge turns this test red in a moment and does
/// not ask the machine for six gigabytes. No allocator of our own is needed,
/// and none could be written here without `unsafe`.
#[test]
fn hostile_bodies_cost_no_more_memory_than_the_cap_allows() {
    if std::env::var_os(CHILD).is_some() {
        hostile_bodies_are_refused_inside_the_cap();
        return;
    }
    if !cfg!(unix) {
        eprintln!("no `ulimit`: the cap cannot be set here");
        return;
    }
    let exe = std::env::current_exe().expect("the path of this test");
    let out = std::process::Command::new("sh")
        .args(["-c", "ulimit -v \"$1\" && exec \"$2\" --exact hostile_bodies_cost_no_more_memory_than_the_cap_allows --test-threads=1", "sh"])
        .arg(CAP_KIB.to_string())
        .arg(&exe)
        .env(CHILD, "1")
        .output()
        .expect("a shell");
    assert!(
        out.status.success(),
        "inside {CAP_KIB} KiB: {:?}\n{}{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "the child ran the test"
    );
}
