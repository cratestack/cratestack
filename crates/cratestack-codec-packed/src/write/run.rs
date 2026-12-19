//! Section 6: runs, written. One comparison of each value with the first row
//! decides the bit for equal values.

use std::rc::Rc;

use super::{Out, Writer};
use crate::apart;
use crate::error::WriteError;
use crate::limits::MAX_DEPTH;
use crate::members::members;
use crate::shape::{Node, Scalar};
use crate::value::{Selection, Value};

fn is_null_json(inner: &Node, v: &Value) -> bool {
    matches!((inner, v), (Node::Scalar(Scalar::Json), Value::Json(b)) if b == &[0xf6])
}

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
            _ => vs.iter().try_for_each(|v| self.put_scalar(out, node, v)),
        }
    }

    fn present<'v>(
        &self,
        inner: &Node,
        vs: &[&'v Value],
        absent: impl Fn(&Value) -> bool,
    ) -> Result<Vec<&'v Value>, WriteError> {
        let kept: Vec<&Value> = vs.iter().copied().filter(|v| !absent(v)).collect();
        if kept.iter().any(|v| is_null_json(inner, v)) {
            return self.fail("a present Json? holds null, which is written as absent");
        }
        Ok(kept)
    }

    fn optional(
        &mut self,
        out: &mut Out,
        inner: &Node,
        vs: &[&Value],
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<(), WriteError> {
        for v in vs {
            out.bit(!matches!(v, Value::Null));
        }
        let kept = self.present(inner, vs, |v| matches!(v, Value::Null))?;
        self.run(out, inner, &kept, sel, share)
    }

    fn patch(
        &mut self,
        out: &mut Out,
        inner: &Node,
        vs: &[&Value],
        sel: Option<&Selection>,
        share: bool,
    ) -> Result<(), WriteError> {
        for v in vs {
            out.bit(!matches!(v, Value::Untouched));
        }
        let touched: Vec<&Value> =
            vs.iter().copied().filter(|v| !matches!(v, Value::Untouched)).collect();
        if let Node::Opt(x) = inner {
            for v in &touched {
                out.bit(!matches!(v, Value::Null));
            }
            let set = self.present(x, &touched, |v| matches!(v, Value::Null))?;
            self.run(out, x, &set, sel, share)
        } else {
            self.run(out, inner, &touched, sel, share)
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
            let Value::List(items) = v else { return self.fail("a list is expected") };
            out.bit(!items.is_empty());
            lists.push(items);
        }
        let pair = self.shape.pair().filter(|(p, _)| matches!(inner, Node::Struct(i) if i == p));
        for items in lists.into_iter().filter(|l| !l.is_empty()) {
            self.length(out, items.len())?;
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
        if items.windows(2).any(|w| relation_name(&w[0], at) >= relation_name(&w[1], at)) {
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
        if self.depth > MAX_DEPTH {
            return self.fail("the value nests deeper than 128 structs");
        }
        for (at, m) in inside.iter().enumerate() {
            self.path.push(m.name);
            let mut column: Vec<&Value> = rows.iter().map(|f| &f[at]).collect();
            if column.len() > 1 && share && !apart::holds(shape, m.node, m.sel) {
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
                    column.truncate(1);
                }
            }
            self.run(out, m.node, &column, m.sel, share)?;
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
        self.run(&mut one, node, &[v], sel, true)?;
        let bytes = Rc::new(one.into_bytes());
        self.memo.insert(key, Rc::clone(&bytes));
        Ok(bytes)
    }
}
