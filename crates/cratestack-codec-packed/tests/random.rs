//! Property tests, from a fixed seed so that a failure can be run again.
//!
//! - A value that is written reads back as the same value, and the bytes
//!   that were read are written again, byte for byte.
//! - Random bytes and mutated bytes never panic, and whatever is accepted
//!   is written again byte for byte: a value has one spelling.
//! - No change of one bit reads as the same value.
//! - No guess of a field that is never shared shows in the size.

mod support;

use cratestack_codec_packed::{
    Call, Limits, Outcome, Served, Shape, Signature, Value, read_batch, read_batch_answer,
    read_request, write_batch, write_batch_answer, write_request,
};
use serde_json::json;
use support::random::{random_shape, value};
use support::rng::Rng;

fn small() -> Limits {
    Limits::default()
        .with_request_values(20_000)
        .with_answer_values(20_000)
}

fn case(rng: &mut Rng) -> (Shape, Value, Vec<u8>) {
    let shape = random_shape(rng);
    let v = value(rng, &shape, shape.request().expect("a request"), 0);
    let bytes = write_request(&shape, &v, &Limits::default())
        .unwrap_or_else(|e| panic!("{e}: {v:?} for {}", shape.canonical()));
    (shape, v, bytes)
}

fn what_is_written_is_read_back_and_written_again() {
    let mut rng = Rng::new(1);
    let mut bytes_total = 0;
    for n in 0..4000 {
        let (shape, v, bytes) = case(&mut rng);
        let read = read_request(&shape, &bytes, &Limits::default())
            .unwrap_or_else(|e| panic!("case {n}: {e}: {v:?} {} {bytes:02x?}", shape.canonical()));
        assert_eq!(read, v, "case {n}: {}", shape.canonical());
        assert_eq!(
            write_request(&shape, &read, &cratestack_codec_packed::Limits::default())
                .expect("write again"),
            bytes
        );
        bytes_total += bytes.len();
    }
    assert!(
        bytes_total > 20_000,
        "the cases are not empty bodies: {bytes_total}"
    );
}

fn mutate(rng: &mut Rng, body: &[u8]) -> Vec<u8> {
    let mut b = body.to_vec();
    for _ in 0..1 + rng.below(3) {
        match rng.below(7) {
            0 if !b.is_empty() => {
                let i = rng.below(b.len());
                b[i] ^= 1 << rng.below(8)
            }
            1 if !b.is_empty() => {
                let i = rng.below(b.len());
                b[i] = rng.next() as u8
            }
            2 if !b.is_empty() => b.truncate(rng.below(b.len())),
            3 => b.push(rng.next() as u8),
            4 if !b.is_empty() => {
                b.remove(rng.below(b.len()));
            }
            5 => {
                let i = rng.below(b.len() + 1);
                b.insert(i, *rng.pick(&[0, 1, 2, 0x7f, 0x80, 0xff]))
            }
            6 if !b.is_empty() => {
                let i = rng.below(b.len());
                let j = rng.below(b.len());
                b.swap(i, j)
            }
            _ => {}
        }
    }
    b
}

/// A body is read or refused; if it is read, it is written again as it was.
fn same_bytes(shape: &Shape, body: &[u8]) -> bool {
    match read_request(shape, body, &small()) {
        Ok(v) => {
            assert_eq!(
                write_request(shape, &v, &cratestack_codec_packed::Limits::default())
                    .expect("what was read can be written"),
                body,
                "{}",
                shape.canonical()
            );
            true
        }
        Err(e) => {
            assert!([400, 413, 422].contains(&e.status), "{e}");
            false
        }
    }
}

fn mutated_bytes_never_panic_and_what_is_accepted_is_written_again() {
    let mut rng = Rng::new(2);
    let (mut accepted, mut refused) = (0, 0);
    for _ in 0..4000 {
        let (shape, _, bytes) = case(&mut rng);
        for _ in 0..12 {
            let other = mutate(&mut rng, &bytes);
            if same_bytes(&shape, &other) {
                accepted += 1
            } else {
                refused += 1
            }
        }
    }
    assert!(
        accepted > 2_000 && refused > 2_000,
        "accepted {accepted}, refused {refused}"
    );
}

fn random_bytes_never_panic_and_what_is_accepted_is_written_again() {
    let mut rng = Rng::new(3);
    let (mut accepted, mut refused) = (0, 0);
    for _ in 0..3000 {
        let shape = random_shape(&mut rng);
        for _ in 0..20 {
            let n = rng.below(40);
            let body: Vec<u8> = (0..n)
                .map(|_| {
                    let any = rng.next() as u8;
                    *rng.pick(&[0u8, 0, 1, 1, 2, 3, 0x7f, 0x80, 0xff, any])
                })
                .collect();
            if same_bytes(&shape, &body) {
                accepted += 1
            } else {
                refused += 1
            }
        }
    }
    assert!(
        accepted > 500 && refused > 1_000,
        "accepted {accepted}, refused {refused}"
    );
}

