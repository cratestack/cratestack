//! Section 6: runs. A run is n values of one node; a single value is a run of
//! one, a list is a run of its items, and a struct is written by columns.

use super::cursor::Reader;
use crate::apart;
use crate::error::Refused;
use crate::members::members;
use crate::shape::{Node, Scalar};
use crate::value::{Selection, Value};

/// `Json?` has one null. A CBOR null in it reads as absent, so a present one
/// is refused: a value has one spelling.
fn no_nulls(inner: &Node, values: &[Value]) -> Result<(), Refused> {
    let json = matches!(inner, Node::Scalar(Scalar::Json));
    if json && values.iter().any(|v| matches!(v, Value::Json(b) if b == &[0xf6])) {
        return Err(Refused::invalid("a present Json? holds null, which is written as absent"));
    }
    Ok(())
}

/// Puts the present values where their marks say, and `off` everywhere else.
fn spread(marks: &[bool], values: Vec<Value>, off: &Value) -> Vec<Value> {
    let mut values = values.into_iter();
    marks
        .iter()
        .map(|m| if *m { values.next().unwrap_or(Value::Null) } else { off.clone() })
        .collect()
}

impl Reader<'_, '_> {
    fn marks(&mut self, n: usize) -> Result<Vec<bool>, Refused> {
        (0..n).map(|_| self.bit()).collect()
    }

    /// The rows of a block, taken from the budget.
    pub(crate) fn block_count(&mut self) -> Result<usize, Refused> {
        let n = self.items()?;
        self.budget.spend(n as u64)?;
        Ok(n)
    }

    /// The items of one list: their count, which is never 0.
    fn items(&mut self) -> Result<usize, Refused> {
        match usize::try_from(self.varint(5)?) {
            Ok(0) | Err(_) => Err(Refused::invalid("a list that says it has items has none")),
            Ok(n) => Ok(n),
        }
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
        Ok(spread(&has, values, &Value::Null))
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
            spread(&set, values, &Value::Null)
        } else {
            self.run(inner, count, sel, share)?
        };
        Ok(spread(&touched, values, &Value::Untouched))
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
        let pair = self.shape.pair().filter(|(p, _)| matches!(inner, Node::Struct(i) if i == p));
        let mut out = Vec::with_capacity(n);
        for h in has {
            let k = if h { self.items()? } else { 0 };
            self.budget.spend(k as u64)?;
            let items = self.run(inner, k, sel, share)?;
            if let Some((_, at)) = pair {
                in_order(&items, at)?;
            }
            out.push(Value::List(items));
        }
        Ok(out)
    }

    fn rows(
        &mut self,
        node: &Node,
        n: usize,
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<Vec<Value>, Refused> {
        if n == 0 {
            return Ok(Vec::new());
        }
        let inside = members(self.shape, node, sel);
        self.depth += 1;
        if self.depth > self.limits.depth {
            return Err(Refused::invalid("the body nests deeper than the limit"));
        }
        // Rows times fields, also when a value is shared.
        let cost = (n as u64).checked_mul(inside.len() as u64);
        self.budget.spend(cost.unwrap_or(u64::MAX))?;
        let mut out: Vec<Vec<Value>> = (0..n).map(|_| Vec::with_capacity(inside.len())).collect();
        for m in &inside {
            let shareable = n > 1 && share && !apart::holds(self.shape, m.node, m.sel);
            let column = if shareable && self.bit()? {
                let (left, at) = (self.budget.left(), self.position());
                let mut one = self.run(m.node, 1, m.sel, share)?;
                let taken = left - self.budget.left();
                let bytes = (self.position() - at) as u64;
                let more = ((n - 1) as u64).saturating_mul(taken + bytes.div_ceil(16));
                self.budget.spend(more)?;
                vec![one.pop().unwrap_or(Value::Null); n]
            } else {
                let column = self.run(m.node, n, m.sel, share)?;
                if shareable && column.iter().all(|v| *v == column[0]) {
                    return Err(Refused::invalid(format!(
                        "a value that is the same in all {n} rows is written more than once"
                    )));
                }
                column
            };
            for (row, v) in out.iter_mut().zip(column) {
                row.push(v);
            }
        }
        self.depth -= 1;
        Ok(out.into_iter().map(Value::Struct).collect())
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
        return Err(Refused::invalid("the relations of include_fields are not in ascending order"));
    }
    Ok(())
}
