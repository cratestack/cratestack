//! An optional, a patch, and what they take out of a run.

use super::{Out, Writer};
use crate::error::WriteError;
use crate::shape::{Node, Scalar};
use crate::value::{Selection, Value};

fn is_null_json(inner: &Node, v: &Value) -> bool {
    match inner {
        Node::Apart(i) => is_null_json(i, v),
        _ => matches!((inner, v), (Node::Scalar(Scalar::Json), Value::Json(b)) if b == &[0xf6]),
    }
}

impl Writer<'_> {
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

    pub(super) fn optional(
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

    pub(super) fn patch(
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
        let touched: Vec<&Value> = vs
            .iter()
            .copied()
            .filter(|v| !matches!(v, Value::Untouched))
            .collect();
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
}
