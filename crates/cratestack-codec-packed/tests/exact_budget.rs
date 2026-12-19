//! The writer charges the budget while it writes, as the reader does, and not
//! by reading back. So for any value the least budget that the reader needs
//! is the least that the writer needs: at it both accept, one below both refuse.

mod support;

use cratestack_codec_packed::{
    Call, Limits, Served, Shape, Value, read_answer, read_batch, read_request, write_answer,
    write_batch, write_request,
};
use support::random::{random_shape, random_shape_answer, value};
use support::rng::Rng;

/// The least `b` below `hi` for which `accepts(b)` holds, when it holds at `hi`.
fn least(hi: u64, accepts: impl Fn(u64) -> bool) -> u64 {
    let (mut lo, mut hi) = (0, hi);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if accepts(mid) { hi = mid } else { lo = mid + 1 }
    }
    lo
}

#[test]
fn a_request_needs_the_same_budget_to_be_written_and_to_be_read() {
    let mut rng = Rng::new(31);
    let mut tight = 0;
    for n in 0..1500 {
        let shape = random_shape(&mut rng);
        let v = value(&mut rng, &shape, shape.request().expect("request"), 0);
        let with = |b: u64| Limits {
            request_values: b,
            ..Limits::default()
        };
        let Ok(bytes) = write_request(&shape, &v, &Limits::default()) else {
            continue;
        };
        let b = least(1 << 20, |b| read_request(&shape, &bytes, &with(b)).is_ok());
        assert_eq!(
            write_request(&shape, &v, &with(b)).as_ref(),
            Ok(&bytes),
            "case {n} at {b}: {}",
            shape.canonical()
        );
        if b > 0 {
            assert!(
                write_request(&shape, &v, &with(b - 1)).is_err(),
                "case {n} one below {b}: {}",
                shape.canonical()
            );
            tight += 1;
        }
    }
    assert!(tight > 1000, "{tight}");
}

#[test]
fn an_answer_needs_the_same_budget_to_be_written_and_to_be_read() {
    let mut rng = Rng::new(32);
    for n in 0..1500 {
        let shape = random_shape_answer(&mut rng);
        let v = value(&mut rng, &shape, shape.response(), 0);
        let with = |b: u64| Limits {
            answer_values: b,
            ..Limits::default()
        };
        let Ok(bytes) = write_answer(&shape, None, &v, &Limits::default()) else {
            continue;
        };
        let b = least(1 << 22, |b| read_answer(&shape, &bytes, &with(b)).is_ok());
        assert_eq!(
            write_answer(&shape, None, &v, &with(b)).as_ref(),
            Ok(&bytes),
            "case {n} at {b}"
        );
        if b > 0 {
            assert!(
                write_answer(&shape, None, &v, &with(b - 1)).is_err(),
                "case {n} one below {b}"
            );
        }
    }
}

#[test]
fn a_batch_needs_the_same_budget_to_be_written_and_to_be_read() {
    let mut rng = Rng::new(33);
    let keys = [None, Some("order-17")];
    let mut tight = 0;
    for n in 0..400 {
        let shapes: Vec<Shape> = (0..1 + rng.below(3))
            .map(|_| random_shape(&mut rng))
            .collect();
        let mut groups: Vec<(&Shape, Vec<Call>)> = Vec::new();
        for s in &shapes {
            let calls = (0..1 + rng.below(4)).map(|_| {
                let key = keys[rng.below(2)].map(str::to_owned);
                Call {
                    input: value(&mut rng, s, s.request().expect("request"), 0),
                    key,
                }
            });
            groups.push((s, calls.collect()));
        }
        let view: Vec<(&Shape, &[Call])> = groups.iter().map(|(s, c)| (*s, c.as_slice())).collect();
        let Ok(bytes) = write_batch(&view, &Limits::default()) else {
            continue;
        };
        let served: Vec<&Shape> = shapes.iter().collect();
        let served = Served::new(&served).expect("a set");
        let with = |b: u64| Limits {
            request_values: b,
            ..Limits::default()
        };
        let b = least(1 << 20, |b| {
            read_batch(&served, &bytes, true, &|_| false, &with(b)).is_ok()
        });
        assert_eq!(
            write_batch(&view, &with(b)).as_ref(),
            Ok(&bytes),
            "case {n} at {b}"
        );
        if b > 0 {
            assert!(
                write_batch(&view, &with(b - 1)).is_err(),
                "case {n} one below {b}"
            );
            tight += 1;
        }
    }
    assert!(tight > 200, "{tight}");
}

#[test]
fn what_is_written_reads_back_with_the_limits_it_was_written_with() {
    let mut rng = Rng::new(34);
    for _ in 0..1000 {
        let shape = random_shape(&mut rng);
        let v: Value = value(&mut rng, &shape, shape.request().expect("request"), 0);
        let limits = Limits {
            request_values: 1 + rng.below(400) as u64,
            ..Limits::default()
        };
        if let Ok(bytes) = write_request(&shape, &v, &limits) {
            assert_eq!(read_request(&shape, &bytes, &limits), Ok(v));
        }
    }
}
