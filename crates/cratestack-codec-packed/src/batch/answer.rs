//! The answer of a batch. It repeats no digest and no count,
//! because the client knows what it asked.

use crate::cbor;
use crate::error::{Refused, WriteError};
use crate::limits::{Budget, Limits};
use crate::read::{Cursor, Reader};
use crate::shape::Shape;
use crate::value::{Selection, Value};
use crate::write::{Out, Writer};

/// What one call of a batch gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The answer, whole rows when the shape can be cut down.
    Ok(Value),
    /// The answer of a shape that was cut down to a selection. A batch answer
    /// needs a place for it: without this a batch answer could neither be
    /// written with a selection nor give one back.
    Selected(Selection, Value),
    /// The `RpcErrorBody` of a failed call, as the checked bytes of
    /// `to_deterministic_cbor`.
    Failed(Vec<u8>),
}

impl Outcome {
    /// A failed call with the two keys every error has.
    pub fn failed(code: &str, message: &str) -> Outcome {
        let mut b = vec![0xa2];
        for text in ["code", code, "message", message] {
            head_of_text(&mut b, text.len());
            b.extend_from_slice(text.as_bytes());
        }
        Outcome::Failed(b)
    }
}

fn head_of_text(b: &mut Vec<u8>, len: usize) {
    match len {
        0..=23 => b.push(0x60 | len as u8),
        24..=255 => b.extend_from_slice(&[0x78, len as u8]),
        256..=65535 => b.extend_from_slice(&[&[0x79][..], &(len as u16).to_be_bytes()].concat()),
        _ => b.extend_from_slice(&[&[0x7a][..], &(len as u32).to_be_bytes()].concat()),
    }
}

/// One entry for each group the request had, in order: its shape (`None` for
/// a digest the server did not know, whose calls all failed) and the outcome
/// of each call.
pub fn write_batch_answer(
    groups: &[(Option<&Shape>, &[Outcome])],
    limits: &Limits,
) -> Result<Vec<u8>, WriteError> {
    let mut out = Out::new();
    // One budget for every group of the message, as the reader has it.
    let mut left = limits.answer_values();
    for (shape, outcomes) in groups {
        if outcomes.is_empty() {
            return Err(WriteError {
                path: String::new(),
                reason: "a group without calls".into(),
            });
        }
        left = left
            .checked_sub(outcomes.len() as u64)
            .ok_or_else(|| WriteError {
                path: String::new(),
                reason: "the message stands for more values than the limit allows".into(),
            })?;
        let failed = |o: &Outcome| matches!(o, Outcome::Failed(_));
        out.bit(outcomes.iter().any(failed));
        if outcomes.iter().any(failed) {
            outcomes.iter().for_each(|o| out.bit(failed(o)));
        }
        for o in outcomes.iter().filter(|o| !failed(o)) {
            let Some(shape) = shape else {
                return Err(WriteError {
                    path: String::new(),
                    reason: "an answer without a shape".into(),
                });
            };
            let (sel, value) = match o {
                Outcome::Selected(sel, value) => (Some(sel), value),
                Outcome::Ok(value) => (None, value),
                Outcome::Failed(_) => continue,
            };
            let mut w = Writer::new(shape, limits, left);
            w.answer(&mut out, sel, value)?;
            left = w.left;
        }
        for o in outcomes.iter() {
            if let Outcome::Failed(b) = o {
                cbor::check_error(b, limits.depth()).map_err(|e| WriteError {
                    path: String::new(),
                    reason: e.reason,
                })?;
                out.varint(b.len() as u128);
                out.raw(b);
            }
        }
    }
    Ok(out.into_bytes())
}

/// What the client asked: for each group its shape (`None` when the digest was
/// one the server may not know) and the number of its calls.
pub fn read_batch_answer(
    asked: &[(Option<&Shape>, usize)],
    body: &[u8],
    limits: &Limits,
) -> Result<Vec<Vec<Outcome>>, Refused> {
    let mut budget = Budget::new(limits.answer_values());
    let mut cursor = Cursor::new(body);
    let mut out = Vec::with_capacity(asked.len());
    for (shape, n) in asked {
        budget.spend(*n as u64)?;
        out.push(group(&mut cursor, *shape, *n, &mut budget, limits)?);
    }
    cursor.end()?;
    Ok(out)
}

/// One group of the answer: one bit for whether any call failed, if so one
/// for each call, then the good answers one after another, each written
/// alone, then the errors.
fn group(
    cursor: &mut Cursor<'_>,
    shape: Option<&Shape>,
    n: usize,
    budget: &mut Budget,
    limits: &Limits,
) -> Result<Vec<Outcome>, Refused> {
    let mut failed = vec![false; n];
    if cursor.bit()? {
        for f in failed.iter_mut() {
            *f = cursor.bit()?;
        }
        if !failed.iter().any(|f| *f) {
            return Err(Refused::invalid(
                "a group that says calls failed has no failed call",
            ));
        }
    }
    let good = failed.iter().filter(|f| !**f).count();
    let mut answers = Vec::with_capacity(good);
    if good > 0 {
        let Some(shape) = shape else {
            return Err(Refused::invalid(
                "an answer for an operation this client did not ask for",
            ));
        };
        let mut r = Reader::new(shape, cursor, budget, limits);
        for _ in 0..good {
            answers.push(match r.answer()? {
                (None, value) => Outcome::Ok(value),
                (Some(sel), value) => Outcome::Selected(sel, value),
            });
        }
    }
    let mut answers = answers.into_iter();
    let mut out = Vec::with_capacity(n);
    for f in failed {
        if f {
            let len = cursor.count()?;
            let bytes = cursor.take(len)?;
            cbor::check_error(bytes, limits.depth())?;
            out.push(Outcome::Failed(bytes.to_vec()));
        } else {
            out.extend(answers.next());
        }
    }
    Ok(out)
}