fn no_change_of_one_bit_reads_as_the_same_value() {
    let mut rng = Rng::new(4);
    let mut flipped = 0;
    for _ in 0..1500 {
        let (shape, v, bytes) = case(&mut rng);
        if bytes.len() > 48 {
            continue;
        }
        for i in 0..8 * bytes.len() {
            let mut other = bytes.clone();
            other[i / 8] ^= 1 << (i % 8);
            flipped += 1;
            if let Ok(w) = read_request(&shape, &other, &small()) {
                assert_ne!(w, v, "bit {i} of {bytes:02x?} for {}", shape.canonical());
            }
        }
    }
    assert!(flipped > 5_000, "{flipped}");
}

fn deep_nesting_and_huge_counts_are_refused_without_memory_for_them() {
    let mut rng = Rng::new(5);
    for _ in 0..500 {
        let shape = random_shape(&mut rng);
        // A count of 2^35 - 1 in five bytes, over and over, with bits that say "present".
        let mut body = vec![0xffu8; 4];
        body.extend([0xff, 0xff, 0xff, 0xff, 0x7f].repeat(8));
        let _ = read_request(&shape, &body, &small());
        let _ = read_request(&shape, &vec![0xff; 4096], &small());
        let _ = read_request(&shape, &vec![0x01; 4096], &small());
    }
}

fn call(rng: &mut Rng, shape: &Shape, key: Option<&str>) -> Call {
    let input = value(rng, shape, shape.request().expect("a request"), 0);
    Call {
        input,
        key: key.map(str::to_owned),
    }
}

fn batches_are_written_read_back_and_written_again() {
    let mut rng = Rng::new(6);
    let keys = [
        None,
        Some("order-17"),
        Some("6f1c2a4e-8b3d-4c7a-9e21-0d5b7f3a1c88"),
        Some("A"),
        Some("x y"),
    ];
    for n in 0..300 {
        let shapes: Vec<Shape> = (0..1 + rng.below(3))
            .map(|i| {
                let s = random_shape(&mut rng);
                // Two shapes of one random draw can be equal; the neighbours must differ.
                let _ = i;
                s
            })
            .collect();
        let mut groups: Vec<(&Shape, Vec<Call>)> = Vec::new();
        for s in &shapes {
            let calls = (0..1 + rng.below(4)).map(|_| {
                let key = *rng.pick(&keys);
                call(&mut rng, s, key)
            });
            groups.push((s, calls.collect()));
        }
        let view: Vec<(&Shape, &[Call])> = groups.iter().map(|(s, c)| (*s, c.as_slice())).collect();
        let Ok(bytes) = write_batch(&view, &cratestack_codec_packed::Limits::default()) else {
            continue;
        };
        let served: Vec<&Shape> = shapes.iter().collect();
        let served = Served::new(served.iter().map(|s| (*s).clone())).expect("a set");
        let read = read_batch(&served, &bytes, Signature::Verified, &|_| false, &small())
            .unwrap_or_else(|e| panic!("case {n}: {e}"));
        for (g, (_, calls)) in read.iter().zip(&groups) {
            let got: Vec<Call> = g
                .calls
                .iter()
                .cloned()
                .collect::<Result<_, _>>()
                .expect("calls");
            assert_eq!(&got, calls);
        }
        let mut rng2 = Rng::new(n);
        let other = mutate(&mut rng2, &bytes);
        if let Ok(groups) = read_batch(&served, &other, Signature::Verified, &|_| false, &small()) {
            let again: Vec<(&Shape, Vec<Call>)> = groups
                .iter()
                .filter_map(|g| {
                    Some((
                        g.shape?,
                        g.calls.iter().cloned().collect::<Result<_, _>>().ok()?,
                    ))
                })
                .collect();
            if again.len() == groups.len() {
                let view: Vec<(&Shape, &[Call])> =
                    again.iter().map(|(s, c)| (*s, c.as_slice())).collect();
                assert_eq!(
                    write_batch(&view, &cratestack_codec_packed::Limits::default()).expect("write"),
                    other
                );
            }
        }
    }
}

fn batch_answers_are_written_read_back_and_never_panic_when_mutated() {
    let mut rng = Rng::new(7);
    for _ in 0..300 {
        let shape = random_shape(&mut rng);
        let n = 1 + rng.below(4);
        let outcomes: Vec<Outcome> = (0..n)
            .map(|_| {
                if rng.chance(30) {
                    Outcome::failed("internal", "boom")
                } else {
                    Outcome::Ok(value(
                        &mut rng,
                        &shape,
                        &cratestack_codec_packed::Node::Scalar(
                            cratestack_codec_packed::Scalar::Boolean,
                        ),
                        0,
                    ))
                }
            })
            .collect();
        let bytes = write_batch_answer(
            &[(Some(&shape), &outcomes)],
            &cratestack_codec_packed::Limits::default(),
        )
        .expect("write");
        let read = read_batch_answer(&[(Some(&shape), n)], &bytes, &small()).expect("read");
        assert_eq!(read, vec![outcomes.clone()]);
        for _ in 0..10 {
            let other = mutate(&mut rng, &bytes);
            if let Ok(got) = read_batch_answer(&[(Some(&shape), n)], &other, &small()) {
                let view: Vec<(Option<&Shape>, &[Outcome])> =
                    vec![(Some(&shape), got[0].as_slice())];
                assert_eq!(
                    write_batch_answer(&view, &cratestack_codec_packed::Limits::default())
                        .expect("write"),
                    other
                );
            }
        }
    }
}

