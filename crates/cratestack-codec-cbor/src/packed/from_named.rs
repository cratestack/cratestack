//! Named CBOR to the positional [`Value`] of a shape.

use cratestack_codec_packed::{Limits, Node, Selection, Shape, Value};
use cratestack_core::CratestackError;
use minicbor::Decoder;
use minicbor::data::Type;

use super::fail;
use super::plan::Plan;

pub(super) struct Reader<'s> {
    pub(super) shape: &'s Shape,
    /// Values the body may still stand for: what is over it cannot be written.
    left: u64,
    depth: u32,
}

impl<'s> Reader<'s> {
    pub(super) fn new(shape: &'s Shape, limits: &Limits) -> Self {
        Self {
            shape,
            left: limits.request_values().max(limits.answer_values()),
            depth: limits.depth(),
        }
    }

    /// One whole body: its value, and the selection when its rows were cut down.
    pub(super) fn whole(
        &mut self,
        node: &'s Node,
        named: &[u8],
    ) -> Result<(Value, Option<Selection>), CratestackError> {
        // A call without arguments may have no body at all: an empty map.
        let named = if named.is_empty() { &[0xa0][..] } else { named };
        let mut d = Decoder::new(named);
        let mut plan = Plan::for_shape(self.shape);
        let value = self.value(&mut d, node, &mut plan, 0)?;
        if d.position() != named.len() {
            return Err(fail("bytes left over after the value"));
        }
        plan.settle(value)
    }

    pub(super) fn value(
        &mut self,
        d: &mut Decoder<'_>,
        node: &'s Node,
        plan: &mut Plan<'s>,
        level: u32,
    ) -> Result<Value, CratestackError> {
        if level > self.depth.saturating_mul(4) {
            return Err(fail("nested too deeply"));
        }
        match node {
            Node::Apart(inner) => self.value(d, inner, plan, level),
            Node::Opt(inner) => self.optional(d, inner, plan, level),
            Node::One(_) => {
                if null(d)? {
                    return Ok(Value::Null);
                }
                self.row(d, node, plan, level)
            }
            // The key is there, so the field is touched; null clears it.
            Node::Patch(inner) => self.value(d, inner, plan, level),
            Node::List(inner) => self.list(d, inner, plan, level),
            Node::Many(_) => self.items(d, node, plan, level),
            Node::Struct(_) | Node::Model(_) => self.row(d, node, plan, level),
            _ => super::scalar::read(d, node, self.depth),
        }
    }

    fn optional(
        &mut self,
        d: &mut Decoder<'_>,
        inner: &'s Node,
        plan: &mut Plan<'s>,
        level: u32,
    ) -> Result<Value, CratestackError> {
        if null(d)? {
            return Ok(Value::Null);
        }
        self.value(d, inner, plan, level)
    }

    fn list(
        &mut self,
        d: &mut Decoder<'_>,
        inner: &'s Node,
        plan: &mut Plan<'s>,
        level: u32,
    ) -> Result<Value, CratestackError> {
        // `include_fields` is a map by name and a list of pairs in packed.
        if let (Node::Struct(i), Some((pair, relation))) = (inner, self.shape.pair())
            && *i == pair
            && matches!(d.datatype().map_err(fail)?, Type::Map | Type::MapIndef)
        {
            return super::rows::pairs(d, relation);
        }
        self.items(d, inner, plan, level)
    }

    /// The elements of an array. For `Node::Many` each is a row of the model.
    fn items(
        &mut self,
        d: &mut Decoder<'_>,
        inner: &'s Node,
        plan: &mut Plan<'s>,
        level: u32,
    ) -> Result<Value, CratestackError> {
        let len = d.array().map_err(fail)?;
        let mut items = Vec::new();
        while len.is_none_or(|n| (items.len() as u64) < n) {
            if len.is_none() && at_break(d)? {
                break;
            }
            self.spend(1)?;
            items.push(match inner {
                Node::Many(_) => self.row(d, inner, plan, level + 1)?,
                _ => self.value(d, inner, plan, level + 1)?,
            });
        }
        Ok(Value::List(items))
    }

    pub(super) fn spend(&mut self, n: u64) -> Result<(), CratestackError> {
        self.left = self
            .left
            .checked_sub(n)
            .ok_or_else(|| fail("the body stands for more values than the limit allows"))?;
        Ok(())
    }
}

/// Whether a null stands here; consumes it.
pub(super) fn null(d: &mut Decoder<'_>) -> Result<bool, CratestackError> {
    let null = matches!(d.datatype().map_err(fail)?, Type::Null | Type::Undefined);
    if null {
        d.skip().map_err(fail)?;
    }
    Ok(null)
}

/// Whether the break of an indefinite container stands here; consumes it.
pub(super) fn at_break(d: &mut Decoder<'_>) -> Result<bool, CratestackError> {
    let end = d.datatype().map_err(fail)? == Type::Break;
    if end {
        d.set_position(d.position() + 1);
    }
    Ok(end)
}
