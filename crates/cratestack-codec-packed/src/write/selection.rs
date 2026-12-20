//! The selection that a cut-down answer starts with, written.

use super::{Out, Writer};
use crate::error::WriteError;
use crate::members::relation_target;
use crate::value::Selection;

impl Writer<'_> {
    /// The first bit of an answer that can be cut down, and the selection.
    pub(crate) fn mark(
        &mut self,
        out: &mut Out,
        sel: Option<&Selection>,
    ) -> Result<(), WriteError> {
        if !self.shape.selectable() {
            return match sel {
                None => Ok(()),
                Some(_) => self.fail("this answer cannot be cut down"),
            };
        }
        out.bit(sel.is_some());
        let Some(sel) = sel else { return Ok(()) };
        let Some(row) = self.shape.selection_root() else {
            return self.fail("this answer cannot be cut down");
        };
        if sel.include.iter().all(Option::is_none) && sel.fields.iter().all(|f| *f) {
            return self.fail("a selection of everything is written as whole rows");
        }
        self.selection(out, row, sel, 1)
    }

    fn selection(
        &mut self,
        out: &mut Out,
        row: usize,
        sel: &Selection,
        level: u32,
    ) -> Result<(), WriteError> {
        if level > self.limits.depth() {
            return self.fail(format!(
                "a selection nests deeper than {}",
                self.limits.depth()
            ));
        }
        let shape = self.shape;
        let Some(def) = shape.def(row) else {
            return self.fail("a struct that is not there");
        };
        if sel.fields.len() != def.fields.len() || sel.include.len() != def.relations.len() {
            return self.fail("a selection that does not fit the model");
        }
        self.spend((def.fields.len() + def.relations.len()) as u64)?;
        for chosen in &sel.fields {
            out.bit(*chosen);
        }
        for ((_, node), inner) in def.relations.iter().zip(&sel.include) {
            out.bit(inner.is_some());
            if let Some(inner) = inner {
                let Some(target) = relation_target(node) else {
                    return self.fail("a relation that leads nowhere");
                };
                self.selection(out, target, inner, level + 1)?;
            }
        }
        Ok(())
    }
}
