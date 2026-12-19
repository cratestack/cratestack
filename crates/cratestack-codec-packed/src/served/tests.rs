use super::*;
use crate::{ShapeError, header_value, read_batch, select};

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
    assert_eq!(check_served(&[&a, &b]), Ok(()));
    assert_eq!(
        check_served(&[&a, &a, &b]),
        Ok(()),
        "the same shape twice counts once"
    );
    assert!(matches!(
        check_served(&[&a, &b, &c]),
        Err(ShapeError::SharedPrefix { .. })
    ));
    assert!(matches!(
        check_served(&[&c, &a]),
        Err(ShapeError::SharedPrefix { .. })
    ));
}

#[test]
fn no_body_is_read_with_such_a_set() {
    let a = shape("POST /$procs/a");
    let c = twin(&a);
    let header = header_value(a.prefix());
    assert_eq!(
        select(Some(&header), &[&a, &c])
            .expect_err("a wrong set")
            .status,
        500
    );
    let body = [
        vec![2u8],
        a.prefix().to_vec(),
        vec![1, 0],
        a.prefix().to_vec(),
    ]
    .concat();
    let limits = crate::Limits::default();
    let e = read_batch(&[&a, &c], &body, true, &|_| false, &limits).expect_err("a wrong set");
    assert_eq!(e.status, 500);
}
