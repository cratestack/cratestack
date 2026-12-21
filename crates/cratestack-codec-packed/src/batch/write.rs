//! The request of a batch.

use super::{Call, is_text_key, is_uuid_text, uuid_bytes};
use crate::error::WriteError;
use crate::limits::Limits;
use crate::shape::Shape;
use crate::value::Value;
use crate::write::{Out, Writer};

fn fail<T>(reason: &str) -> Result<T, WriteError> {
    Err(WriteError {
        path: String::new(),
        reason: reason.to_owned(),
    })
}

/// The groups in the order to run. Neighbouring groups of one operation are
/// one group, so a batch has one spelling; a batch holds at least two calls,
/// and no stream or subscription, because they cannot run in one.
pub fn write_batch(groups: &[(&Shape, &[Call])], limits: &Limits) -> Result<Vec<u8>, WriteError> {
    let calls: usize = groups.iter().map(|(_, c)| c.len()).sum();
    if calls < 2 || calls as u64 > limits.calls() {
        return fail("a batch holds at least 2 calls, and no more than the limit");
    }
    if groups
        .windows(2)
        .any(|w| w[0].0.prefix() == w[1].0.prefix())
    {
        return fail("neighbouring groups of one operation are one group");
    }
    let mut out = Out::new();
    out.varint(groups.len() as u128);
    // One budget for every group of the message, as the reader has it.
    let mut left = limits.request_values();
    for (shape, calls) in groups {
        if calls.is_empty() || shape.is_streamed() {
            return fail("a group without calls, or of a stream");
        }
        left = left.checked_sub(calls.len() as u64).map_or_else(
            || fail("the message stands for more values than the limit allows"),
            Ok,
        )?;
        let body = group(shape, calls, limits, &mut left)?;
        out.raw(&shape.prefix());
        out.varint(calls.len() as u128);
        out.varint(body.len() as u128);
        out.raw(&body);
    }
    Ok(out.into_bytes())
}

fn group(
    shape: &Shape,
    calls: &[Call],
    limits: &Limits,
    left: &mut u64,
) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::new(shape, limits, *left);
    let mut out = Out::new();
    let keyed = calls.iter().any(|c| c.key.is_some());
    out.bit(keyed);
    if keyed {
        for c in calls {
            out.bit(c.key.is_some());
            if let Some(key) = &c.key {
                key_bits(&w, &mut out, key)?;
            }
        }
    }
    let inputs: Vec<&Value> = calls.iter().map(|c| &c.input).collect();
    // Each call has its own 422 for a number of an open enum that this shape's list
    // does not hold, and a writer sends no call that a single call would not be.
    for c in &inputs {
        if let Err(e) = crate::check::open_numbers(shape, shape.request(), c) {
            return w.fail(e.reason);
        }
    }
    match shape.request() {
        Some(node) => w.run(&mut out, node, &inputs, None, true)?,
        None if inputs.iter().all(|v| **v == Value::Null) => {}
        None => return fail("this operation takes no request"),
    }
    *left = w.left;
    Ok(out.into_bytes())
}

fn key_bits(w: &Writer<'_>, out: &mut Out, key: &str) -> Result<(), WriteError> {
    if is_uuid_text(key) {
        out.bit(false);
        out.raw(&uuid_bytes(key).unwrap_or_default());
    } else if is_text_key(key) {
        out.bit(true);
        w.length(out, key.len())?;
        out.raw(key.as_bytes());
    } else {
        return fail("not an idempotency key");
    }
    Ok(())
}
