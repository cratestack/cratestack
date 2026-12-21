use super::*;
use crate::{ShapeError, header_value, read_batch, select_shape};

fn shape(key: &str) -> Shape {
    let text = format!(
        "{{\"key\":\"{key}\",\"kind\":\"unary\",\"request\":[\"struct\",0],\"response\":\"Boolean\",\"selectable\":false,\"structs\":[[[],[]]]}}"
    );
    Shape::from_canonical(&text).expect("a shape")
}

/// Another shape with the same prefix: no real text has one, so the digest is
/// changed after its 8th byte.
fn twin(of: &Shape) -> Shape {
    let mut digest = of.digest();
    digest[31] ^= 1;
    shape("POST /$procs/other").with_digest(digest)
}

#[test]
fn two_different_shapes_with_one_prefix_are_refused_when_the_set_is_built() {
    let (a, b) = (shape("POST /$procs/a"), shape("POST /$procs/b"));
    let c = twin(&a);
    assert_eq!(a.prefix(), c.prefix());
    assert_ne!(a.digest(), c.digest());
    assert!(Served::new([a.clone(), b.clone()]).is_ok());
    assert!(
        Served::new([a.clone(), a.clone(), b.clone()]).is_ok(),
        "the same shape twice counts once"
    );
    assert!(matches!(
        Served::new([a.clone(), b.clone(), c.clone()]),
        Err(ShapeError::SharedPrefix { .. })
    ));
    assert!(matches!(
        Served::new([c.clone(), a.clone()]),
        Err(ShapeError::SharedPrefix { .. })
    ));
}

#[test]
fn a_set_that_was_built_serves_each_shape_by_its_prefix() {
    let (a, b) = (shape("POST /$procs/a"), shape("POST /$procs/b"));
    let served = Served::new([a.clone(), b.clone()]).expect("a set");
    let header = header_value(b.prefix());
    assert_eq!(
        select_shape(Some(&header), &served).expect("served").key(),
        b.key()
    );
    let body = [
        vec![2u8],
        a.prefix().to_vec(),
        vec![1, 1, 0],
        b.prefix().to_vec(),
        vec![1, 1, 0],
    ]
    .concat();
    let groups = read_batch(
        &served,
        &body,
        crate::Signature::Verified,
        &|_| false,
        &crate::Limits::default(),
    )
    .expect("a batch");
    assert_eq!(groups.len(), 2);
}
