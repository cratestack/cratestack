//! The set of served shapes.

mod support;

use std::collections::BTreeSet;

use cratestack_codec_packed::{Served, Shape, ShapeError};
use serde_json::json;

fn mood(numbers: &[u16]) -> Shape {
    let set: BTreeSet<u16> = numbers.iter().copied().collect();
    support::build::one_arg(json!(["enum", "open"]), vec![])
        .with_open_numbers(vec![set])
        .expect("one set")
}

#[test]
fn the_same_shape_twice_with_other_open_numbers_is_refused() {
    let (a, b) = (mood(&[1, 2]), mood(&[1, 2, 3]));
    assert_eq!(
        a.digest(),
        b.digest(),
        "the digest never sees these numbers"
    );
    let e = Served::new(&[&a, &b]).expect_err("the order would decide between 422 and ok");
    assert!(
        matches!(e, ShapeError::ConflictingOpenNumbers { .. }),
        "{e}"
    );
    assert!(Served::new(&[&b, &a]).is_err(), "in either order");
    assert!(
        Served::new(&[&a, &mood(&[2, 1])]).is_ok(),
        "the same numbers twice count once"
    );
    // A shape without its numbers refuses none, so it differs from one that has them.
    let without = support::build::one_arg(json!(["enum", "open"]), vec![]);
    assert!(Served::new(&[&a, &without]).is_err());
}
