//! Section 4: what the bytes cannot show. The digest leaves the numbers of an
//! open enum out, so a server looks them up after it read the whole body.
//! `@length` and `@items` belong here too; this codec does not keep them.

use crate::error::Refused;
use crate::shape::{Node, Shape};
use crate::value::Value;

/// 422 when a request holds a number of an open enum that this server does
/// not know. A shape without sets refuses no number.
pub(crate) fn open_numbers(
    shape: &Shape,
    root: Option<&Node>,
    value: &Value,
) -> Result<(), Refused> {
    match root {
        Some(node) if shape.has_known_numbers() => walk(shape, node, value),
        _ => Ok(()),
    }
}

fn walk(shape: &Shape, node: &Node, value: &Value) -> Result<(), Refused> {
    match (node, value) {
        (_, Value::Null | Value::Untouched) => Ok(()),
        (Node::Open(i), Value::Number(n)) => match shape.known_numbers(*i) {
            Some(known) if !known.contains(n) => Err(Refused::unprocessable(format!(
                "{n} is no number of this enum on the server"
            ))),
            _ => Ok(()),
        },
        (Node::Opt(inner) | Node::Patch(inner) | Node::Apart(inner), v) => walk(shape, inner, v),
        (Node::List(inner), Value::List(items)) => {
            items.iter().try_for_each(|v| walk(shape, inner, v))
        }
        (Node::Struct(i), Value::Struct(values)) => {
            let Some(def) = shape.def(*i) else {
                return Ok(());
            };
            def.fields
                .iter()
                .zip(values)
                .try_for_each(|((_, n), v)| walk(shape, n, v))
        }
        _ => Ok(()),
    }
}
