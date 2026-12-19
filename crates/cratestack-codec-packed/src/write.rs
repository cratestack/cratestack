//! The writer: a [`Value`] and a shape to the one spelling of its bytes.
//!
//! The writer refuses what a reader with the same `Limits` would refuse: a
//! value outside its type, a struct deeper than the limit, a selection of
//! everything, and a body that stands for more values than the limits allow
//! (it charges the same budget as it writes; a test reads what it wrote back, so
//! the two cannot drift). Whatever it returns reads back as the same value. A server that raised its limits for an
//! operation passes the same limits to its writer, so it can write what it reads.

mod out;
mod run;
mod scalar;
mod selection;
mod wrappers;

use std::collections::HashMap;
use std::rc::Rc;

pub(crate) use out::Out;

use crate::limits::Limits;

use crate::error::WriteError;
use crate::read::{answer_node, item_node};
use crate::shape::{Node, Shape};
use crate::value::{Selection, Value};

/// What one write needs: the shape, the path of the field being written
/// (for an error), and the bytes of values written alone, so that a column is
/// compared with one pass over each value and no more.
pub(crate) struct Writer<'s> {
    pub(crate) shape: &'s Shape,
    pub(crate) path: Vec<&'s str>,
    pub(crate) limits: Limits,
    /// The values the message may still stand for, charged as the reader charges
    /// them, so that the writer refuses where the reader would, without reading back.
    pub(crate) left: u64,
    depth: u32,
    pub(crate) holds: crate::apart::Cache,
    memo: HashMap<(usize, usize, usize), Rc<Vec<u8>>>,
}

impl<'s> Writer<'s> {
    pub(crate) fn new(shape: &'s Shape, limits: &Limits, left: u64) -> Self {
        Self {
            shape,
            limits: *limits,
            left,
            path: Vec::new(),
            depth: 0,
            holds: HashMap::new(),
            memo: HashMap::new(),
        }
    }

    pub(crate) fn spend(&mut self, n: u64) -> Result<(), WriteError> {
        match self.left.checked_sub(n) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => self.fail("the message stands for more values than the limit allows"),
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

/// A request, alone. A request that is `null` in the shape has no body.
pub fn write_request(shape: &Shape, value: &Value, limits: &Limits) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::new(shape, limits, limits.request_values());
    let mut out = Out::new();
    match shape.request() {
        None if *value == Value::Null => {}
        None => return w.fail("this operation takes no request"),
        Some(node) => {
            // The server's own list of numbers of an open enum, if the shape has it.
            if let Err(e) = crate::check::open_numbers(shape, Some(node), value) {
                return w.fail(e.reason);
            }
            w.run(&mut out, node, &[value], None, true)?
        }
    }
    Ok(out.into_bytes())
}

/// An answer, alone, cut down to `selection` when the shape allows it.
pub fn write_answer(
    shape: &Shape,
    selection: Option<&Selection>,
    value: &Value,
    limits: &Limits,
) -> Result<Vec<u8>, WriteError> {
    let mut out = Out::new();
    Writer::new(shape, limits, limits.answer_values()).answer(&mut out, selection, value)?;
    Ok(out.into_bytes())
}

/// One block of a stream: the mark of a selectable answer, how many items,
/// then their run. A block has at least one item.
pub fn write_block(
    shape: &Shape,
    selection: Option<&Selection>,
    rows: &[Value],
    limits: &Limits,
) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::new(shape, limits, limits.request_values());
    if rows.is_empty() {
        return w.fail("a block holds at least one item");
    }
    let mut out = Out::new();
    w.mark(&mut out, selection)?;
    out.varint(rows.len() as u128);
    w.spend(rows.len() as u64)?;
    let refs: Vec<&Value> = rows.iter().collect();
    let node: Node = item_node(shape);
    w.run(&mut out, &node, &refs, selection, true)?;
    Ok(out.into_bytes())
}
