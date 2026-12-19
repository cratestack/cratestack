//! Runs, written. One comparison of each value with the first row
//! decides the bit for equal values.

use std::rc::Rc;

use super::{Out, Writer};
use crate::apart;
use crate::error::WriteError;
use crate::members::members;
use crate::shape::Node;
use crate::value::{Selection, Value};

fn relation_name(v: &Value, at: usize) -> Option<&[u8]> {
    match v {
        Value::Struct(f) => match f.get(at) {
            Some(Value::Text(t)) => Some(t.as_bytes()),
            _ => None,
        },
        _ => None,
    }
}

impl<'s> Writer<'s> {
    pub(crate) fn run(
        &mut self,
        out: &mut Out,
        node: &Node,
        vs: &[&Value],
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<(), WriteError> {
        match node {
            Node::Apart(inner) => self.run(out, inner, vs, sel, false),
            Node::Opt(inner) => self.optional(out, inner, vs, sel, share),
            Node::One(i) => self.optional(out, &Node::Model(*i), vs, sel, share),
            Node::Patch(inner) => self.patch(out, inner, vs, sel, share),
            Node::List(inner) => self.lists(out, inner, vs, sel, share),
            Node::Many(i) => self.lists(out, &Node::Model(*i), vs, sel, share),
            Node::Struct(_) | Node::Model(_) => self.rows(out, node, vs, sel, share),
            _ => {
                if matches!(node, Node::Scalar(crate::shape::Scalar::Decimal)) {
                    // Its text has up to 31 characters, and two bytes can stand for it.
                    self.spend(2 * vs.len() as u64)?;
                }
                vs.iter().try_for_each(|v| self.put_scalar(out, node, v))
            }
        }
    }

    /// Each list is a run of its own, so what its items share stays shared.
    fn lists(
        &mut self,
        out: &mut Out,
        inner: &Node,
        vs: &[&Value],
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<(), WriteError> {
        let mut lists = Vec::with_capacity(vs.len());
        for v in vs {
            let Value::List(items) = v else {
                return self.fail("a list is expected");
            };
            out.bit(!items.is_empty());
            lists.push(items);
        }
        let pair = self
            .shape
            .pair()
            .filter(|(p, _)| matches!(inner, Node::Struct(i) if i == p));
        for items in lists.into_iter().filter(|l| !l.is_empty()) {
            self.length(out, items.len())?;
            self.spend(items.len() as u64)?;
            if let Some((_, at)) = pair {
                self.in_order(items, at)?;
            }
            let refs: Vec<&Value> = items.iter().collect();
            self.run(out, inner, &refs, sel, share)?;
        }
        Ok(())
    }

    /// `include_fields` is a map: one order of its relations, and none twice.
    fn in_order(&self, items: &[Value], at: usize) -> Result<(), WriteError> {
        if items
            .windows(2)
            .any(|w| relation_name(&w[0], at) >= relation_name(&w[1], at))
        {
            return self.fail("the relations of include_fields are not in ascending order");
        }
        Ok(())
    }

    fn rows(
        &mut self,
        out: &mut Out,
        node: &Node,
        vs: &[&Value],
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<(), WriteError> {
        if vs.is_empty() {
            return Ok(());
        }
        let shape = self.shape;
        let inside = members(shape, node, sel);
        let mut rows: Vec<&[Value]> = Vec::with_capacity(vs.len());
        for v in vs {
            match v {
                Value::Struct(f) if f.len() == inside.len() => rows.push(f),
                _ => return self.fail("a struct with the fields of the shape is expected"),
            }
        }
        self.depth += 1;
        if self.depth > self.limits.depth() {
            return self.fail("the value nests deeper than the limit");
        }
        // Rows times fields, also when a value is shared.
        self.spend((vs.len() as u64).saturating_mul(inside.len() as u64))?;
        for (at, m) in inside.iter().enumerate() {
            let mut copies = 0;
            self.path.push(m.name);
            let mut column: Vec<&Value> = rows.iter().map(|f| &f[at]).collect();
            if column.len() > 1 && share && !apart::holds(shape, m.node, m.sel, &mut self.holds) {
                let first = self.alone(m.node, column[0], m.sel)?;
                let mut same = true;
                for v in &column[1..] {
                    if *self.alone(m.node, v, m.sel)? != *first {
                        same = false;
                        break;
                    }
                }
                out.bit(same);
                if same {
                    copies = column.len() as u64 - 1;
                    column.truncate(1);
                }
            }
            // What the one copy cost, in values and in bytes after its bit, is paid again
            // for every other row, as the reader pays it.
            let (left, at) = (self.left, out.len());
            self.run(out, m.node, &column, m.sel, share)?;
            let each = left - self.left + ((out.len() - at) as u64).div_ceil(16);
            self.spend(copies.saturating_mul(each))?;
            self.path.pop();
        }
        self.depth -= 1;
        Ok(())
    }

    /// The bytes of a value written alone, once however deep it stands. The
    /// key is where the value and the node of the shape are, which stay put
    /// for the whole write.
    fn alone(
        &mut self,
        node: &Node,
        v: &Value,
        sel: Option<&Selection>,
    ) -> Result<Rc<Vec<u8>>, WriteError> {
        let key = (
            std::ptr::from_ref(v) as usize,
            std::ptr::from_ref(node) as usize,
            sel.map_or(0, |s| std::ptr::from_ref(s) as usize),
        );
        if let Some(bytes) = self.memo.get(&key) {
            return Ok(Rc::clone(bytes));
        }
        let mut one = Out::new();
        // Written to compare only: it is charged when it goes into the body.
        let left = std::mem::replace(&mut self.left, u64::MAX);
        let done = self.run(&mut one, node, &[v], sel, true);
        self.left = left;
        done?;
        let bytes = Rc::new(one.into_bytes());
        self.memo.insert(key, Rc::clone(&bytes));
        Ok(bytes)
    }
}
