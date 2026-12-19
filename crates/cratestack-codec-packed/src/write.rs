//! The writer: a [`Value`] and a shape to the one spelling of its bytes.
//!
//! The writer refuses what the reader would refuse: a value outside its type,
//! a struct deeper than 128, a selection of everything, and a body that stands
//! for more values than the default limits allow (it reads what it wrote
//! back to know, so the two cannot drift). Whatever it returns reads back as
//! the same value. A server that raised its own limits still reads what a
//! client with the default ones wrote.

mod out;
mod run;
mod scalar;
mod selection;
mod wrappers;

use std::collections::HashMap;
use std::rc::Rc;

pub(crate) use out::Out;

use crate::error::Refused;
use crate::limits::Limits;

use crate::error::WriteError;
use crate::read::{answer_node, item_node, read_answer, read_block, read_request};
use crate::shape::{Node, Shape};
use crate::value::{Selection, Value};

/// What one write needs: the shape, the path of the field being written
/// (for an error), and the bytes of values written alone, so that a column is
/// compared with one pass over each value and no more.
pub(crate) struct Writer<'s> {
    pub(crate) shape: &'s Shape,
    pub(crate) path: Vec<&'s str>,
    depth: u32,
    pub(crate) holds: crate::apart::Cache,
    memo: HashMap<(usize, usize, usize), Rc<Vec<u8>>>,
}

impl<'s> Writer<'s> {
    pub(crate) fn new(shape: &'s Shape) -> Self {
        Self {
            shape,
            path: Vec::new(),
            depth: 0,
            holds: HashMap::new(),
            memo: HashMap::new(),
        }
    }

    pub(crate) fn fail<T>(&self, reason: impl Into<String>) -> Result<T, WriteError> {
        Err(WriteError::new(&self.path, reason))
    }

    /// One answer: the mark of a selection, then the value.
    pub(crate) fn answer(
        &mut self,
        out: &mut Out,
        sel: Option<&Selection>,
        value: &Value,
    ) -> Result<(), WriteError> {
        self.mark(out, sel)?;
        self.run(out, &answer_node(self.shape), &[value], sel, true)
    }
}

/// Reads back what was written, with the default limits. A 422 is the
/// server's own list of numbers and no fault of the bytes, so it does not count.
pub(crate) fn readable(read: Result<(), Refused>) -> Result<(), WriteError> {
    match read {
        Err(e) if e.status != 422 => Err(WriteError {
            path: String::new(),
            reason: format!("the reader would refuse it: {}", e.reason),
        }),
        _ => Ok(()),
    }
}

/// A request, alone. A request that is `null` in the shape has no body.
pub fn write_request(shape: &Shape, value: &Value) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::new(shape);
    let mut out = Out::new();
    match shape.request() {
        None if *value == Value::Null => {}
        None => return w.fail("this operation takes no request"),
        Some(node) => w.run(&mut out, node, &[value], None, true)?,
    }
    let bytes = out.into_bytes();
    readable(read_request(shape, &bytes, &Limits::default()).map(|_| ()))?;
    Ok(bytes)
}

/// An answer, alone, cut down to `selection` when the shape allows it.
pub fn write_answer(
    shape: &Shape,
    selection: Option<&Selection>,
    value: &Value,
) -> Result<Vec<u8>, WriteError> {
    let mut out = Out::new();
    Writer::new(shape).answer(&mut out, selection, value)?;
    let bytes = out.into_bytes();
    readable(read_answer(shape, &bytes, &Limits::default()).map(|_| ()))?;
    Ok(bytes)
}

/// One block of a stream: the mark of a selectable answer, how many items,
/// then their run. A block has at least one item.
pub fn write_block(
    shape: &Shape,
    selection: Option<&Selection>,
    rows: &[Value],
) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::new(shape);
    if rows.is_empty() {
        return w.fail("a block holds at least one item");
    }
    let mut out = Out::new();
    w.mark(&mut out, selection)?;
    out.varint(rows.len() as u128);
    let refs: Vec<&Value> = rows.iter().collect();
    let node: Node = item_node(shape);
    w.run(&mut out, &node, &refs, selection, true)?;
    let bytes = out.into_bytes();
    readable(read_block(shape, &bytes, &Limits::default()).map(|_| ()))?;
    Ok(bytes)
}
