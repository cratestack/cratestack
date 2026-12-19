//! The writer: a [`Value`] and a shape to the one spelling of its bytes.
//!
//! The writer refuses what the reader would refuse (a value outside its type,
//! a struct deeper than 128, a selection of everything), so whatever it
//! writes reads back as the same value. The reference writer leaves some of
//! these checks to its caller; this one does not.

mod out;
mod run;
mod scalar;
mod selection;
mod wrappers;

use std::collections::HashMap;
use std::rc::Rc;

pub(crate) use out::Out;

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

/// A request, alone. A request that is `null` in the shape has no body.
pub fn write_request(shape: &Shape, value: &Value) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::new(shape);
    let mut out = Out::new();
    match shape.request() {
        None if *value == Value::Null => {}
        None => return w.fail("this operation takes no request"),
        Some(node) => w.run(&mut out, node, &[value], None, true)?,
    }
    Ok(out.into_bytes())
}

/// An answer, alone, cut down to `selection` when the shape allows it.
pub fn write_answer(
    shape: &Shape,
    selection: Option<&Selection>,
    value: &Value,
) -> Result<Vec<u8>, WriteError> {
    let mut out = Out::new();
    Writer::new(shape).answer(&mut out, selection, value)?;
    Ok(out.into_bytes())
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
    Ok(out.into_bytes())
}
