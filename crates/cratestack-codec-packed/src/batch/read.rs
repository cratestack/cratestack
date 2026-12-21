//! A batch is read in two passes, the frame of all
//! groups first, and then the groups one by one.

use super::{Call, is_text_key, is_uuid_text, uuid_text};
use crate::check;
use crate::error::Refused;
use crate::limits::{Budget, Limits};
use crate::read::{Cursor, Reader};
use crate::served::Served;
use crate::shape::Shape;
use crate::value::Value;

/// Whether the layer above checked the signature of the request. An enum and not
/// a `bool`, so that a stray `true` cannot skip the 401 for an operation that must
/// be signed: `Missing` is the one value that refuses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signature {
    /// The request was signed, and the signature is good.
    Verified,
    /// The request has no signature, or it was not checked.
    Missing,
}

/// One group of a batch: the calls of one operation, in order.
#[derive(Debug)]
pub struct Group<'a> {
    pub prefix: [u8; 8],
    /// `None` for a digest the server does not serve, and for a stream or a
    /// subscription, which cannot run in a batch.
    pub shape: Option<&'a Shape>,
    /// Each call has its own outcome: the call, or its 422 (a number of an
    /// open enum this server does not know) or its 426 (an unknown digest).
    /// The other calls run.
    pub calls: Vec<Result<Call, Refused>>,
}

struct Frame<'b> {
    prefix: [u8; 8],
    calls: u64,
    body: &'b [u8],
}

/// Every group, or a refusal of the whole batch.
///
/// `served` is every shape the server serves, streams included, because of
/// the 401: a caller without a signature learns nothing about an operation
/// that must be signed. Nothing runs when any group is broken.
pub fn read_batch<'a>(
    served: &'a Served,
    body: &[u8],
    signature: Signature,
    must_sign: &dyn Fn(&Shape) -> bool,
    limits: &Limits,
) -> Result<Vec<Group<'a>>, Refused> {
    let frame = frame(body, limits)?;
    if signature == Signature::Missing
        && frame
            .iter()
            .any(|f| served.get(&f.prefix).is_some_and(must_sign))
    {
        return Err(Refused::unauthenticated());
    }
    let mut budget = Budget::new(limits.request_values());
    let mut out = Vec::with_capacity(frame.len());
    for f in &frame {
        budget.spend(f.calls)?;
        let n = usize::try_from(f.calls)
            .map_err(|_| Refused::unprocessable("more calls than this machine can hold"))?;
        let shape = served.get(&f.prefix).filter(|s| !s.is_streamed());
        let calls = match shape {
            None => unknown(n),
            Some(s) => group(s, f, n, &mut budget, limits)?,
        };
        out.push(Group {
            prefix: f.prefix,
            shape,
            calls,
        });
    }
    Ok(out)
}

fn unknown(n: usize) -> Vec<Result<Call, Refused>> {
    (0..n)
        .map(|_| Err(Refused::unsupported("no operation of this shape is served")))
        .collect()
}

/// The first pass: the digest, the count and the length of each group, and
/// nothing of what is inside.
fn frame<'b>(body: &'b [u8], limits: &Limits) -> Result<Vec<Frame<'b>>, Refused> {
    let mut r = Cursor::new(body);
    let groups = r.varint(5)?;
    let mut frames: Vec<Frame<'b>> = Vec::new();
    for _ in 0..groups {
        let mut prefix = [0u8; 8];
        prefix.copy_from_slice(r.take(8)?);
        if frames.last().is_some_and(|f| f.prefix == prefix) {
            return Err(Refused::invalid("two neighbouring groups have one digest"));
        }
        let calls = r.varint(5)?;
        if calls == 0 {
            return Err(Refused::invalid("a group without calls"));
        }
        let n = r.count()?;
        // Compared as numbers, and made a length only after the limit was looked at,
        // so that the status does not depend on the width of `usize`.
        let calls = u64::try_from(calls).unwrap_or(u64::MAX);
        frames.push(Frame {
            prefix,
            calls,
            body: r.take(n)?,
        });
    }
    r.end()?;
    let calls = frames
        .iter()
        .fold(0u64, |sum, f| sum.saturating_add(f.calls));
    if calls < 2 {
        return Err(Refused::invalid("a batch holds at least two calls"));
    }
    if calls > limits.calls() {
        return Err(Refused::unprocessable(format!(
            "more than {} calls",
            limits.calls()
        )));
    }
    Ok(frames)
}

/// The second pass for one group: the keys, then the inputs as one run.
fn group(
    shape: &Shape,
    f: &Frame<'_>,
    n: usize,
    budget: &mut Budget,
    limits: &Limits,
) -> Result<Vec<Result<Call, Refused>>, Refused> {
    let mut cursor = Cursor::new(f.body);
    let mut r = Reader::new(shape, &mut cursor, budget, limits);
    let keys = keys(&mut r, n)?;
    let inputs = match shape.request() {
        Some(node) => r.run(node, n, None, true)?,
        None => vec![Value::Null; n],
    };
    r.end()?;
    Ok(inputs
        .into_iter()
        .zip(keys)
        .map(|(input, key)| {
            check::open_numbers(shape, shape.request(), &input)?;
            Ok(Call { input, key })
        })
        .collect())
}

/// One bit says whether any call has a key. If so, each call has a bit for
/// its key, and then a bit for the kind: 0 a Uuid of 16 bytes, 1 a text.
fn keys(r: &mut Reader<'_, '_>, n: usize) -> Result<Vec<Option<String>>, Refused> {
    let mut keys = vec![None; n];
    if !r.bit()? {
        return Ok(keys);
    }
    for key in keys.iter_mut() {
        if !r.bit()? {
            continue;
        }
        *key = Some(if r.bit()? {
            let len = r.count()?;
            let text = std::str::from_utf8(r.take(len)?)
                .map_err(|_| Refused::invalid("text is not UTF-8"))?;
            if is_uuid_text(text) {
                return Err(Refused::invalid("a Uuid key is written as text"));
            }
            if !is_text_key(text) {
                return Err(Refused::invalid(
                    "a text key is not 1 to 255 characters of ASCII",
                ));
            }
            text.to_owned()
        } else {
            let mut id = [0u8; 16];
            id.copy_from_slice(r.take(16)?);
            uuid_text(&id)
        });
    }
    if keys.iter().all(Option::is_none) {
        return Err(Refused::invalid("a group that says it has keys has none"));
    }
    Ok(keys)
}