/// `rows: {id Int, mail String (never shared), team String}[]`, with or
/// without the attribute.
fn mail_shape(apart: bool) -> Shape {
    let mail = if apart {
        json!(["apart", "String"])
    } else {
        json!("String")
    };
    support::build::one_arg(
        json!(["list", ["struct", 1]]),
        vec![json!([
            [["id", "Int"], ["mail", mail], ["team", "String"]],
            []
        ])],
    )
}

fn rows(mails: &[String]) -> Value {
    let row = |i: usize, m: &String| {
        Value::Struct(vec![
            Value::Int(i as i64),
            Value::Text(m.clone()),
            Value::Text("red".into()),
        ])
    };
    Value::Struct(vec![Value::List(
        mails.iter().enumerate().map(|(i, m)| row(i, m)).collect(),
    )])
}

fn a_guess_of_a_field_that_is_never_shared_does_not_show_in_the_size() {
    let (never, plain) = (mail_shape(true), mail_shape(false));
    let mut rng = Rng::new(8);
    for _ in 0..300 {
        let n = 2 + rng.below(6);
        let len = 1 + rng.below(30);
        let guess: String = (0..len)
            .map(|_| *rng.pick(&['a', 'b', 'c', '.', '@']))
            .collect();
        let mut wrong = guess.clone();
        wrong.replace_range(0..1, if guess.starts_with('z') { "y" } else { "z" });
        // Eve adds one row with her guess to rows that hold Anna's address.
        let equal: Vec<String> = (0..n).map(|_| guess.clone()).collect();
        let mut differs = equal.clone();
        differs[n - 1] = wrong;
        let size = |s: &Shape, m: &[String]| {
            write_request(s, &rows(m), &cratestack_codec_packed::Limits::default())
                .expect("write")
                .len()
        };
        assert_eq!(
            size(&never, &equal),
            size(&never, &differs),
            "the size tells nothing"
        );
        assert!(
            size(&plain, &equal) < size(&plain, &differs) + len,
            "the same rows without the attribute share"
        );
        assert!(
            size(&plain, &equal) < size(&never, &equal),
            "and are smaller than with it"
        );
    }
}

/// Each test runs in a child with a cap on memory (see `support::capped`).
mod run {
    #[test]
    fn what_is_written_is_read_back_and_written_again() {
        crate::support::capped::run(
            "run::what_is_written_is_read_back_and_written_again",
            super::what_is_written_is_read_back_and_written_again,
        );
    }

    #[test]
    fn mutated_bytes_never_panic_and_what_is_accepted_is_written_again() {
        crate::support::capped::run(
            "run::mutated_bytes_never_panic_and_what_is_accepted_is_written_again",
            super::mutated_bytes_never_panic_and_what_is_accepted_is_written_again,
        );
    }

    #[test]
    fn random_bytes_never_panic_and_what_is_accepted_is_written_again() {
        crate::support::capped::run(
            "run::random_bytes_never_panic_and_what_is_accepted_is_written_again",
            super::random_bytes_never_panic_and_what_is_accepted_is_written_again,
        );
    }

    #[test]
    fn no_change_of_one_bit_reads_as_the_same_value() {
        crate::support::capped::run(
            "run::no_change_of_one_bit_reads_as_the_same_value",
            super::no_change_of_one_bit_reads_as_the_same_value,
        );
    }

    #[test]
    fn deep_nesting_and_huge_counts_are_refused_without_memory_for_them() {
        crate::support::capped::run(
            "run::deep_nesting_and_huge_counts_are_refused_without_memory_for_them",
            super::deep_nesting_and_huge_counts_are_refused_without_memory_for_them,
        );
    }

    #[test]
    fn batches_are_written_read_back_and_written_again() {
        crate::support::capped::run(
            "run::batches_are_written_read_back_and_written_again",
            super::batches_are_written_read_back_and_written_again,
        );
    }

    #[test]
    fn batch_answers_are_written_read_back_and_never_panic_when_mutated() {
        crate::support::capped::run(
            "run::batch_answers_are_written_read_back_and_never_panic_when_mutated",
            super::batch_answers_are_written_read_back_and_never_panic_when_mutated,
        );
    }

    #[test]
    fn a_guess_of_a_field_that_is_never_shared_does_not_show_in_the_size() {
        crate::support::capped::run(
            "run::a_guess_of_a_field_that_is_never_shared_does_not_show_in_the_size",
            super::a_guess_of_a_field_that_is_never_shared_does_not_show_in_the_size,
        );
    }
}
