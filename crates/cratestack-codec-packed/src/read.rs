//! The reader: bytes and a shape to a [`Value`], or the first broken rule.

mod cursor;
mod rows;
mod run;
mod scalar;
mod selection;

pub(crate) use cursor::{Cursor, Reader};
pub(crate) use scalar::{is_cuid, width};

use crate::check;
use crate::error::Refused;
use crate::limits::{Budget, Limits};
use crate::shape::{Kind, Node, Shape};
use crate::value::{Selection, Value};

/// What an answer is, read as one body: the list of its items for a
/// `@stream`, whose shape names the item.
pub(crate) fn answer_node(shape: &Shape) -> Node {
    match shape.kind() {
        Kind::Stream => Node::List(Box::new(shape.response().clone())),
        _ => shape.response().clone(),
    }
}

/// What a stream carries: one item, never the list, also for a list
/// operation that is no `@stream`.
pub(crate) fn item_node(shape: &Shape) -> Node {
    match shape.response() {
        Node::Apart(inner) => match &**inner {
            Node::List(item) => Node::Apart(item.clone()),
            other => Node::Apart(Box::new(other.clone())),
        },
        Node::List(item) => (**item).clone(),
        other => other.clone(),
    }
}

impl Reader<'_, '_> {
    /// One answer of a body: the mark of a selection, then the value.
    pub(crate) fn answer(&mut self) -> Result<(Option<Selection>, Value), Refused> {
        let sel = self.mark()?;
        let node = answer_node(self.shape);
        let values = self.run(&node, 1, sel.as_ref(), true);
        // What was worked out for this selection is of no use for the next one.
        self.holds.clear();
        let mut values = values?;
        Ok((sel, values.pop().unwrap_or(Value::Null)))
    }
}

/// A request, alone. The values of section 4 that the bytes cannot show come
/// last: a 422 never hides a 400.
pub fn read_request(shape: &Shape, body: &[u8], limits: &Limits) -> Result<Value, Refused> {
    let mut budget = Budget::new(limits.request_values);
    let mut cursor = Cursor::new(body);
    let mut r = Reader::new(shape, &mut cursor, &mut budget, limits);
    let value = match shape.request() {
        None => Value::Null,
        Some(node) => r.run(node, 1, None, true)?.pop().unwrap_or(Value::Null),
    };
    r.end()?;
    check::open_numbers(shape, shape.request(), &value)?;
    Ok(value)
}

/// An answer, alone, and the selection it starts with.
pub fn read_answer(
    shape: &Shape,
    body: &[u8],
    limits: &Limits,
) -> Result<(Option<Selection>, Value), Refused> {
    let mut budget = Budget::new(limits.answer_values);
    let mut cursor = Cursor::new(body);
    let mut r = Reader::new(shape, &mut cursor, &mut budget, limits);
    let out = r.answer()?;
    r.end()?;
    Ok(out)
}

/// One block of a stream: the mark, how many items, then their run. Each
/// block can be read alone.
pub fn read_block(
    shape: &Shape,
    body: &[u8],
    limits: &Limits,
) -> Result<(Option<Selection>, Vec<Value>), Refused> {
    let mut budget = Budget::new(limits.request_values);
    let mut cursor = Cursor::new(body);
    let mut r = Reader::new(shape, &mut cursor, &mut budget, limits);
    let sel = r.mark()?;
    let n = r.block_count()?;
    let rows = r.run(&item_node(shape), n, sel.as_ref(), true)?;
    r.end()?;
    Ok((sel, rows))
}
