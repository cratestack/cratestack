//! Runs. A run is n values of one node; a single value is a run of
//! one, a list is a run of its items, and a struct is written by columns.

use super::cursor::Reader;
use crate::error::Refused;
use crate::shape::{Node, Scalar};
use crate::value::{Selection, Value};

fn bare(n: &Node) -> &Node {
    match n {
        Node::Apart(i) => bare(i),
        other => other,
    }
}

/// `Json?` has one null. A CBOR null in it reads as absent, so a present one
/// is refused: a value has one spelling.
fn no_nulls(inner: &Node, values: &[Value]) -> Result<(), Refused> {
    let json = matches!(bare(inner), Node::Scalar(Scalar::Json));
    if json
        && values
            .iter()
            .any(|v| matches!(v, Value::Json(b) if b == &[0xf6]))
    {
        return Err(Refused::invalid(
            "a present Json? holds null, which is written as absent",
        ));
    }
    Ok(())
}

/// Puts the present values where their marks say, and what `off` makes everywhere else.
fn spread(marks: &[bool], values: Vec<Value>, off: fn() -> Value) -> Vec<Value> {
    let mut values = values.into_iter();
    marks
        .iter()
        .map(|m| {
            if *m {
                values.next().unwrap_or(Value::Null)
            } else {
                off()
            }
        })
        .collect()
}

impl Reader<'_, '_> {
    fn marks(&mut self, n: usize) -> Result<Vec<bool>, Refused> {
        (0..n).map(|_| self.bit()).collect()
    }

    /// The rows of a block, taken from the budget.
    pub(crate) fn block_count(&mut self) -> Result<usize, Refused> {
        self.counted_items()
    }

    /// The items of one list: their count, which is never 0, taken from the
    /// budget as a number and made a length only after that, so that the status
    /// does not depend on the width of `usize`.
    fn counted_items(&mut self) -> Result<usize, Refused> {
        let n = match u64::try_from(self.varint(5)?) {
            Ok(0) | Err(_) => {
                return Err(Refused::invalid("a list that says it has items has none"));
            }
            Ok(n) => n,
        };
        self.budget.spend(n)?;
        usize::try_from(n).map_err(|_| Refused::too_large("more items than this machine can hold"))
    }

    pub(crate) fn run(
        &mut self,
        node: &Node,
        n: usize,
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<Vec<Value>, Refused> {
        match node {
            Node::Apart(inner) => self.run(inner, n, sel, false),
            Node::Opt(inner) => self.optional(inner, n, sel, share),
            Node::One(i) => self.optional(&Node::Model(*i), n, sel, share),
            Node::Patch(inner) => self.patch(inner, n, sel, share),
            Node::List(inner) => self.lists(inner, n, sel, share),
            Node::Many(i) => self.lists(&Node::Model(*i), n, sel, share),
            Node::Struct(_) | Node::Model(_) => self.rows(node, n, sel, share),
            _ => {
                if matches!(node, Node::Scalar(Scalar::Decimal)) {
                    // Its text has up to 31 characters, and two bytes can stand for it.
                    self.budget.spend(2 * n as u64)?;
                }
                (0..n).map(|_| self.scalar(node)).collect()
            }
        }
    }

    fn optional(
        &mut self,
        inner: &Node,
        n: usize,
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<Vec<Value>, Refused> {
        let has = self.marks(n)?;
        let present = has.iter().filter(|h| **h).count();
        let values = self.run(inner, present, sel, share)?;
        no_nulls(inner, &values)?;
        Ok(spread(&has, values, || Value::Null))
    }

    fn patch(
        &mut self,
        inner: &Node,
        n: usize,
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<Vec<Value>, Refused> {
        let touched = self.marks(n)?;
        let count = touched.iter().filter(|t| **t).count();
        let values = if let Node::Opt(x) = inner {
            let set = self.marks(count)?;
            let values = self.run(x, set.iter().filter(|s| **s).count(), sel, share)?;
            no_nulls(x, &values)?;
            spread(&set, values, || Value::Null)
        } else {
            self.run(inner, count, sel, share)?
        };
        Ok(spread(&touched, values, || Value::Untouched))
    }

    /// Each list is a run of its own, so what its items share stays shared.
    fn lists(
        &mut self,
        inner: &Node,
        n: usize,
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<Vec<Value>, Refused> {
        let has = self.marks(n)?;
        let pair = self
            .shape
            .pair()
            .filter(|(p, _)| matches!(inner, Node::Struct(i) if i == p));
        let mut out = Vec::with_capacity(n);
        for h in has {
            let k = if h { self.counted_items()? } else { 0 };
            let items = self.run(inner, k, sel, share)?;
            if let Some((_, at)) = pair {
                in_order(&items, at)?;
            }
            out.push(Value::List(items));
        }
        Ok(out)
    }
}

/// `include_fields` is a map: one order of its relations, and none twice.
fn in_order(items: &[Value], at: usize) -> Result<(), Refused> {
    let name = |v: &Value| match v {
        Value::Struct(f) => match f.get(at) {
            Some(Value::Text(t)) => Some(t.as_bytes().to_vec()),
            _ => None,
        },
        _ => None,
    };
    let names: Vec<Option<Vec<u8>>> = items.iter().map(name).collect();
    if names.windows(2).any(|w| w[0] >= w[1]) {
        return Err(Refused::invalid(
            "the relations of include_fields are not in ascending order",
        ));
    }
    Ok(())
}
