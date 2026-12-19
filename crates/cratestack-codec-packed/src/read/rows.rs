//! Section 6: a run of structs is written by columns, and a column that is the
//! same in every row is written once.

use super::cursor::Reader;
use crate::apart;
use crate::error::Refused;
use crate::members::members;
use crate::shape::Node;
use crate::value::{Selection, Value};

impl Reader<'_, '_> {
    pub(super) fn rows(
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
            let shareable =
                n > 1 && share && !apart::holds(self.shape, m.node, m.sel, &mut self.holds);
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
