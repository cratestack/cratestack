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
    let e =
        Served::new([a.clone(), b.clone()]).expect_err("the order would decide between 422 and ok");
    assert!(
        matches!(e, ShapeError::ConflictingOpenNumbers { .. }),
        "{e}"
    );
    assert!(
        Served::new([b.clone(), a.clone()]).is_err(),
        "in either order"
    );
    assert!(
        Served::new([a.clone(), mood(&[2, 1])]).is_ok(),
        "the same numbers twice count once"
    );
    // A shape without its numbers refuses none, so it differs from one that has them.
    let without = support::build::one_arg(json!(["enum", "open"]), vec![]);
    assert!(Served::new([a.clone(), without]).is_err());
}

#[test]
fn a_set_has_no_lifetime_and_can_stand_in_the_state_of_a_server() {
    fn state<T: Clone + Send + Sync + 'static>() {}
    state::<Served>();
    let served = Served::new([mood(&[1])]).expect("a set");
    let copy = served.clone();
    assert_eq!(copy.shapes().len(), 1);
    assert!(copy.get(&served.shapes()[0].prefix()).is_some());
}

#[test]
fn a_shape_without_open_enums_is_the_same_with_or_without_an_empty_list_of_sets() {
    let plain = support::build::one_arg(json!("Int"), vec![]);
    let with = plain
        .clone()
        .with_open_numbers(vec![])
        .expect("no open enum, no set");
    assert_eq!(plain.digest(), with.digest());
    assert!(Served::new([plain.clone(), with.clone()]).is_ok());
    assert!(Served::new([with, plain]).is_ok());
}
